"""Deploy the standalone ZINC InSim binary and restart lfsplanet-zinc.service.

Run from this directory, for example:
    pyinfra inventory.py zinc.py

Independent of `deploy.py` so web/validator releases do not interrupt live
racing, and ZINC updates do not put the website into maintenance mode.
"""

from pyinfra import host
from pyinfra.operations import files, systemd


def required(name):
    value = host.data.get(name)
    if not value:
        raise ValueError(f"inventory data must set {name!r}")
    return value


app_root = host.data.app_root
zinc_binary = required("zinc_binary")

files.template(
    name="Install lfsplanet-zinc.service",
    src="templates/lfsplanet-zinc.service.j2",
    dest="/etc/systemd/system/lfsplanet-zinc.service",
    user="root",
    group="root",
    mode="0644",
)

systemd.daemon_reload(name="Reload systemd after lfsplanet-zinc unit changes")

systemd.service(
    name="Stop lfsplanet-zinc before replacing the binary",
    service="lfsplanet-zinc.service",
    running=False,
)

files.put(
    name="Replace the zinc binary",
    src=zinc_binary,
    dest=f"{app_root}/lfsplanet-zinc",
    user="root",
    group="root",
    mode="0755",
)

systemd.service(
    name="Enable and restart lfsplanet-zinc",
    service="lfsplanet-zinc.service",
    running=True,
    restarted=True,
    enabled=True,
)
