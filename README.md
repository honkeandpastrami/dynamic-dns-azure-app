# dynamic-dns-azure-app

Updates A and AAAA records in an Azure DNS zone over HTTP. A Rust
[custom handler](https://learn.microsoft.com/en-us/azure/azure-functions/functions-custom-handlers) on Azure Functions.

Routes: `GET /api/update` (key auth) · `GET /api/ready` (key auth, checks DNS zone access) · `GET /api/health` (anonymous, returns `{status, version, commit}`)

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

Needs [rustup](https://rustup.rs); `rust-toolchain.toml` pins the toolchain.

```bash
cargo fmt --check && cargo clippy --all-targets && cargo test
```

Run the package on the Functions host (needs Docker, `musl-tools`, `zip`, `jq`):

```bash
scripts/build-package 0.0.0 dev
scripts/tests/package.sh release.zip 0.0.0 dev
```

CI also requires 90% line coverage: `cargo llvm-cov --fail-under-lines 90`.

| Path | Contents |
|---|---|
| `src/host.rs` | Custom handler protocol |
| `src/app.rs` | Routes |
| `src/request.rs`, `src/validators.rs` | Input parsing and validation |
| `src/dns.rs` | Azure DNS REST client |
| `src/telemetry.rs` | Log lines and events |
| `tests/` | Tests, with a fake Azure API |
| `function/` | `host.json` and a `function.json` per route |
