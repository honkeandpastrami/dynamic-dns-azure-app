# Dynamic DNS Azure Function

Azure Function app to update DNS records dynamically, compatible with DuckDNS-style clients.

## API Endpoint

```
POST/GET https://your-function.azurewebsites.net/api/function
```

## Parameters

| Parameter | Required | Description |
|-----------|----------|-------------|
| `domains` | Yes | Comma-separated list of domains to update |
| `token` | Yes | Authentication token (stored in Azure Key Vault) |
| `ip` | No | IPv4 address (auto-detected from `X-Forwarded-For` if not provided) |
| `ipv6` | No | IPv6 address (auto-detected from `X-Forwarded-For-IPv6` if not provided) |
| `clear` | No | Set to "true" to clear DNS records |
| `verbose` | No | Set to "true" for detailed response |

## Headers

| Header | Description |
|--------|-------------|
| `X-Forwarded-For` | IPv4 address (fallback if `ip` parameter not provided) |
| `X-Forwarded-For-IPv6` | IPv6 address (fallback if `ipv6` parameter not provided) |

## Examples

### Update single domain
```bash
curl "https://your-function.azurewebsites.net/api/function?domains=example.com&token=your-token&ip=1.2.3.4"
```

### Update multiple domains
```bash
curl "https://your-function.azurewebsites.net/api/function?domains=example.com,test.com&token=your-token&ip=1.2.3.4"
```

### Update with IPv6
```bash
curl "https://your-function.azurewebsites.net/api/function?domains=example.com&token=your-token&ip=1.2.3.4&ipv6=2001:db8::1"
```

### Clear records
```bash
curl "https://your-function.azurewebsites.net/api/function?domains=example.com&token=your-token&clear=true"
```

### Auto-detect IP from headers
```bash
curl -H "X-Forwarded-For: 1.2.3.4" \
     -H "X-Forwarded-For-IPv6: 2001:db8::1" \
     "https://your-function.azurewebsites.net/api/function?domains=example.com&token=your-token"
```

## Responses

### Success (200)
- **Default**: `"DNS records updated successfully."`
- **Verbose**: Multi-line response with details for each domain

### Error Responses
- **400**: Missing/invalid parameters, invalid IP addresses or domains
- **401**: Invalid token format
- **403**: Token authentication failed
- **500**: Configuration error or Azure service error

## Environment Variables

| Variable | Description |
|----------|-------------|
| `AZURE_SUBSCRIPTION_ID` | Azure subscription ID |
| `AZURE_RESOURCE_GROUP` | Resource group containing DNS zone |
| `AZURE_DNS_ZONE` | DNS zone name |
| `DYNAMIC_DNS_TOKEN` | Authentication token for the function |

## Security

- Requires HTTPS in production
- Token stored in environment variables
- Input validation for all parameters
- Supports DuckDNS-compatible clients

## Testing

Use the provided test script:

```bash
# Copy the example environment file
cp env.example .env

# Edit .env with your token
# TOKEN=your-actual-token

# Run the test
./test_function.sh
```

The test script will:
- Get your current public IPv4 and IPv6 addresses
- Update the "vpn" DNS record
- Show detailed response information
