package main

import (
	"context"
	"encoding/base64"
	"net/http"
	"strings"

	"github.com/jackc/pgx/v5"
)

const (
	reportLimit  = 65536
	requestLimit = 2048
)

type skillReport struct {
	Device  string `json:"device"`
	Version int64  `json:"version"`
	Updated int64  `json:"updated"`
	Payload string `json:"payload"`
}

type skillRequest struct {
	ID       string `json:"id"`
	Sender   string `json:"sender"`
	Target   string `json:"target"`
	Version  int64  `json:"version"`
	Created  int64  `json:"created"`
	Decision string `json:"decision"`
	Payload  string `json:"payload"`
}

type skillActivity struct {
	Device    string         `json:"device"`
	Workspace string         `json:"workspace"`
	Head      int64          `json:"head"`
	Now       int64          `json:"now"`
	Reports   []skillReport  `json:"reports"`
	Requests  []skillRequest `json:"requests"`
}

func clearSkillActivity(ctx context.Context, tx pgx.Tx, workspace, device string) error {
	_, err := tx.Exec(ctx, `
		WITH removed AS (DELETE FROM sops_skill_reports WHERE workspace=$1 AND device=$2)
		DELETE FROM sops_skill_requests WHERE workspace=$1 AND (sender=$2 OR target=$2)
	`, workspace, device)
	return err
}

func pruneSkillActivity(ctx context.Context, tx pgx.Tx, workspace string, head int64) error {
	_, err := tx.Exec(ctx, `
		WITH expired AS (
			DELETE FROM sops_skill_reports
			WHERE workspace=$1 AND updated<=statement_timestamp()-interval '7 days'
		)
		DELETE FROM sops_skill_requests WHERE workspace=$1 AND
		(version<>$2 OR created<=statement_timestamp()-interval '24 hours')
	`, workspace, head)
	return err
}

func readSkillPayload(w http.ResponseWriter, r *http.Request, maxBytes int, fields map[string]any) (int64, []byte, error) {
	var encoded string
	var version int64
	fields["payload"] = &encoded
	fields["version"] = &version
	if err := readJSON(w, r, int64(base64.StdEncoding.EncodedLen(maxBytes)+512), fields); err != nil {
		return 0, nil, err
	}
	payload, err := decodeOpaque(encoded, maxBytes)
	if err != nil {
		return 0, nil, err
	}
	if len(payload) < 40 || version < 1 || version > maxVersions {
		return 0, nil, errInvalid
	}
	return version, payload, nil
}

func skillReports(w http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	ctx := r.Context()
	result := skillActivity{Workspace: actor.Workspace, Device: actor.ID, Reports: []skillReport{}, Requests: []skillRequest{}}
	var version int64
	var payload []byte
	if r.Method == http.MethodPost {
		var err error
		version, payload, err = readSkillPayload(w, r, reportLimit, map[string]any{})
		if err != nil {
			return nil, err
		}
	}
	if r.Method != http.MethodGet {
		if err := lockDevice(ctx, tx, actor); err != nil {
			return nil, err
		}
	}
	if r.Method == http.MethodDelete {
		return struct{}{}, clearSkillActivity(ctx, tx, actor.Workspace, actor.ID)
	}
	if err := tx.QueryRow(ctx, `
		SELECT head, floor(extract(epoch FROM statement_timestamp()))::bigint
		FROM sops_workspaces WHERE id=$1
	`, actor.Workspace).Scan(&result.Head, &result.Now); err != nil {
		return nil, err
	}
	if r.Method == http.MethodPost {
		if version != result.Head {
			return nil, errStale
		}
		if err := pruneSkillActivity(ctx, tx, actor.Workspace, version); err != nil {
			return nil, err
		}
		_, err := tx.Exec(ctx, `
			INSERT INTO sops_skill_reports (workspace,device,version,payload) VALUES ($1,$2,$3,$4)
			ON CONFLICT (workspace,device) DO UPDATE SET
				version=excluded.version, updated=excluded.updated, payload=excluded.payload
		`, actor.Workspace, actor.ID, version, payload)
		if err != nil {
			return nil, err
		}
	}
	rows, err := tx.Query(ctx, `
		SELECT r.device::text, r.version, floor(extract(epoch FROM r.updated))::bigint, r.payload
		FROM sops_skill_reports r JOIN sops_devices d ON (r.workspace=d.workspace AND r.device=d.id)
		WHERE r.workspace=$1 AND d.active AND r.device<>$2 AND r.updated > now() - interval '7 days'
		ORDER BY r.updated DESC, r.device LIMIT 64
	`, actor.Workspace, actor.ID)
	if err != nil {
		return nil, err
	}
	for rows.Next() {
		var report skillReport
		var payload []byte
		if err := rows.Scan(&report.Device, &report.Version, &report.Updated, &payload); err != nil {
			rows.Close()
			return nil, err
		}
		report.Payload = base64.StdEncoding.EncodeToString(payload)
		result.Reports = append(result.Reports, report)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	rows, err = tx.Query(ctx, `
		SELECT id::text, sender::text, target::text, version, floor(extract(epoch FROM created))::bigint, decision, payload
		FROM sops_skill_requests WHERE workspace=$1 AND (sender=$2 OR target=$2)
		AND version=$3 AND created > now() - interval '24 hours'
		ORDER BY created DESC, id
	`, actor.Workspace, actor.ID, result.Head)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var item skillRequest
		var payload []byte
		if err := rows.Scan(&item.ID, &item.Sender, &item.Target, &item.Version, &item.Created, &item.Decision, &payload); err != nil {
			return nil, err
		}
		item.Payload = base64.StdEncoding.EncodeToString(payload)
		result.Requests = append(result.Requests, item)
	}
	return result, rows.Err()
}

