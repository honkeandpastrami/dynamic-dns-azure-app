#!/bin/bash

# Load environment variables from .env file
if [[ -f .env ]]; then
    export $(cat .env | grep -v '^#' | xargs)
else
    echo -e "${RED}❌ .env file not found${NC}"
    exit 1
fi

# Configuration - Update these values
DOMAIN="home"

# Colors for output
GREEN='\033[0;32m'
RED='\033[0;31m'
NC='\033[0m' # No Color

echo "Azure Dynamic DNS Function Test"
echo "================================"

# Check configuration
if [[ -z "$FUNCTION_URL" || "$FUNCTION_URL" == "https://your-function-app.azurewebsites.net/api/function" ]]; then
    echo -e "${RED}❌ Please update FUNCTION_URL in the script${NC}"
    exit 1
fi

# Get public IP addresses
echo "Getting public IP addresses..."
IPV4=$(curl -s https://api.ipify.org)
IPV6=$(curl -s https://api64.ipify.org)

if [[ -z "$IPV4" ]]; then
    echo -e "${RED}❌ Could not get IPv4 address${NC}"
    exit 1
fi

echo "IPv4: $IPV4"
if [[ -n "$IPV6" ]]; then
    echo "IPv6: $IPV6"
else
    echo "IPv6: Not available"
fi
echo

# Update DNS record
echo "Updating DNS record..."
if [[ -n "$IPV6" ]]; then
    RESPONSE=$(curl -s -w "%{http_code}" "$FUNCTION_URL?domain=$DOMAIN&ip=$IPV4&ipv6=$IPV6&verbose=true" -H "x-functions-key: ${FUNCTION_KEY}")
else
    RESPONSE=$(curl -s -w "%{http_code}" "$FUNCTION_URL?domain=$DOMAIN&ip=$IPV4&verbose=true" -H "x-functions-key: ${FUNCTION_KEY}")
fi

# Extract status code (last 3 characters)
STATUS_CODE=${RESPONSE: -3}
RESPONSE_BODY=${RESPONSE%???}

echo "Status: $STATUS_CODE"
echo "Response: $RESPONSE_BODY"

if [[ "$STATUS_CODE" == "200" ]]; then
    echo -e "${GREEN}✅ DNS record updated successfully!${NC}"
else
    echo -e "${RED}❌ Failed to update DNS record${NC}"
    exit 1
fi
