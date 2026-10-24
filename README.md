# dynamic-dns-azure-app

Routes: `GET /api/update` (key auth) · `GET /api/ready` (key auth, checks DNS zone access) · `GET /api/health` (anonymous, returns `{status, version, commit, python}`)

## Query parameters

| Param | Description |
|-------|-------------|
| `domain` | Record set name within the DNS zone |
| `ip` | IPv4 address; falls back to `X-Forwarded-For` header, version auto-detected |
| `ipv6` | IPv6 address; falls back to `X-Forwarded-For-IPv6` / `X-Real-IP-IPv6` headers |
| `clear` | `true` — delete A and AAAA records; `ip` not required |
| `verbose` | `true` — multi-line response body instead of bare `OK`/`KO` |

## Required environment variables

```
AZURE_RESOURCE_GROUP
AZURE_DNS_ZONE
AZURE_SUBSCRIPTION_ID   # optional — auto-discovered via managed identity if absent
```

## Deploy

Every merge to `main` is checked, deployed, verified against the live app and released as `vX.Y.Z`.
Rollback, versioning rules and the smoke test: [docs/deployment.md](docs/deployment.md).
Azure configuration (instance cap, App Insights, role) as Bicep: [docs/infrastructure.md](docs/infrastructure.md).

## Monitoring

Each `/api/update` call emits one `ddns_event {json}` trace (outcome, status, reason, domain, action, latency). Queries and the workbook: [docs/monitoring.md](docs/monitoring.md).

## Local dev

```bash
uv sync
uv run ruff check . && uv run ruff format --check . && uv run ty check src && uv run pytest
```

Tests enforce a 90% coverage gate (`pyproject.toml`).

Dependencies are pinned in `uv.lock`. `src/requirements.txt` is generated from it at deploy time (not committed),
so Dependabot's lockfile-only updates need no follow-up. To add or upgrade:
```bash
uv add <package>      # or: uv lock --upgrade
uv audit              # known-vulnerability check, also run weekly in CI
```
