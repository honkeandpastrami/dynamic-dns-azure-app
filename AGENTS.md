# AGENTS.md

This repo is public and deployment-agnostic. Real names, hostnames, IPs and IDs belong in the deployment's own repo; use
placeholders such as `example.com` here.

## Changes

- Push only code that passes formatting, lint, tests and a run of the package on the Functions host. The current commands
  are in [ci.yml](.github/workflows/ci.yml).
- Label every PR with its version bump, `release:major`, `release:minor` or `release:patch`: each merge to `main`
  publishes a release ([docs/deployment.md](docs/deployment.md)).

## Writing docs, comments and PRs

- Keep `README.md` high level: what the app is, and links. Details go in `docs/`, only if a user needs them and they
  aren't already in a doc, script or workflow. Never copy commands from those.
- Write only about this app: what it does, and how to deploy, operate or change it. Don't mention resources or projects
  that happen to share someone's Azure subscription.
- Every sentence must help someone use, deploy, operate or change the app. Leave out the rest.
- Describe the current state. No history, no notes on how a change was made or checked: those go in the PR.
- Say each thing once, where a reader would look for it. Prefer deleting or fixing a line to adding one.
- When a change makes a line wrong, fix or delete that line in the same PR.
