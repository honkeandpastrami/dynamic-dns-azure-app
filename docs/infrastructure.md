# Infrastructure

`infra/main.bicep` describes the Azure configuration of the app, alerts and workbook included. It was written to match the live state; apply with `scripts/deploy-infra` (needs `az login`).

## Check for drift

`scripts/deploy-infra --what-if` changes nothing and lists differences. A clean run shows these, which are noise from what-if, not drift:

- `principalId` and `principalType` on the three role assignments (computed at deploy time).
- `serverFarmId` on the certificate, `serializedData` on the workbook, and default properties (encryption scope, public access, delete retention) on the blob service and container.
- `sku.tier` on the plan and `features` on the workspace (reported as no-effect).
- `siteConfig.localMySqlEnabled` and `netFrameworkVersion` added to the site. They are ARM defaults and irrelevant to a Python app, but this was not verified by applying.

`what-if` cannot see app settings: Azure keeps them in a separate resource that it does not read back, so drift in settings is invisible to it. A deploy re-applies them, which corrects any drift. To compare by hand: `az functionapp config appsettings list -g <resource-group> -n <function-app>` (it prints the storage keys, so do not paste the output).

## What it manages

- Function App: Flex Consumption plan, Python 3.12, `maximumInstanceCount` (10), instance memory (512 MB), deployment storage auth, identities, HTTPS only.
- Application Insights linked to the Log Analytics workspace, 90-day retention on both.
- Storage account `<storage-account>` and the deployment container.
- DNS zone `example.com` (the zone only).
- User-assigned identity `<identity>`. It is also the pipeline's login: its federated credential trusts the `production` environment of this repo. Roles: Website Contributor on the site, Storage Blob Data Contributor on the deployment container. The app's own system-assigned identity has DNS Zone Contributor on the zone.
- Custom hostname binding `ddns.example.com`. Its managed certificate is only referenced (see below).
- The alerts (`ops/alerts.bicep`, as a module): the 5xx log alert and the availability test with its alert. And the workbook.
- All seven app settings: `AZURE_DNS_ZONE`, `AZURE_RESOURCE_GROUP`, `AZURE_SUBSCRIPTION_ID`, the App Insights connection string, and the host storage connection through the user-assigned identity (`AzureWebJobsStorage__accountName`, `__credential`, `__clientId`). No account key is used by the app or the template, and shared-key access is turned off on the storage account: key requests get a 403. Reading blobs from the CLI or portal needs a data role (for example Storage Blob Data Reader) and `--auth-mode login`. The identity has Storage Blob Data Owner and Storage Table Data Contributor on the storage account, the documented roles for host storage. The old `DEPLOYMENT_STORAGE_CONNECTION_STRING` was dropped: nothing in the repo read it and deployment storage authenticates with the identity.

The instance cap has a comment in the file: 3 caused [the 2026-10-18 outage](incident-2026-10-18-instance-cap.md).

## What it does not manage

- DNS **records**. The router changes `home` at runtime; the `ddns` CNAME and `asuid.ddns` TXT (needed by the certificate) are also left alone.
- Other resources in the resource group.
- `siteConfig.functionAppScaleLimit` reads 100 on the site, a Consumption-era setting. On Flex the cap is `scaleAndConcurrency.maximumInstanceCount`.

The managed certificate: Azure rejects creating or updating it through `Microsoft.Web/certificates` on Flex Consumption (found by applying). It was created in the portal and the template only reads it. Creating from scratch means binding the hostname and creating the certificate by hand first.

## App settings replace the whole list

The Azure docs say the update API replaces the entire app settings resource ([functions-infrastructure-as-code](https://learn.microsoft.com/en-us/azure/azure-functions/functions-infrastructure-as-code)). Any setting added by hand (portal or `az functionapp config appsettings set`) is deleted by the next deploy. Add new settings to `infra/main.bicep`.

## Applying it

By hand, not from the pipeline: an infra change should be a deliberate act. It was applied once, on 2026-10-24, from the PR branch.

Needs: write access on the group and on role assignments.

1. `az login`, then `az account set --subscription <subscription-id>`.
2. `scripts/deploy-infra --what-if`. A clean result is only the noise listed above (plus `serializedData` on the workbook and removed default properties on the blob service and container). Anything else is drift: stop and look.
3. `scripts/deploy-infra`. It prints `Succeeded`.
4. Check: `curl https://ddns.example.com/api/health` returns 200 and `/api/ready` returns 200 with a function key (401 without); `az functionapp config appsettings list -g <resource-group> -n <function-app> --query '[].name'` lists the seven names; run the next pipeline deploy (it uses the federated credential).

Recovery: check out the previous version of `infra/` from git and apply it the same way.

Applying changes to the site restarts the app (update strategy `Recreate`), the same as a code deploy. A request lost to the restart is retried by the router.
