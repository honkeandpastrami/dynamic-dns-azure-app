# Deployment and versions

## Release

Every merge to `main` runs CI, then `release.yml` tags it `vX.Y.Z` and publishes an immutable GitHub Release with:

- `release.zip`: the deployment package, built by `scripts/build-package`
- `smoke_test.sh` and `prune-packages`: the scripts the deploy runs

Every PR needs exactly one of these labels, or CI fails. The largest bump among the PRs merged since the last release
wins:

| Label | Bump |
|---|---|
| `release:major` | major |
| `release:minor` | minor |
| `release:patch` | patch |

Dependabot PRs must be `release:patch`. The first release is `1.0.0`. `scripts/version` prints a checkout's version;
`/api/health` reports the running one.

## Deploy

From your own repository, call the reusable workflow pinned to a release:

```yaml
on:
  push:
    branches: [main]
  workflow_dispatch:

jobs:
  deploy:
    permissions:
      id-token: write
      contents: read
    uses: <owner>/dynamic-dns-azure-app/.github/workflows/deploy-app.yml@<commit SHA> # vX.Y.Z
    with:
      app-name: <function app>
      resource-group: <group>
      base-url: https://ddns.example.com
      storage-account: <storage account>
      deploy-container: <deployment container>
    secrets: inherit
```

That repository needs:

- Repository secrets `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID` (the user-assigned identity).
- Environment `production`, limited to `main`: the deploy jobs run in it and the federated credential trusts it.
- Its `owner/name` as `githubRepository` in the infra parameters ([infrastructure.md](infrastructure.md)).
- Dependabot for `github-actions`: it opens a PR per release. Merge to deploy; revert to roll back.

Each run deploys the release of the pinned commit (a commit that isn't a release fails), runs `scripts/smoke_test.sh`
against the live app (it writes and clears the scratch record `ddns-ci`), then keeps the newest 3 packages in the
deployment container.
