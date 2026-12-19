package main

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"errors"
	"net/http"
	"strings"

	"github.com/jackc/pgx/v5"
)

const maxActiveInvites = 32

type device struct {
	Workspace string `json:"-"`
	ID        string `json:"device"`
	Label     string `json:"label"`
	Owner     bool   `json:"owner"`
}

type invite struct {
	ID       string `json:"id"`
	Recovery bool   `json:"recovery"`
	Expires  int64  `json:"expires"`
}

func uuid(value string) bool {
	if len(value) != 36 {
		return false
	}
	for index := range len(value) {
		if index == 8 || index == 13 || index == 18 || index == 23 {
			if value[index] != '-' {
				return false
			}
		} else if !lowerHexDigit(value[index]) {
			return false
		}
	}
	return true
}

func lowerHexDigit(char byte) bool {
	return char >= '0' && char <= '9' || char >= 'a' && char <= 'f'
}

func hashText(value string) bool {
	if len(value) != 64 {
		return false
	}
	for index := range len(value) {
		if !lowerHexDigit(value[index]) {
			return false
		}
	}
	return true
}

func bootstrapConfig(raw string) (map[string][32]byte, error) {
	invalid := errors.New("invalid SOPS_BOOTSTRAPS")
	result := make(map[string][32]byte)
	if raw == "" {
		return result, nil
	}
	fields, err := jsonObject(strings.NewReader(raw), 0)
	if err != nil {
		return nil, invalid
	}
	for id, field := range fields {
		var value string
		if !uuid(id) || json.Unmarshal(field, &value) != nil || !hashText(value) {
			return nil, invalid
		}
		var digest [32]byte
		_, _ = hex.Decode(digest[:], []byte(value))
		result[id] = digest
	}
	return result, nil
}

func bearerHash(headers []string) ([32]byte, error) {
	if len(headers) == 1 {
		scheme, token, found := strings.Cut(headers[0], " ")
		if found && strings.EqualFold(scheme, "Bearer") && hashText(token) {
			return sha256.Sum256([]byte(token)), nil
		}
	}
	return [32]byte{}, errUnauthorized
}

func authenticate(ctx context.Context, tx pgx.Tx, hash [32]byte) (device, error) {
	var actor device
	err := tx.QueryRow(ctx, `
		SELECT workspace::text, id::text, owner FROM sops_devices WHERE token_hash = $1 AND active
	`, hash[:]).Scan(&actor.Workspace, &actor.ID, &actor.Owner)
	if errors.Is(err, pgx.ErrNoRows) {
		return device{}, errUnauthorized
	}
	return actor, err
}

func lockWorkspace(ctx context.Context, tx pgx.Tx, workspace string) error {
	var id string
	return tx.QueryRow(ctx, "SELECT id::text FROM sops_workspaces WHERE id = $1 FOR UPDATE", workspace).Scan(&id)
}

func lockDevice(ctx context.Context, tx pgx.Tx, actor device) error {
	if err := lockWorkspace(ctx, tx, actor.Workspace); err != nil {
		return err
	}
	var active bool
	err := tx.QueryRow(ctx, `
		SELECT active FROM sops_devices WHERE workspace = $1 AND id = $2
	`, actor.Workspace, actor.ID).Scan(&active)
	if errors.Is(err, pgx.ErrNoRows) || err == nil && !active {
		return errUnauthorized
	}
	return err
}

func (s *service) openInvitation(w http.ResponseWriter, r *http.Request) (any, error) {
	var workspace, code string
	if err := readJSON(w, r, smallBody, map[string]any{"workspace": &workspace, "code": &code}); err != nil {
		return nil, err
	}
	if !uuid(workspace) || !hashText(code) {
		return nil, errInvalid
	}
	digest := sha256.Sum256([]byte(code))
	var wrapped string
	err := s.pool.QueryRow(r.Context(), `
        SELECT wrapped FROM sops_invites
        WHERE workspace=$1 AND code_hash=$2 AND NOT closed AND expires > statement_timestamp()
    `, workspace, digest[:]).Scan(&wrapped)
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, errForbidden
	}
	if err != nil {
		return nil, err
	}
	return map[string]string{"wrapped": wrapped}, nil
}

