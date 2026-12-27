#!/usr/bin/env bash
# Run a deployment package on the real Functions host, in Docker, and check what only the host can show: that the
# binary starts there, the routes and their keys, and that the caller's X-Forwarded-For arrives. Nothing here reaches
# Azure.
#   scripts/tests/package.sh PACKAGE EXPECTED_VERSION EXPECTED_COMMIT

set -euo pipefail

package=${1:?usage: package.sh PACKAGE EXPECTED_VERSION EXPECTED_COMMIT}
version=${2:?expected version}
commit=${3:?expected commit}
image=${FUNCTIONS_IMAGE:-mcr.microsoft.com/azure-functions/dotnet:4}
key=test-key

work=$(mktemp -d)
container=
cleanup() {
    [ -z "$container" ] || docker rm -f "$container" > /dev/null
    rm -rf "$work" 2> /dev/null || true
}
trap cleanup EXIT

mkdir "$work/app" "$work/secrets"
unzip -q "$package" -d "$work/app"
cat > "$work/secrets/host.json" << JSON
{"masterKey": {"name": "master", "value": "master", "encrypted": false},
 "functionKeys": [{"name": "default", "value": "$key", "encrypted": false}]}
JSON
chmod -R a+rX "$work"

container=$(docker run -d -p 127.0.0.1::80 \
    -e AzureWebJobsScriptRoot=/home/site/wwwroot -e FUNCTIONS_WORKER_RUNTIME=custom \
    -e AzureWebJobsSecretStorageType=files -e AzureFunctionsJobHost__Logging__Console__IsEnabled=true \
    -e AZURE_RESOURCE_GROUP=group -e AZURE_DNS_ZONE=example.com -e AZURE_SUBSCRIPTION_ID=subscription \
    -v "$work/app:/home/site/wwwroot:ro" -v "$work/secrets:/azure-functions-host/Secrets" "$image")
base="http://$(docker port "$container" 80/tcp)"

fail() {
    docker logs "$container" 2>&1 | tail -n 40 >&2
    echo "FAIL: $*" >&2
    exit 1
}
# expect STATUS BODY PATH [curl options]
expect() {
    local status=$1 body=$2 path=$3 got
    shift 3
    got=$(curl -s -m 30 -w ' %{http_code}' "$@" "$base$path")
    [ "$got" = "$body $status" ] || fail "$path: expected '$body $status', got '$got'"
}

for _ in $(seq 60); do
    health=$(curl -s -m 5 "$base/api/health" || true)
    [ -n "$health" ] && break
    sleep 1
done
got=$(jq -r '[.status, .version, .commit, .python] | join(" ")' <<< "$health" || true)
[ "$got" = "OK $version $commit n/a" ] || fail "/api/health answered '$health'"

expect 401 "" /api/ready
expect 401 "" "/api/update?domain=home&ip=192.0.2.1"
expect 401 "" "/api/update?code=wrong&domain=home&ip=192.0.2.1"
expect 400 "Please pass 'domain' in the query string" "/API/Update?code=$key"
expect 400 "Invalid IP address: from-header" "/api/update?domain=home" -H "x-functions-key: $key" \
    -H "X-Forwarded-For: from-header:1234, 10.0.0.1"
expect 400 "Invalid IP address: from-query" "/api/update?code=$key&domain=home&ip=from-query" -X POST -d "domain=other"
echo ok
