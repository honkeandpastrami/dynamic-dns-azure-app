# AGENTS.md

This repo is public and deployment-agnostic. Real names, hostnames, IPs and IDs belong in the deployment's own repo; use
placeholders such as `example.com` here.

## Changes

- Run the checks under "Local dev" in [README.md](README.md) before pushing.
- `ops/workbook.json` is generated: edit `ops/build_workbook.py` and run it.
- Every merge to `main` publishes a release. Label the PR `release:major`, `release:minor` or `release:patch`
  ([docs/deployment.md](docs/deployment.md)).

## Writing docs, comments and PRs

- Write only about this app: what it does, and how to deploy, operate or change it. Don't mention resources or projects
  that happen to share someone's Azure subscription.
- Before adding a sentence, name the reader who would do something differently because of it. No such reader, no sentence.
- Describe the current state. No history, no notes on how a change was made or checked: those go in the PR.
- Say each thing once, where a reader would look for it. Prefer deleting or fixing a line to adding one.
- When a change makes a line wrong, fix or delete that line in the same PR.
