#!/usr/bin/env bash
# scripts/release-version and scripts/version on a scratch repository, with a stand-in for
# `gh` that answers each commit's pull request author and labels from $LABELS_DIR/<commit>.

set -euo pipefail

here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/repo/scripts" "$work/bin" "$work/labels"
cp "$here/scripts/release-version" "$here/scripts/version" "$work/repo/scripts/"
cat > "$work/bin/gh" << 'EOF'
#!/usr/bin/env bash
# gh api repos/<repo>/commits/<commit>/pulls --jq ...: the author, then one label per line.
commit=$(basename "$(dirname "$2")")
cat "$LABELS_DIR/$commit" 2> /dev/null || true
EOF
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH" LABELS_DIR="$work/labels" GITHUB_REPOSITORY=example/ddns

cd "$work/repo"
git init -q -b main
git config user.name test && git config user.email test@example.com
merge() { # a merged pull request by $author with these labels
    git commit -q --allow-empty -m "pr"
    printf '%s\n' "${author:-someone}" "$@" > "$LABELS_DIR/$(git rev-parse HEAD)"
}
expect() {
    got=$(scripts/release-version)
    [ "$got" = "$1" ] || { echo "expected $1, got $got"; exit 1; }
}
expect_version() {
    got=$(scripts/version)
    # shellcheck disable=SC2254 # $1 is meant as a glob pattern
    case $got in $1) ;; *) echo "version: expected $1, got $got"; exit 1 ;; esac
}

merge
expect 1.0.0                   # no release yet: the first one
expect_version '0.0.0-dev+g*'
git tag -a v1.0.0 -m v1.0.0
expect 1.0.0                   # already tagged: the same version again
expect_version 1.0.0
merge
expect 1.1.0                   # no label: minor
expect_version '1.0.0-dev.1+g*'
merge release:patch
expect 1.1.0                   # the largest bump since the last release
git tag -a v1.1.0 -m v1.1.0
merge release:patch
expect 1.1.1
merge release:major release:patch
expect 2.0.0
git tag -a v2.0.0 -m v2.0.0
author='dependabot[bot]' merge release:major dependencies
expect 2.0.1                   # dependabot: always a patch, whatever its labels
author='dependabot[bot]' merge release:minor
expect 2.0.1
author='dependabot[bot]' merge
expect 2.0.1
merge
expect 2.1.0                   # anyone else's pull request still counts
git tag -a v2.1.0 -m v2.1.0
merge release:minor release:patch
expect 2.2.0                   # release:minor beats release:patch
echo "release-version: ok"
