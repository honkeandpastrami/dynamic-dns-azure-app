# dynamic-dns-azure-app

A dynamic DNS endpoint for a zone in Azure DNS, written in Rust. It runs on Azure Functions as a
[custom handler](https://learn.microsoft.com/en-us/azure/azure-functions/functions-custom-handlers).

Routes: `GET /api/update` (key auth) · `GET /api/ready` (key auth, checks DNS zone access) · `GET /api/health` (anonymous, returns `{status, version, commit, python}`; `python` is always `n/a`, kept from when the app was Python)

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

Every merge to `main` is checked and released as `vX.Y.Z`. A deployment's own repository pins a release of the
reusable workflow `deploy-app.yml`, which deploys it and verifies the live app: [docs/deployment.md](docs/deployment.md).
Azure configuration (instance cap, App Insights, roles), parameterized Bicep: [docs/infrastructure.md](docs/infrastructure.md).

## Monitoring

Each `/api/update` call emits one `ddns_event {json}` trace (outcome, status, reason, domain, action, latency). Queries and the workbook: [docs/monitoring.md](docs/monitoring.md).

## Local dev

[rustup](https://rustup.rs) installs the pinned toolchain (`rust-toolchain.toml`) on first use.

```bash
cargo fmt --check && cargo clippy --all-targets && cargo test
```

CI also enforces 90% line coverage: `cargo llvm-cov --fail-under-lines 90`.

To run the app on the real Functions host, with Docker, `musl-tools`, `zip` and `jq` installed:

```bash
scripts/build-package 0.0.0 dev                  # writes release.zip
scripts/tests/package.sh release.zip 0.0.0 dev   # runs it in the host's container and checks the routes
```

| Path | Contents |
|---|---|
| `src/host.rs` | The protocol between the Functions host and the app |
| `src/app.rs` | The three routes |
| `src/request.rs`, `src/validators.rs` | Reading and checking the caller's input |
| `src/dns.rs` | Azure DNS REST calls: login, retries |
| `function/` | `host.json` and one `function.json` per route |
