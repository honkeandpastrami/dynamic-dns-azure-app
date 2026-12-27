# Deployment and versions

## Release

Every merge to `main` runs CI, then is tagged `vX.Y.Z` with a GitHub Release (`release.yml`). The release carries
the deployment package `release.zip` (the compiled binary and its `function/` files, from `scripts/build-package`) and
the scripts the deploy runs; releases are immutable, so these are fixed once
published. The PR's labels pick the bump; the largest wins:

| Label | Bump |
|---|---|
| `release:major` | major |
| `release:minor` or none | minor |
| `release:patch` | patch |

Dependabot PRs are always a patch. The first release is `1.0.0`. `scripts/version` prints a checkout's version;
`/api/health` reports the running one.

## Deploy

Releases from `4.0.0` are the Rust app and run only on a Function App created with the `custom` runtime, which
`infra/main.bicep` sets. A Function App created for the Python releases (`3.x` and older) stays on those: deploy the
Rust app to a new one ([infrastructure.md](infrastructure.md#a-second-app-in-the-same-resource-group)).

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
