#!/usr/bin/env bash
# scripts/prune-packages against a stand-in for `az` that serves a fixed blob list and records deletions.

set -euo pipefail

here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"

cat > "$work/bin/az" << 'AZ'
#!/usr/bin/env bash
case "$2 $3" in
    "blob list") cat "$BLOBS" ;;
    "blob delete") while [ $# -gt 0 ]; do [ "$1" = "-n" ] && echo "$2" >> "$DELETED"; shift; done ;;
esac
AZ
chmod +x "$work/bin/az"
export PATH="$work/bin:$PATH" BLOBS="$work/blobs.json" DELETED="$work/deleted"

cat > "$BLOBS" << 'JSON'
[
 {"name": "d.zip", "properties": {"lastModified": "2026-10-24T08:38:19+00:00"}},
 {"name": "kudu-state.json", "properties": {"lastModified": "2026-10-24T08:38:24+00:00"}},
 {"name": "a.zip", "properties": {"lastModified": "2026-10-19T06:35:49+00:00"}},
 {"name": "c.zip", "properties": {"lastModified": "2026-10-24T08:24:51+00:00"}},
 {"name": "b.zip", "properties": {"lastModified": "2026-10-24T07:31:51+00:00"}}
]
JSON

: > "$DELETED"
"$here/scripts/prune-packages" acct cont 3 > /dev/null
[ "$(cat "$DELETED")" = "a.zip" ] || { echo "keep 3: expected only a.zip deleted, got: $(cat "$DELETED")"; exit 1; }

: > "$DELETED"
"$here/scripts/prune-packages" acct cont 10 > /dev/null
[ ! -s "$DELETED" ] || { echo "keep 10: expected no deletions, got: $(cat "$DELETED")"; exit 1; }

: > "$DELETED"
"$here/scripts/prune-packages" acct cont 1 > /dev/null
[ "$(sort "$DELETED" | tr '\n' ' ')" = "a.zip b.zip c.zip " ] || { echo "keep 1: got: $(cat "$DELETED")"; exit 1; }
echo ok
