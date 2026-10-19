# dynamic-dns-azure-app

Routes: `GET /api/update` (key auth) · `GET /api/ready` (key auth, checks DNS zone access) · `GET /api/health` (anonymous, returns `{status, commit, python}`)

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

Every merge to `main` runs the checks, deploys to Azure, then verifies the live app (`scripts/smoke_test.sh`):
the new commit must answer on `/api/health`, `/api/ready` must pass, and a real update and clear against the
scratch record `ddns-ci` must succeed. The function key is read at run time with `az`, never stored as a secret.

**Rollback:** Actions > Deploy > Run workflow, with `ref` set to an earlier commit SHA or tag. It redeploys and
verifies that version.

`scripts/test_live.sh` runs the same style of checks by hand against any URL (see `env.example`).

## Monitoring

Each `/api/update` call emits one `ddns_event {json}` trace (outcome, status, reason, domain, action, latency). Ready-made KQL is in `ops/queries.kql`.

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
