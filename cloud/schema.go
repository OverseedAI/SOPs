package main

import (
	"context"
	"errors"

	"github.com/jackc/pgx/v5/pgxpool"
)

func checkSchema(ctx context.Context, pool *pgxpool.Pool) error {
	_, err := pool.Exec(ctx, `
        SELECT w.head,d.token_hash,i.wrapped,v.payload,r.updated,q.decision
        FROM sops_workspaces w, sops_devices d, sops_invites i, sops_versions v,
             sops_skill_reports r, sops_skill_requests q
        WHERE false
    `)
	if err != nil {
		return err
	}
	var safe bool
	err = pool.QueryRow(ctx, `
        SELECT has_table_privilege('public.sops_versions','INSERT')
            AND NOT has_table_privilege('public.sops_versions','UPDATE,DELETE,TRUNCATE')
            AND NOT has_any_column_privilege('public.sops_versions','UPDATE')
    `).Scan(&safe)
	if err != nil || !safe {
		return errors.New("the service must only read and append to the version store")
	}
	return nil
}
