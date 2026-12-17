import argparse
import base64
import hashlib
import json
import os
import secrets
import uuid
from pathlib import Path
from urllib.parse import urlsplit


def write_new(path, value):
    with open(path, "x", encoding="utf-8", opener=lambda name, flags: os.open(name, flags, 0o600)) as file:
        file.write(value + "\n")


def main():
    parser = argparse.ArgumentParser(description="Prepare one private SOPs workspace. Keep both output files private.")
    parser.add_argument("directory", type=Path, help="A new directory outside the repository")
    parser.add_argument("--origin", help="HTTPS service origin. Omit for local Docker development.")
    args = parser.parse_args()
    origin = args.origin or "http://127.0.0.1:17682"
    url = urlsplit(origin)
    if args.origin and (
        url.scheme != "https" or not url.hostname or "." not in url.hostname or url.username
        or url.password or origin != f"https://{url.netloc}" or url.netloc != url.netloc.lower()
    ):
        parser.error("Pass an HTTPS origin with no credentials, path or trailing slash.")
    if Path(__file__).resolve().parent.parent in [args.directory.resolve(), *args.directory.resolve().parents]:
        parser.error("Choose a directory outside the repository.")
    workspace = str(uuid.uuid4())
    code = secrets.token_hex(32)
    invitation = {"origin": origin, "workspace": workspace, "code": code}
    digest = hashlib.sha256(code.encode()).hexdigest()
    config = json.dumps({workspace: digest}, separators=(",", ":"))
    encoded = base64.urlsafe_b64encode(json.dumps(invitation, separators=(",", ":")).encode()).decode().rstrip("=")
    args.directory.mkdir(mode=0o700)
    write_new(args.directory / "Owner.sops-invite", "SOPS1-" + encoded)
    if args.origin:
        write_new(args.directory / "bootstraps.json", config)
    else:
        write_new(args.directory / "local.env", "\n".join((
            f"SOPS_BOOTSTRAPS='{config}'",
            "SOPS_DB_ADMIN_PASSWORD=" + secrets.token_hex(32),
            "SOPS_DB_PASSWORD=" + secrets.token_hex(32),
        )))
    print("Created the owner invitation and server configuration in", args.directory)


if __name__ == "__main__":
    main()
