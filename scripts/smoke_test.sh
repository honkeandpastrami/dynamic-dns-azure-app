#!/usr/bin/env bash
# Post-deploy verification against a live instance.
#   smoke_test.sh BASE_URL FUNCTION_KEY [EXPECTED_COMMIT [EXPECTED_VERSION]]
# Waits for the expected commit to answer on /api/health, checks it reports the expected version, checks /api/ready (managed identity can read
# the zone), then does a real update + clear on the scratch record "ddns-ci" (never a real record).
set -euo pipefail

base="${1:?usage: smoke_test.sh BASE_URL FUNCTION_KEY [EXPECTED_COMMIT [EXPECTED_VERSION]]}"
key="${2:?function key required}"
expected="${3:-}"
expected_version="${4:-}"
live_version=""
scratch="ddns-ci"
test_ip="192.0.2.1" # RFC 5737 TEST-NET-1, never routed

fail() { echo "FAIL: $*" >&2; exit 1; }

status() { curl -s -o /dev/null -w '%{http_code}' -m 30 "$1"; }

cleanup() { curl -s -o /dev/null -m 30 "$base/api/update?code=$key&domain=$scratch&clear=true" || true; }
trap cleanup EXIT

if [[ -n "$expected" ]]; then
  echo "Waiting for commit ${expected:0:7} on /api/health ..."
  for _ in $(seq 1 "${SMOKE_ATTEMPTS:-36}"); do
    live=$(curl -s -m 10 "$base/api/health" | jq -r '.commit // empty' 2>/dev/null || true)
    [[ "$live" == "$expected" ]] && break
    sleep 5
  done
  [[ "${live:-}" == "$expected" ]] || fail "health still reports '${live:-<none>}', expected $expected"
  if [[ -n "$expected_version" ]]; then
    live_version=$(curl -s -m 10 "$base/api/health" | jq -r '.version // empty' 2>/dev/null || true)
    if [[ -z "$live_version" ]]; then
      echo "note: this build predates versioning and reports no version"
    else
      [[ "$live_version" == "$expected_version" ]] || fail "health reports version '$live_version', expected $expected_version"
    fi
  fi
  echo "ok: new version is live${live_version:+ ($live_version)}"
fi

[[ "$(status "$base/api/health")" == 200 ]] || fail "/api/health not 200"
[[ "$(status "$base/api/ready?code=$key")" == 200 ]] || fail "/api/ready not 200 (identity cannot read the DNS zone?)"
echo "ok: health and readiness"

body=$(curl -s -m 30 -w '\n%{http_code}' "$base/api/update?code=$key&domain=$scratch&ip=$test_ip&verbose=true")
[[ "${body##*$'\n'}" == 200 ]] || fail "update returned: $body"
echo "ok: update"

[[ "$(status "$base/api/update?code=$key&domain=$scratch&ip=not-an-ip")" == 400 ]] || fail "bad ip was not rejected"
[[ "$(status "$base/api/update?domain=$scratch&ip=$test_ip")" == 401 ]] || fail "update without a key was not rejected"
echo "ok: rejections"

[[ "$(status "$base/api/update?code=$key&domain=$scratch&clear=true")" == 200 ]] || fail "clear failed"
echo "ok: clear"
echo "smoke test passed"
