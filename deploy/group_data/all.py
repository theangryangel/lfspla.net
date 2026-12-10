# Non-secret defaults. Per-host inventory data may override these values.

app_user = "lfsplanet"
app_group = "lfsplanet"
app_root = "/opt/lfsplanet"
config_dir = "/etc/lfsplanet"
state_dir = "/var/lib/lfsplanet"
eras_source = "../assets/eras"
tracks_source = "../assets/tracks"
vehicles_source = "../assets/vehicles"
community_source = "../assets/community"
badges_source = "../assets/badges"
zinc_source = "../assets/zinc"
max_spr_upload_bytes = "2 MiB"
webhook_workers = 3
zinc_restart_after_seconds = 120
zinc_practice_seconds = 30
zinc_join_url = "lfs://join=lfspla.net%20ZINC"
zinc_motd = {
    "title": "ZINC Is Not CTRA",
    "lines": [
        "A tribute to clean community racing.",
        "^3ZINC is in testing. Expect bugs, rule changes, and possible^7",
        "^3points or Safety Rating resets while we tune things.^7",
        "Clean finishes earn points (+1, plus +3/+2/+1 podium bonuses with 2+ starters).",
        "Earn points and Safety Rating to unlock faster cars and classes.",
        "Type ^3!help^7 for commands.",
        "Thanks for testing with us!",
    ],
    "button": "LET'S RACE",
}

# Frontend releases live in content-addressed directories under
# `frontend_dir/releases`, with `frontend_dir/current` symlinked to the live one.
# Only the live release is retained; see README.md.
frontend_dir = "/opt/lfsplanet/frontend"

# Response security policy for the whole site. Caddy applies this to the static
# frontend and to proxied API responses alike; the application sets none of it.
# `style-src` and `font-src` admit Google Fonts, `img-src` admits the country
# flag CDN, and `script-src` needs 'unsafe-inline' for SvelteKit's bootstrap.
# Deployment also adds the configured S3 origin to image sources.
content_security_policy = (
    "default-src 'self'; "
    "script-src 'self' 'unsafe-inline'; "
    "style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; "
    "img-src 'self' data: https://flagcdn.com; "
    "font-src 'self' data: https://fonts.gstatic.com; "
    "connect-src 'self'; "
    "object-src 'none'; "
    "base-uri 'self'; "
    "frame-ancestors 'none'; "
    "form-action 'self'"
)

# Pyinfra runs remote state-changing operations through sudo by default.
_sudo = True
