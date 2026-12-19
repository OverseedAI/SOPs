# SOPs private sync

This is an optional, invite-only version store. People using the app can follow the [desktop walkthrough](../docs/preview.md#private-sync). Operators manage the service and backups. They do not need a copy of an owner's workspace key.

Automatic sync defaults to on for each enrolled connection on each computer. Clients wait for the first explicit publish or receive review before syncing files. They use the existing encrypted version API for reviewed saves and clean incoming updates. The automatic sync preference, file approvals and upload queue live on the client. Automatic sync requires no server changes or database migration.

## Data and trust

The [desktop and CLI client](../crates/core/src/cloud/mod.rs) keeps a workspace key and a separate device secret in the operating system credential store. The client encrypts the version, including file names, text and the sender label, with XChaCha20-Poly1305. It also encrypts the computer name shown in the access list. The version's authenticated context binds the workspace, computer, version number and request ID. The Go service stores ciphertext and returns it to authorized computers. It never executes a skill or sends a command to an agent.

PostgreSQL sees opaque identifiers, membership and owner flags, token hashes, invitation state, request IDs, version numbers, times and sizes. The HTTPS endpoint handles bearer credentials and invitation codes. Disable body and authorization logging at proxies. Anyone controlling an enrolled computer can read all published history and publish another version. This design relies on the service for ordering and access control. It does not provide independent author signatures or protection against all forms of server rollback.

[Skill availability](../docs/preview.md#skill-availability) is opt-in on each computer. The client encrypts a report of app identifiers, display names and placement states for approved skills. Reports and requests use separate authenticated contexts and never enter version history. Only the sender and recipient can retrieve a request through the API. The service sees routing identifiers and the decision. A reviewed request can produce a local draft. The receiving computer separately reviews and applies its own files.

An operator issues one initial owner credential. The first computer generates the workspace key locally. For later invitations, the client generates a separate key to encrypt a copy of the workspace key. The one-use file holds that wrapping key, the server origin, workspace ID and an authorization code. The service holds the encrypted copy and a code hash. Enrollment consumes the invitation. Cancellation or consumption clears the encrypted copy. Treat the file like a password.

A normal invitation lasts 15 minutes. A one-use recovery file adds another owner and lasts one year. Each workspace allows 32 outstanding invitations including at most one recovery file. The initial owner file is different. It remains usable until claimed or withdrawn from the service configuration. It cannot recover an existing workspace. Remove an unused hash to cancel an initial invitation.

An owner can revoke a computer's future access. Revocation leaves existing plaintext, prior keys and earlier copies intact. If the key may be compromised, provision a new workspace with a fresh key, authorize only trusted computers, and review what to publish again. Rotate any exposed secrets separately. The pilot has no automatic key rotation, public registration, billing or managed key recovery.

## Local walkthrough

From the project root, use a new directory and a unique Compose project. The following Bash commands use fictional data. The local services bind only to loopback. Docker must have a free subnet and free ports 17682 and 15473. Override `SOPS_SYNC_SUBNET` or `SOPS_DB_PORT` before starting if needed. The example owner file uses port 17682.

```sh
umask 077
trial="$(mktemp -d)"
python3 cloud/bootstrap.py "$trial/access"
project="sops-test-$(date +%s)"
compose=(docker compose -p "$project" --env-file "$trial/access/local.env" --profile cloud)
"${compose[@]}" up --build sync
```

Keep that process open. In a second terminal at the repository root, set `trial` to the same absolute directory. Build only the disposable client for this walkthrough. It puts fixture keys in the isolated profile and permits HTTP on 127.0.0.1. **Never use this feature with real accounts or publish a build that enables it.**

```sh
export SOPS_PROFILE="$trial/first"
export CARGO_TARGET_DIR="$trial/target"
cargo build --locked -p sopsctl --features disposable-test
cli="$CARGO_TARGET_DIR/debug/sopsctl"
"$cli" init --name Orchid
"$cli" cloud join --name Orchid --server http://127.0.0.1:17682 --code-file "$trial/access/Owner.sops-invite"
"$cli" edit --shared
"$cli" apply --sources-only
"$cli" cloud publish --dry-run --show-text
read -r -p "Publication review ID: " review_id
"$cli" cloud publish --confirm "$review_id"
"$cli" cloud invite --output "$trial/second.sops-invite"
export SOPS_PROFILE="$trial/second"
"$cli" init --name Cedar
"$cli" cloud join --name Cedar --server http://127.0.0.1:17682 --code-file "$trial/second.sops-invite"
"$cli" cloud history
"$cli" cloud receive 1 --dry-run --show-text
read -r -p "Receive review ID: " review_id
"$cli" cloud receive 1 --confirm "$review_id"
```

Enter fictional notes in the editor. Inspect each review and copy the ID from that same review. The ID changes when the reviewed inputs change. For scripts use the [review ID flow](../docs/preview.md#private-sync-commands). Test a competing change on the other profile, confirm a stale review fails and check the history after a restart. For a desktop check, use the same isolated profile with `pnpm exec tauri dev --features disposable-test` after installing the [desktop prerequisites](../README.md#build-locally).

With those two disposable profiles, confirm the first publish and receive establish automatic sync. On Orchid, edit the shared file again and confirm `apply --sources-only`. Run `cloud sync --yes` on Orchid, then on Cedar. Confirm a new version in `cloud history`, the received source edit and the local recovery entry on Cedar. Use `cloud local` and `cloud status` to check preferences. Queue another fictional edit, run `cloud automatic off --yes`, and confirm a single sync pass keeps the edit local and leaves the latest version alone. Confirm you can still publish and receive with explicit review. See the [desktop release checks](../docs/specs/desktop.md#automatic-private-sync) for retry and review cases.

Stop the server with Ctrl+C in the first terminal. Run `"${compose[@]}" down`. Only for a disposable trial, add `--volumes` to delete its test database. Remove the trial folder after stopping all clients. The Docker build runs the fast Go tests. The manual walkthrough stays outside the automated suite.

## Deploy on DigitalOcean

For an existing pilot, apply the current [schema.sql](schema.sql) as the database owner before deploying the new image. It adds the report and request tables and grants the service scoped access. Previous images ignore these tables. Clients connected to older servers can still manage local copies. Reporting requires the `skills` capability in the status response.

Use a separate project and a dedicated managed PostgreSQL 17 cluster. The [example App Platform spec](digitalocean.example.yaml) uses one small service and an existing cluster in the same region and VPC. Review the cost before provisioning. Keep rendered specs, access files, certificate material and database credentials outside the checkout.

1. Create the database `sops` and the login `sops_service` with a provider-generated credential. Keep the schema and database owned by an administrator. Configure trusted sources before use. From an authorized administrator connection with hostname verification and the provider CA, apply [schema.sql](schema.sql) to `sops` with `psql -X -v ON_ERROR_STOP=1 -f cloud/schema.sql`. Use a private password file. The local Compose initialization script is only for the disposable Docker database.
2. Build a Linux amd64 image from the `cloud` directory, push to a private registry and pin the resulting digest. The runtime uses UID 65532. The service checks schema access on startup. It must have SELECT and INSERT on versions and cannot have UPDATE, DELETE or TRUNCATE on them.
3. Copy the example spec outside the checkout. Replace the VPC, registry, cluster name and digest placeholders. Preserve the database bindings literally. Keep `SOPS_BOOTSTRAPS` empty as `{}` until the HTTPS origin is known. Use the App Platform CLI to validate and propose the spec, then deploy into the intended project.
4. Restrict the database to the app and its [private VPC egress address](https://docs.digitalocean.com/products/app-platform/how-to/enable-vpc/). Remove temporary administrator access. Confirm `DATABASE_URL` resolves to the private database endpoint and `DATABASE_CA_CERT` supplies the cluster CA. The service checks the hostname and certificate. Never use `sslmode=disable` in a hosted deployment.
5. Confirm `GET /healthz` returns 200 and unauthenticated `GET /v1/status` returns 401. The API is reachable over HTTPS, with no public workspace creation. Health checks include a database ping.

The following commands assume an authenticated `doctl`, a private file in `$spec`, and a named `$project_id`. Never print a rendered file containing secrets. Use `doctl projects resources list` to verify the database and app belong to the same intended project.

```sh
doctl apps spec validate --schema-only "$spec" >/dev/null
doctl apps propose --spec "$spec" -o json | jq 'if type == "array" then .[0].app_cost else .app_cost end'
doctl projects resources assign "$project_id" --resource "do:dbaas:$database_id"
doctl apps create --spec "$spec" --project-id "$project_id"
doctl projects resources list "$project_id"
```

### Issue an owner file

Set `origin` to the exact HTTPS origin with no path or trailing slash. Use a private directory outside the project.

```sh
umask 077
access="$(mktemp -d)"
python3 cloud/bootstrap.py "$access/owner" --origin "$origin"
```

Merge the map in `owner/bootstraps.json` into the service's encrypted `SOPS_BOOTSTRAPS` runtime variable in the private spec. Preserve any other pending approvals. It maps random workspace IDs to SHA-256 hashes of random owner codes. **Never put the invitation file, a user's note or a workspace encryption key in the spec.** Use `doctl apps propose --app "$app_id" --spec "$spec"` privately, then `doctl apps update "$app_id" --spec "$spec" --wait`. Recheck the active deployment, private network, cost, health and project assignment. Transfer only `Owner.sops-invite` directly to the intended owner. An existing workspace cannot be claimed again with that file. Clean up operator copies after secure delivery.

### Operate and recover

- Check `GET /healthz`, database capacity, backup availability and deployment health. Never log request bodies, tokens or invitation files. For a release, deploy a reviewed image digest, keeping the previous digest for rollback. Preserve the origin, database, grants, network and secret bindings. Validate with a disposable workspace before inviting users.
- An application rollback changes the image only. The schema is administered separately. Verify compatibility before switching. The service never migrates production tables on startup.
- To recover a failed database, pause writes, restore the managed backup to a separate cluster, restrict its trusted sources, and verify grants, version counts, workspace heads and the newest records against the last known healthy state. Check for restored authorizations that were later revoked. Invalidate outstanding invitations, restore missed revocations and remove obsolete bootstrap approvals before reopening access. Reconnect the existing service to the verified cluster. Confirm an enrolled client can decrypt history. Keep the original database until the recovery is checked.
- A device that observed a newer head rejects an older history. Investigate discrepancies before resuming writes. Do not erase client state to bypass this check. A provider backup restores only data present at the recovery point. Older backups can retain previous access state. Losing all copies of the encryption key and usable invitations makes version contents unrecoverable.
- A mistakenly published version stays readable in history. Rotate any sensitive value, revoke untrusted access and contact the operator about retirement of the workspace and its backups. The app has no history erasure or automatic retention cleanup.

## Service contract

The API uses JSON. Except for health, opening an invitation and enrollment, calls require the computer's bearer token. Each authorized request resolves its workspace from the token. Writes are serialized by workspace. The client generates a fresh random request ID and encrypts the complete version against its parent number plus one. If two computers publish against the same parent, only the first wins. An exact transport retry returns the original version. A conflicting write returns the client to review.

| Operation | Effect |
| --- | --- |
| `POST /v1/open` | Retrieve the encrypted key copy for a live invitation. |
| `POST /v1/enroll` | Claim a bootstrap or consume an invitation. An interrupted enrollment can be repeated with the original device parameters. |
| `GET /v1/status` | Read the latest number, membership and owner-visible invitations. |
| `POST /v1/invites`, `DELETE /v1/invites/{id}` | Issue or cancel access as an owner. |
| `DELETE /v1/devices/{id}` | Leave, or remove another computer as an owner. Keep at least one owner. |
| `GET /v1/versions?before=N` | Read up to 30 history entries, newest first. Omit the parameter for the latest page. |
| `GET /v1/versions/{number}` | Retrieve an encrypted version. |
| `POST /v1/versions` | Append a version. HTTP 409 requires another review. |
| `GET /v1/skills` | Read up to 64 latest peer reports and this computer’s requests for the current version. |
| `POST /v1/skills` | Replace this computer’s encrypted report for the current version and read the same activity. |
| `DELETE /v1/skills` | Withdraw this computer’s report and requests. Revoking a computer also clears both. |
| `POST /v1/skill-requests` | Request a copy change on an active peer with a current report less than 15 minutes old. |
| `POST /v1/skill-requests/{id}` | The target records a pending request as reviewed or declined. |
| `DELETE /v1/skill-requests/{id}` | The sender cancels a pending request or dismisses a response. |

Each computer has at most one report of up to 64 KiB. Reports disappear from reads after seven days. Requests are limited to 2 KiB each and 128 per workspace. They expire when the version changes or after 24 hours. The next successful report or request submission removes expired rows. Earlier database backups can still contain them.

Each version can contain up to 256 text files, 2 MiB per file and 6 MiB for the serialized snapshot before encryption. Each workspace is capped at 10,000 versions or 512 MiB of encrypted payloads. Limits reject new writes. They never prune older versions. This is a single-service, single-database pilot. Run a separate operational and security review before opening it to public registration.