func requestSkill(w http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	var id, target string
	version, payload, err := readSkillPayload(w, r, requestLimit, map[string]any{"id": &id, "target": &target})
	if err != nil {
		return nil, err
	}
	if !uuid(id) || !uuid(target) || target == actor.ID {
		return nil, errInvalid
	}
	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}
	var ready bool
	if err := tx.QueryRow(ctx, `
		SELECT EXISTS (
			SELECT 1 FROM sops_skill_reports r JOIN sops_devices d ON r.workspace=d.workspace AND r.device=d.id
			JOIN sops_workspaces w ON w.id=r.workspace
			WHERE r.workspace=$1 AND r.device=$2 AND d.active AND r.version=$3 AND w.head=$3
			AND r.updated > statement_timestamp() - interval '15 minutes'
		)
	`, actor.Workspace, target, version).Scan(&ready); err != nil {
		return nil, err
	}
	if !ready {
		return nil, errStale
	}
	if err := pruneSkillActivity(ctx, tx, actor.Workspace, version); err != nil {
		return nil, err
	}
	tag, err := tx.Exec(ctx, `
		INSERT INTO sops_skill_requests (workspace,id,sender,target,version,payload)
		SELECT $1,$2,$3,$4,$5,$6
		WHERE (SELECT count(*) FROM sops_skill_requests WHERE workspace=$1) < 128
		ON CONFLICT DO NOTHING
	`, actor.Workspace, id, actor.ID, target, version, payload)
	if err != nil {
		return nil, err
	}
	if tag.RowsAffected() == 0 {
		return nil, errConflict
	}
	return struct{}{}, nil
}

func resolveSkillRequest(w http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	id := strings.TrimPrefix(r.URL.Path, "/v1/skill-requests/")
	if !uuid(id) {
		return nil, errInvalid
	}
	var decision string
	if r.Method == http.MethodPost {
		if err := readJSON(w, r, smallBody, map[string]any{"decision": &decision}); err != nil {
			return nil, err
		}
		if decision != "reviewed" && decision != "declined" {
			return nil, errInvalid
		}
	}
	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}
	if r.Method == http.MethodDelete {
		tag, err := tx.Exec(ctx, `
			DELETE FROM sops_skill_requests WHERE workspace=$1 AND sender=$2 AND id=$3
		`, actor.Workspace, actor.ID, id)
		if err != nil {
			return nil, err
		}
		if tag.RowsAffected() == 0 {
			return nil, errMissing
		}
		return struct{}{}, nil
	}
	tag, err := tx.Exec(ctx, `
		UPDATE sops_skill_requests SET decision=$4
		WHERE workspace=$1 AND target=$2 AND id=$3 AND decision='pending'
		AND created > statement_timestamp()-interval '24 hours'
		AND version=(SELECT head FROM sops_workspaces WHERE id=$1)
	`, actor.Workspace, actor.ID, id, decision)
	if err != nil {
		return nil, err
	}
	if tag.RowsAffected() == 0 {
		return nil, errMissing
	}
	return struct{}{}, nil
}
