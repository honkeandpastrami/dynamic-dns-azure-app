#!/bin/bash

# Colors for output
GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Load environment variables from .env file
if [[ -f .env ]]; then
    export $(cat .env | grep -v '^#' | xargs)
else
    echo -e "${RED}❌ .env file not found${NC}"
    exit 1
fi

# Configuration
DOMAIN="ddns-test"

echo "Azure Dynamic DNS Function Test"
echo "================================"

# Check configuration
if [[ -z "$FUNCTION_URL" || "$FUNCTION_URL" == "https://your-function-app.azurewebsites.net" ]]; then
    echo -e "${RED}❌ Please set FUNCTION_URL in .env${NC}"
    exit 1
fi

UPDATE_URL="$FUNCTION_URL/api/update"
HEALTH_URL="$FUNCTION_URL/api/health"

pass=0
fail=0

run_test() {
    local name="$1"
    local url="$2"
    local expected_status="$3"

    RESPONSE=$(curl -s -w "%{http_code}" "$url")
    STATUS_CODE=${RESPONSE: -3}
    RESPONSE_BODY=${RESPONSE%???}

    if [[ "$STATUS_CODE" == "$expected_status" ]]; then
        echo -e "${GREEN}✅ $name (HTTP $STATUS_CODE)${NC}"
        ((pass++))
    else
        echo -e "${RED}❌ $name — expected HTTP $expected_status, got $STATUS_CODE${NC}"
        echo "   Response: $RESPONSE_BODY"
        ((fail++))
    fi
}

# --- Health check ---
echo
echo "Health check..."
run_test "Health endpoint" "$HEALTH_URL" "200"

# Fixed test addresses — no real IPs needed for a test record
IPV4="192.0.2.1"  # RFC 5737 TEST-NET-1, never routed
IPV6="2001:db8::1"

# --- Update test ---
echo "Test: Update DNS record..."
run_test "Update DNS record (A+AAAA)" \
    "$UPDATE_URL?code=${FUNCTION_KEY}&domain=$DOMAIN&ip=$IPV4&ipv6=$IPV6&verbose=true" \
    "200"

# --- Clear test ---
echo
echo "Test: Clear DNS records..."
run_test "Clear DNS records" \
    "$UPDATE_URL?code=${FUNCTION_KEY}&domain=$DOMAIN&clear=true&verbose=true" \
    "200"

# --- Error cases ---
echo
echo "Test: Error cases..."

# Missing domain
run_test "Missing domain (expect 400)" \
    "$UPDATE_URL?code=${FUNCTION_KEY}&ip=$IPV4" \
    "400"

# Invalid domain
run_test "Invalid domain (expect 400)" \
    "$UPDATE_URL?code=${FUNCTION_KEY}&domain=bad!domain&ip=$IPV4" \
    "400"

# No IP and not clearing (expect 400)
run_test "No IP address (expect 400)" \
    "$UPDATE_URL?code=${FUNCTION_KEY}&domain=$DOMAIN" \
    "400"

# --- Summary ---
echo
echo "================================"
echo -e "Results: ${GREEN}$pass passed${NC}, ${RED}$fail failed${NC}"
if [[ $fail -gt 0 ]]; then
    exit 1
fi
