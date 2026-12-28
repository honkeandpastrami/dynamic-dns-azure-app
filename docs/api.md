# API

| Route | Auth | Purpose |
|---|---|---|
| `GET /api/update` | Function key | Update or delete a domain's A and AAAA records |
| `GET /api/ready` | Function key | Check access to the DNS zone |
| `GET /api/health` | None | Report status, version and commit |

Pass the function key as the `code` parameter or the `x-functions-key` header.

## `/api/update` parameters

| Parameter | Description |
|---|---|
| `domain` | Record set name within the DNS zone |
| `ip` | IPv4 or IPv6 address. Default: the caller's address, from `X-Forwarded-For` |
| `ipv6` | IPv6 address. Default: the `X-Forwarded-For-IPv6` or `X-Real-IP-IPv6` header |
| `clear` | `true` deletes both records; no address needed |
| `verbose` | `true` returns details instead of only `OK` or `KO` |
