#!/usr/bin/env bash
# scripts/release-type, and scripts/release-version and scripts/version on a scratch
# repository, with a stand-in for `gh` that answers each commit's pull request (number,
# author, labels) from $LABELS_DIR/<commit>.

set -euo pipefail

here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

type_is() { # the type, or "error", then the author and labels
    want=$1 && shift
    got=$("$here/scripts/release-type" "$@" 2> /dev/null) || got=error
    [ "$got" = "$want" ] || { echo "expected $want, got $got: $*"; exit 1; }
}
type_is patch someone release:patch bug
type_is minor someone release:minor
type_is major someone bug release:major
type_is error someone
type_is error someone bug
type_is error someone release:major release:patch
type_is error someone release:other
type_is patch 'dependabot[bot]' dependencies release:patch
type_is error 'dependabot[bot]' release:minor
type_is error 'dependabot[bot]' release:major
type_is error 'dependabot[bot]' dependencies

mkdir -p "$work/repo/scripts" "$work/bin" "$work/labels"
cp "$here/scripts/release-version" "$here/scripts/release-type" "$here/scripts/version" "$work/repo/scripts/"
cat > "$work/bin/gh" << 'EOF'
#!/usr/bin/env bash
# gh api repos/<repo>/commits/<commit>/pulls --jq ...: the number, the author, then one label per line.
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
    printf '%s\n' 1 "${author:-someone}" "$@" > "$LABELS_DIR/$(git rev-parse HEAD)"
}
expect() {
    got=$(scripts/release-version)
    [ "$got" = "$1" ] || { echo "expected $1, got $got"; exit 1; }
}
fails() {
    ! got=$(scripts/release-version 2> /dev/null) || { echo "expected an error, got $got"; exit 1; }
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
merge release:patch
expect 1.0.1
expect_version '1.0.0-dev.1+g*'
merge release:minor
expect 1.1.0
author='dependabot[bot]' merge release:patch dependencies
expect 1.1.0                   # the largest bump since the last release
merge release:major
expect 2.0.0
merge release:minor
expect 2.0.0
git tag -a v2.0.9 -m v2.0.9
merge release:patch
expect 2.0.10
git commit -q --allow-empty -m "no pull request"
expect 2.0.10
merge
fails                          # no label
git tag -a v2.0.10 -m v2.0.10
git commit -q --allow-empty -m "no pull request"
fails                          # nothing says what it is
echo "release-version: ok"