func (s *service) enroll(w http.ResponseWriter, r *http.Request) (any, error) {
	var workspace, id, label, code, token string
	var initial bool
	err := readJSON(w, r, smallBody, map[string]any{
		"workspace": &workspace, "device": &id, "label": &label, "code": &code, "token_hash": &token, "initial": &initial,
	})
	if err != nil {
		return nil, err
	}
	if !uuid(workspace) || !uuid(id) || !hashText(code) || !hashText(token) {
		return nil, errInvalid
	}
	if _, err := decodeOpaque(label, maxLabel); err != nil {
		return nil, err
	}
	codeHash := sha256.Sum256([]byte(code))
	tokenHash, _ := hex.DecodeString(token)

	ctx := r.Context()
	tx, err := s.pool.BeginTx(ctx, pgx.TxOptions{IsoLevel: pgx.ReadCommitted})
	if err != nil {
		return nil, errUnavailable
	}
	defer tx.Rollback(ctx)

	fresh := false
	if bootstrap, allowed := s.bootstraps[workspace]; allowed && subtle.ConstantTimeCompare(bootstrap[:], codeHash[:]) == 1 {
		tag, err := tx.Exec(ctx, "INSERT INTO sops_workspaces (id) VALUES ($1) ON CONFLICT DO NOTHING", workspace)
		if err != nil {
			return nil, err
		}
		fresh = tag.RowsAffected() == 1
	}
	if err := lockWorkspace(ctx, tx, workspace); err != nil {
		if errors.Is(err, pgx.ErrNoRows) {
			return nil, errForbidden
		}
		return nil, err
	}

	var result struct {
		Owner bool `json:"owner"`
	}
	var exact bool
	err = tx.QueryRow(ctx, `
		SELECT owner, active AND label = $3 AND code_hash = $4 AND token_hash = $5
		FROM sops_devices WHERE workspace = $1 AND id = $2
	`, workspace, id, label, codeHash[:], tokenHash).Scan(&result.Owner, &exact)
	if err == nil {
		if !exact {
			return nil, errForbidden
		}
		return result, tx.Commit(ctx)
	}
	if !errors.Is(err, pgx.ErrNoRows) {
		return nil, err
	}
	result.Owner = fresh
	if fresh != initial {
		return nil, errForbidden
	}
	if !fresh {
		err := tx.QueryRow(ctx, `
			UPDATE sops_invites SET closed = true, wrapped = NULL
			WHERE workspace = $1 AND code_hash = $2 AND NOT closed AND expires > statement_timestamp()
			RETURNING recovery
		`, workspace, codeHash[:]).Scan(&result.Owner)
		if errors.Is(err, pgx.ErrNoRows) {
			return nil, errForbidden
		}
		if err != nil {
			return nil, err
		}
	}
	tag, err := tx.Exec(ctx, `
		INSERT INTO sops_devices (workspace, id, label, token_hash, code_hash, owner)
		VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING
	`, workspace, id, label, tokenHash, codeHash[:], result.Owner)
	if err != nil {
		return nil, err
	}
	if tag.RowsAffected() != 1 {
		return nil, errForbidden
	}
	return result, tx.Commit(ctx)
}

