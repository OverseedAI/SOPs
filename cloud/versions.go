package main

import (
	"encoding/base64"
	"errors"
	"net/http"
	"net/url"
	"strings"

	"github.com/jackc/pgx/v5"
)

const (
	maxVersions       = 10000
	maxWorkspaceBytes = 512 << 20
)

type version struct {
	Number  int64  `json:"version"`
	Device  string `json:"device"`
	Created int64  `json:"created"`
	Request string `json:"request"`
}

func listVersions(_ http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	before := int64(maxVersions + 1)
	if r.URL.RawQuery != "" {
		query, err := url.ParseQuery(r.URL.RawQuery)
		if err != nil || len(query) != 1 || len(query["before"]) != 1 {
			return nil, errInvalid
		}
		before, err = positiveInteger(query.Get("before"))
		if err != nil {
			return nil, err
		}
	}
	result := struct {
		Versions []version `json:"versions"`
	}{Versions: []version{}}
	rows, err := tx.Query(r.Context(), `
		SELECT version, device::text, floor(extract(epoch FROM created))::bigint, request::text
		FROM sops_versions WHERE workspace = $1 AND version < $2 ORDER BY version DESC LIMIT 30
	`, actor.Workspace, before)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var item version
		if err := rows.Scan(&item.Number, &item.Device, &item.Created, &item.Request); err != nil {
			return nil, err
		}
		result.Versions = append(result.Versions, item)
	}
	return result, rows.Err()
}

func getVersion(_ http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	number, err := positiveInteger(strings.TrimPrefix(r.URL.Path, "/v1/versions/"))
	if err != nil {
		return nil, err
	}
	result := struct {
		version
		Payload string `json:"payload"`
	}{}
	var payload []byte
	err = tx.QueryRow(r.Context(), `
		SELECT version, device::text, floor(extract(epoch FROM created))::bigint, request::text, payload
		FROM sops_versions WHERE workspace = $1 AND version = $2
	`, actor.Workspace, number).Scan(&result.Number, &result.Device, &result.Created, &result.Request, &payload)
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, errMissing
	}
	if err != nil {
		return nil, err
	}
	result.Payload = base64.StdEncoding.EncodeToString(payload)
	return result, nil
}

func appendVersion(w http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	var parent int64
	var request, encoded string
	bodyLimit := int64(base64.StdEncoding.EncodedLen(maxPayload) + smallBody)
	if err := readJSON(w, r, bodyLimit, map[string]any{"parent": &parent, "request": &request, "payload": &encoded}); err != nil {
		return nil, err
	}
	if parent < 0 || !uuid(request) {
		return nil, errInvalid
	}
	payload, err := decodeOpaque(encoded, maxPayload)
	if err != nil {
		return nil, err
	}

	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}
	result := struct {
		Version int64 `json:"version"`
	}{}
	var exact bool
	err = tx.QueryRow(ctx, `
		SELECT version, device = $3 AND parent = $4 AND payload = $5
		FROM sops_versions WHERE workspace = $1 AND request = $2
	`, actor.Workspace, request, actor.ID, parent, payload).Scan(&result.Version, &exact)
	if err == nil {
		if !exact {
			return nil, errConflict
		}
		return result, nil
	}
	if !errors.Is(err, pgx.ErrNoRows) {
		return nil, err
	}

	var head, totalBytes int64
	err = tx.QueryRow(ctx, `
		SELECT head, payload_bytes FROM sops_workspaces WHERE id = $1
	`, actor.Workspace).Scan(&head, &totalBytes)
	if err != nil {
		return nil, err
	}
	if parent != head {
		return nil, errStale
	}
	if head >= maxVersions || totalBytes+int64(len(payload)) > maxWorkspaceBytes {
		return nil, errCapacity
	}
	result.Version = head + 1
	_, err = tx.Exec(ctx, `
		INSERT INTO sops_versions (workspace, version, parent, device, request, payload)
		VALUES ($1, $2, $3, $4, $5, $6)
	`, actor.Workspace, result.Version, parent, actor.ID, request, payload)
	if err != nil {
		return nil, err
	}
	_, err = tx.Exec(ctx, `
		UPDATE sops_workspaces SET head = $2, payload_bytes = $3 WHERE id = $1
	`, actor.Workspace, result.Version, totalBytes+int64(len(payload)))
	return result, err
}
