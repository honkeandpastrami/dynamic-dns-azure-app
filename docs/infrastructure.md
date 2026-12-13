# Infrastructure

`infra/main.bicep` describes the Azure configuration of the app, alerts and workbook included. It holds no deployment's values: every name is a parameter, kept in the deployment's own parameters file (an ARM parameters JSON file, `-p @file`). Apply with `RESOURCE_GROUP=<group> scripts/deploy-infra <parameters file>` (needs `az login`).

## Parameters

Required: `functionAppName`, `planName`, `storageAccountName`, `dnsZoneName`, `alertEmail`, `githubRepository` (the repository that calls the deploy workflow, as GitHub's OIDC `sub` claim names it: `owner@owner-id/name@repo-id` for repositories created after 2026-07-15, `owner/name` before; IDs from `gh api repos/OWNER/NAME --jq '.owner.id, .id'`; see [deployment.md](deployment.md)). The rest have defaults; see the top of `infra/main.bicep`. To adopt resources created by hand, pass their existing names, role assignment and workbook GUIDs included, so a deploy updates them in place instead of creating duplicates. `--what-if` shows whether it would.

## Check for drift

`scripts/deploy-infra <parameters file> --what-if` changes nothing and lists differences. A clean run shows these, which are noise from what-if, not drift:

- `principalId` and `principalType` on the three role assignments (computed at deploy time).
- `serverFarmId` on the certificate, `serializedData` on the workbook, and default properties (encryption scope, public access, delete retention) on the blob service and container.
- `sku.tier` on the plan and `features` on the workspace (reported as no-effect).
- `siteConfig.localMySqlEnabled` and `netFrameworkVersion` added to the site. They are ARM defaults and irrelevant to a Python app, but this was not verified by applying.

`what-if` cannot see app settings: Azure keeps them in a separate resource that it does not read back, so drift in settings is invisible to it. A deploy re-applies them, which corrects any drift. To compare by hand: `az functionapp config appsettings list -g <group> -n <app> --query '[].name'`.

## What it manages

- Function App: Flex Consumption plan, Python 3.12, `maximumInstanceCount` (10), instance memory (512 MB), deployment storage auth, identities, HTTPS only.
- Application Insights linked to the Log Analytics workspace, 90-day retention on both.
- The storage account and the deployment container.
- The DNS zone (the zone only).
- The user-assigned identity. It is also the pipeline's login: its federated credential trusts environment `githubEnvironment` (default `production`) of repository `githubRepository`. Roles: Website Contributor on the site, Storage Blob Data Contributor on the deployment container. The app's own system-assigned identity has DNS Zone Contributor on the zone.
- The custom hostname binding, if `customHostname` is set. Its managed certificate is only referenced (see below).
- The alerts (`ops/alerts.bicep`, as a module): the 5xx log alert and the availability test with its alert. And the workbook.
- All seven app settings: `AZURE_DNS_ZONE`, `AZURE_RESOURCE_GROUP`, `AZURE_SUBSCRIPTION_ID`, the App Insights connection string, and the host storage connection through the user-assigned identity (`AzureWebJobsStorage__accountName`, `__credential`, `__clientId`). No account key is used by the app or the template, and shared-key access is turned off on the storage account: key requests get a 403. Reading blobs from the CLI or portal needs a data role (for example Storage Blob Data Reader) and `--auth-mode login`. The identity has Storage Blob Data Owner and Storage Table Data Contributor on the storage account, the documented roles for host storage. The old `DEPLOYMENT_STORAGE_CONNECTION_STRING` was dropped: nothing in the repo read it and deployment storage authenticates with the identity.

The instance cap has a comment in the file: at 3, requests beyond 3 concurrent hung instead of queueing.

## What it does not manage

- DNS **records**. The router changes its record at runtime; the custom hostname's CNAME and `asuid.` TXT (needed by the certificate) are also left alone.
- Anything else in the resource group.
- `siteConfig.functionAppScaleLimit` reads 100 on the site, a Consumption-era setting. On Flex the cap is `scaleAndConcurrency.maximumInstanceCount`.

The managed certificate: Azure rejects creating or updating it through `Microsoft.Web/certificates` on Flex Consumption (found by applying). It was created in the portal and the template only reads it. Creating from scratch means binding the hostname and creating the certificate by hand first.

## App settings replace the whole list

The Azure docs say the update API replaces the entire app settings resource ([functions-infrastructure-as-code](https://learn.microsoft.com/en-us/azure/azure-functions/functions-infrastructure-as-code)). Any setting added by hand (portal or `az functionapp config appsettings set`) is deleted by the next deploy. Add new settings to `infra/main.bicep`.

## Applying it

By hand, not from the pipeline: an infra change should be a deliberate act.

Needs: write access on the group and on role assignments.

1. `az login`, then `az account set --subscription <subscription>`.
2. `RESOURCE_GROUP=<group> scripts/deploy-infra <parameters file> --what-if`. A clean result is only the noise listed above. Anything else is drift: stop and look.
3. The same without `--what-if`. It prints `Succeeded`.
4. Check: `curl <base URL>/api/health` returns 200 and `/api/ready` returns 200 with a function key (401 without); the app settings list the seven names; run the next pipeline deploy (it uses the federated credential).

Recovery: apply the previous release's `infra/` the same way.

Applying changes to the site restarts the app (update strategy `Recreate`), the same as a code deploy. A request lost to the restart is retried by the router.