func status(_ http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	ctx := r.Context()
	result := struct {
		Workspace string   `json:"workspace"`
		Device    string   `json:"device"`
		Owner     bool     `json:"owner"`
		Head      int64    `json:"head"`
		Devices   []device `json:"devices"`
		Invites   []invite `json:"invites"`
		Skills    bool     `json:"skills"`
	}{
		Workspace: actor.Workspace, Device: actor.ID, Owner: actor.Owner,
		Devices: []device{}, Invites: []invite{}, Skills: true,
	}
	if err := tx.QueryRow(ctx, "SELECT head FROM sops_workspaces WHERE id = $1", actor.Workspace).Scan(&result.Head); err != nil {
		return nil, err
	}
	rows, err := tx.Query(ctx, `
		SELECT id::text, label, owner FROM sops_devices
		WHERE workspace = $1 AND active ORDER BY id
	`, actor.Workspace)
	if err != nil {
		return nil, err
	}
	for rows.Next() {
		var member device
		if err := rows.Scan(&member.ID, &member.Label, &member.Owner); err != nil {
			rows.Close()
			return nil, err
		}
		result.Devices = append(result.Devices, member)
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	if !actor.Owner {
		return result, nil
	}

	rows, err = tx.Query(ctx, `
		SELECT id::text, recovery, floor(extract(epoch FROM expires))::bigint FROM sops_invites
		WHERE workspace = $1 AND NOT closed AND expires > statement_timestamp() ORDER BY expires, id
	`, actor.Workspace)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	for rows.Next() {
		var active invite
		if err := rows.Scan(&active.ID, &active.Recovery, &active.Expires); err != nil {
			return nil, err
		}
		result.Invites = append(result.Invites, active)
	}
	return result, rows.Err()
}

func createInvite(w http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	if !actor.Owner {
		return nil, errForbidden
	}
	var id, code, wrapped string
	var recovery bool
	if err := readJSON(w, r, smallBody, map[string]any{"id": &id, "code_hash": &code, "recovery": &recovery, "wrapped": &wrapped}); err != nil {
		return nil, err
	}
	if !uuid(id) || !hashText(code) {
		return nil, errInvalid
	}
	sealed, decodeErr := decodeOpaque(wrapped, 72)
	if decodeErr != nil || len(sealed) != 72 {
		return nil, errInvalid
	}
	codeHash, _ := hex.DecodeString(code)
	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}

	var count int
	var hasRecovery, usedCode bool
	err := tx.QueryRow(ctx, `
		SELECT count(*), coalesce(bool_or(recovery), false),
			EXISTS (SELECT 1 FROM sops_devices WHERE workspace = $1 AND code_hash = $2)
		FROM sops_invites WHERE workspace = $1 AND NOT closed AND expires > statement_timestamp()
	`, actor.Workspace, codeHash).Scan(&count, &hasRecovery, &usedCode)
	if err != nil {
		return nil, err
	}
	if count >= maxActiveInvites || recovery && hasRecovery || usedCode {
		return nil, errConflict
	}
	var result struct {
		Expires int64 `json:"expires"`
	}
	err = tx.QueryRow(ctx, `
		INSERT INTO sops_invites (workspace, id, code_hash, recovery, wrapped, expires)
		VALUES ($1, $2, $3, $4, $5, date_trunc('second', statement_timestamp()) +
			CASE WHEN $4 THEN interval '1 year' ELSE interval '15 minutes' END)
		ON CONFLICT DO NOTHING
		RETURNING floor(extract(epoch FROM expires))::bigint
	`, actor.Workspace, id, codeHash, recovery, wrapped).Scan(&result.Expires)
	if errors.Is(err, pgx.ErrNoRows) {
		return nil, errConflict
	}
	return result, err
}

func cancelInvite(_ http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	if !actor.Owner {
		return nil, errForbidden
	}
	id := strings.TrimPrefix(r.URL.Path, "/v1/invites/")
	if !uuid(id) {
		return nil, errInvalid
	}
	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}
	tag, err := tx.Exec(ctx, `
		UPDATE sops_invites SET closed = true, wrapped = NULL
		WHERE workspace = $1 AND id = $2 AND NOT closed AND expires > statement_timestamp()
	`, actor.Workspace, id)
	if err != nil {
		return nil, err
	}
	if tag.RowsAffected() == 0 {
		return nil, errMissing
	}
	return struct{}{}, nil
}

func revokeDevice(_ http.ResponseWriter, r *http.Request, tx pgx.Tx, actor device) (any, error) {
	id := strings.TrimPrefix(r.URL.Path, "/v1/devices/")
	if !uuid(id) {
		return nil, errInvalid
	}
	if !actor.Owner && actor.ID != id {
		return nil, errForbidden
	}
	ctx := r.Context()
	if err := lockDevice(ctx, tx, actor); err != nil {
		return nil, err
	}
	if actor.Owner && actor.ID == id {
		var anotherOwner bool
		err := tx.QueryRow(ctx, `
			SELECT EXISTS (SELECT 1 FROM sops_devices WHERE workspace = $1 AND id <> $2 AND active AND owner)
		`, actor.Workspace, id).Scan(&anotherOwner)
		if err != nil {
			return nil, err
		}
		if !anotherOwner {
			return nil, errConflict
		}
	}
	tag, err := tx.Exec(ctx, `
		UPDATE sops_devices SET active = false WHERE workspace = $1 AND id = $2 AND active
	`, actor.Workspace, id)
	if err != nil {
		return nil, err
	}
	if tag.RowsAffected() == 0 {
		return nil, errMissing
	}
	return struct{}{}, clearSkillActivity(ctx, tx, actor.Workspace, id)
}
