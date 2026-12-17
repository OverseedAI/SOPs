BEGIN;
SELECT pg_advisory_xact_lock(2288467416046727379);

CREATE TABLE IF NOT EXISTS public.sops_workspaces (
    id uuid PRIMARY KEY,
    head bigint NOT NULL DEFAULT 0 CHECK (head BETWEEN 0 AND 10000),
    payload_bytes bigint NOT NULL DEFAULT 0 CHECK (payload_bytes BETWEEN 0 AND 536870912)
);

CREATE TABLE IF NOT EXISTS public.sops_devices (
    workspace uuid NOT NULL REFERENCES public.sops_workspaces(id),
    id uuid NOT NULL,
    label text NOT NULL,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    code_hash bytea NOT NULL CHECK (octet_length(code_hash) = 32),
    owner boolean NOT NULL,
    active boolean NOT NULL DEFAULT true,
    PRIMARY KEY (workspace, id),
    UNIQUE (workspace, code_hash)
);

CREATE TABLE IF NOT EXISTS public.sops_invites (
    workspace uuid NOT NULL REFERENCES public.sops_workspaces(id),
    id uuid NOT NULL,
    code_hash bytea NOT NULL CHECK (octet_length(code_hash) = 32),
    recovery boolean NOT NULL,
    expires timestamptz NOT NULL,
    closed boolean NOT NULL DEFAULT false,
    wrapped text,
    CHECK ((closed AND wrapped IS NULL) OR (NOT closed AND wrapped IS NOT NULL AND length(wrapped) = 96)),
    PRIMARY KEY (workspace, id),
    UNIQUE (workspace, code_hash)
);

CREATE INDEX IF NOT EXISTS sops_invites_open ON public.sops_invites (workspace, expires) WHERE NOT closed;

CREATE TABLE IF NOT EXISTS public.sops_versions (
    workspace uuid NOT NULL,
    version bigint NOT NULL CHECK (version BETWEEN 1 AND 10000),
    parent bigint NOT NULL CHECK (parent = version - 1),
    device uuid NOT NULL,
    request uuid NOT NULL,
    created timestamptz NOT NULL DEFAULT statement_timestamp(),
    payload bytea NOT NULL CHECK (octet_length(payload) <= 6291712),
    PRIMARY KEY (workspace, version),
    UNIQUE (workspace, request),
    FOREIGN KEY (workspace, device) REFERENCES public.sops_devices(workspace, id)
);

REVOKE CREATE ON SCHEMA public FROM PUBLIC;
REVOKE CREATE ON SCHEMA public FROM sops_service;
GRANT USAGE ON SCHEMA public TO sops_service;
GRANT SELECT, INSERT, UPDATE (head, payload_bytes) ON public.sops_workspaces TO sops_service;
GRANT SELECT, INSERT, UPDATE (active) ON public.sops_devices TO sops_service;
GRANT SELECT, INSERT, UPDATE (closed, wrapped) ON public.sops_invites TO sops_service;
GRANT SELECT, INSERT ON public.sops_versions TO sops_service;
COMMIT;
