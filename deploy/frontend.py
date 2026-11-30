"""Deploy only the static Svelte frontend without restarting backend services.

Run from this directory, for example:
    pyinfra inventory.py frontend.py

Uploads `frontend_dist` into a content-addressed release directory, atomically
moves the `current` symlink, and deletes superseded releases. Safe for UI-only
changes that do not require an API or schema migration.
"""

import hashlib
from pathlib import Path
from shlex import quote

from pyinfra import host
from pyinfra.operations import files, server


DEPLOY_DIR = Path(__file__).resolve().parent


def required(name):
    value = host.data.get(name)
    if not value:
        raise ValueError(f"inventory data must set {name!r}")
    return value


def release_id(dist):
    digest = hashlib.sha256()
    for path in sorted(p for p in dist.rglob("*") if p.is_file()):
        digest.update(str(path.relative_to(dist)).encode())
        digest.update(b"\0")
        digest.update(path.read_bytes())
        digest.update(b"\0")
    return digest.hexdigest()[:16]


frontend_dir = host.data.frontend_dir
frontend_dist = (DEPLOY_DIR / required("frontend_dist")).resolve()
if not (frontend_dist / "index.html").is_file():
    raise ValueError(
        f"inventory data 'frontend_dist' ({frontend_dist}) holds no index.html; "
        "build the frontend with `npm ci && npm run build` in frontend2 first"
    )
frontend_current = f"{frontend_dir}/current"
frontend_release = f"{frontend_dir}/releases/{release_id(frontend_dist)}"

files.directory(
    name="Ensure the frontend release directory exists",
    path=frontend_release,
    user="root",
    group="root",
    mode="0755",
)
files.rsync(
    name="Upload the frontend release",
    src=quote(str(frontend_dist) + "/"),
    dest=quote(frontend_release + "/"),
    flags=["-ac", "--chown=root:root", "--chmod=D755,F644"],
)

server.shell(
    name="Publish the frontend release",
    commands=[
        f"""
        if [ "$(readlink {frontend_current} 2>/dev/null)" != "{frontend_release}" ]; then
            ln -sfn {frontend_release} {frontend_current}.new
            mv -Tf {frontend_current}.new {frontend_current}
        fi
        """
    ],
)

server.shell(
    name="Remove superseded frontend releases",
    commands=[
        f"""
        cd {frontend_dir}/releases || exit 0
        live="$(readlink -f {frontend_current} 2>/dev/null || true)"
        for old in */; do
            old="${{old%/}}"
            [ -d "$old" ] || continue
            [ "$(readlink -f "$old")" = "$live" ] || rm -rf -- "$old"
        done
        """
    ],
)
