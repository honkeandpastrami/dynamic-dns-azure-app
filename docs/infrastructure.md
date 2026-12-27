# Infrastructure

`infra/main.bicep` creates or updates everything the app needs in one resource group. Your values go in an ARM
parameters file that you keep outside this repo.

## What it sets up

| Resource | Notes |
|---|---|
| Function App | Flex Consumption, `custom` runtime, HTTPS only, up to `maximumInstanceCount` instances |
| Storage account + deployment container | Shared-key access off; everything authenticates with Entra ID |
| User-assigned identity | Runs the host storage and the deployments. Its federated credential lets your deploy workflow log in |
| DNS zone | The zone only, not its records |
| Application Insights + Log Analytics workspace | `retentionInDays` on both |
| Alerts and workbook | See [monitoring.md](monitoring.md) |
| Custom hostname binding | Only if `customHostname` is set |

Roles: the app's own identity can edit the DNS zone. The user-assigned identity can deploy to the app and use the
storage account.

Not managed: DNS records, anything else in the resource group, and the custom hostname's certificate (below).

## Parameters

Required:

| Parameter | Example |
|---|---|
| `functionAppName` | `my-ddns` |
| `planName` | `my-ddns-plan` |
| `storageAccountName` | `myddnsstorage` |
| `dnsZoneName` | `example.com` |
| `alertEmail` | `alerts@example.com` |
| `githubRepository` | The repository that runs your deploy workflow (see below) |

`githubRepository` must match GitHub's OIDC subject:

- Repositories created after 2026-07-15: `owner@OWNER_ID/name@REPO_ID`. Get the IDs with
  `gh api repos/OWNER/NAME --jq '.owner.id, .id'`.
- Older repositories: `owner/name`.

Optional, among others (all defaults: top of `infra/main.bicep`):

| Parameter | Default | Notes |
|---|---|---|
| `customHostname` | none | Needs its certificate first (see [Things that bite](#things-that-bite)) |
| `siteScopedCertificates` | `false` | `true` for new apps. Can't be turned on after the app is created |
| `certificateName` | `<customHostname>-<functionAppName>` | The certificate's name in the portal |
| `alertNamePrefix` | `ddns` | Unique per app in the resource group |

To adopt existing resources, pass their current names, including the role-assignment and workbook GUIDs. Otherwise the
deploy creates duplicates.

## Apply

You need write access to the resource group and permission to assign roles.

```bash
az login
az account set --subscription <subscription-id>
RESOURCE_GROUP=<group> scripts/deploy-infra <parameters-file> --what-if   # preview, changes nothing
RESOURCE_GROUP=<group> scripts/deploy-infra <parameters-file>             # apply; prints Succeeded
```

Applying restarts the app.

## Reading the preview

Ignore these; they show up on every run:

- `principalId` / `principalType` on the role assignments
- `serializedData` on the workbook
- removed default properties on the blob service and the deployment container
- `localMySqlEnabled` / `netFrameworkVersion` added to the site
- `features` on the workspace, `sku.tier` on the plan

Anything else is a real difference: understand it before applying.

The preview can't see app settings. Applying always rewrites them (next section).

## Things that bite

- **App settings are replaced as a whole.** A setting added by hand in the portal or CLI is deleted on the next
  apply. Add it to `infra/main.bicep`.
- **The certificate is manual.** On Flex Consumption Azure refuses to create the managed certificate from a
  template. Create the hostname binding and certificate once in the portal; the template then only reads it.
- **Requests beyond capacity hang instead of queueing.** Capacity is `maximumInstanceCount` × 4 concurrent requests
  ([default for 512 MB instances](https://learn.microsoft.com/en-us/azure/azure-functions/functions-concurrency)).
