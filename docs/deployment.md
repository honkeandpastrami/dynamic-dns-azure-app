# Deployment and versions

## Deploy

Every merge to `main` runs the checks, deploys to Azure, then verifies the live app (`scripts/smoke_test.sh`):
the new commit and version must answer on `/api/health`, `/api/ready` must pass, and a real update and clear
against the scratch record `ddns-ci` must succeed. Once that passes, the merge commit is tagged `vX.Y.Z` and a
GitHub Release is created. The function key is read at run time with `az`, never stored as a secret.

After verification, a `prune` job runs `scripts/prune-packages`, which deletes all but the newest 3 `.zip` packages in the deployment container (each deploy uploads one; nothing else removes them). The newest is the one the app runs from, so a plain age-based lifecycle rule would be unsafe: it would eventually delete the live package. `prune` does not gate the release.

`scripts/test_live.sh` runs the same style of checks by hand against any URL (see `env.example`).

## Rollback

Actions > Deploy > Run workflow, with `ref` set to an earlier release tag (`v1.2.3`) or commit SHA. It redeploys
and verifies that version; it does not tag or release anything. A commit from before versioning deploys but
reports no version; the smoke test notes that instead of failing.

## Versions

Every merged PR is a release. The version lives only in git tags `vX.Y.Z`; nothing in the repo holds it, and the
deploy stamps it into `src/build.json`. The PR's labels pick the bump:

| Label | Bump | Example |
|---|---|---|
| none | minor | 1.4.0 -> 1.5.0 |
| `patch` | patch | 1.4.0 -> 1.4.1 |
| `major` | major | 1.4.0 -> 2.0.0 |

- `major` beats `patch` on one PR. Labels are read when the deploy runs, so they can change up to the merge.
- Dependabot PRs are always a patch, whatever their labels (it adds `major` or `minor` itself to semver updates).
- The first release (no tag yet) is `1.0.0`.
- If several PRs merge while a deploy is running, the next release covers them all.
- A deploy that fails verification leaves no tag, and running it again picks the same version.

`scripts/version` prints a checkout's version (`1.4.0` on a tag, `1.4.0-dev.3+g<commit>` after one).
`curl -s https://ddns.example.com/api/health` shows the running version and commit, and every
`ddns_event` carries the `version`.
