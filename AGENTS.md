# AGENTS.md

This repo is public and deployment-agnostic. Real names, hostnames, IPs and IDs belong in the deployment's own repo; use
placeholders such as `example.com` here.

## Changes

- Push only code that passes formatting, lint, tests with 90% line coverage, and a run of the package on the Functions
  host. The package run needs Docker, `musl-tools`, `zip` and `jq`.

  ```bash
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo llvm-cov --fail-under-lines 90
  scripts/build-package 0.0.0 dev && scripts/tests/package.sh release.zip 0.0.0 dev
  ```

- Label every PR with its version bump, `release:major`, `release:minor` or `release:patch`: each merge to `main`
  publishes a release ([docs/deployment.md](docs/deployment.md)).

## Writing docs, comments and PRs

- Write only about this app: what it does, and how to deploy, operate or change it. Don't mention resources or projects
  that happen to share someone's Azure subscription.
- Every sentence must help someone use, deploy, operate or change the app. Leave out the rest.
- Describe the current state. No history, no notes on how a change was made or checked: those go in the PR.
- Say each thing once, where a reader would look for it. Prefer deleting or fixing a line to adding one.
- When a change makes a line wrong, fix or delete that line in the same PR.
