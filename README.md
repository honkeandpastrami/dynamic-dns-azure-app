# dynamic-dns-azure-app

Routes: `GET /api/update` (key auth) · `GET /api/health` (anonymous)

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

## Local dev

```bash
uv sync
uv run tox
```

To update `src/requirements.txt` after changing dependencies in `pyproject.toml`:
```bash
uv lock
uv run tox -e export
```
