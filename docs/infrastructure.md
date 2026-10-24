# Infrastructure

`infra/main.bicep` describes the Azure configuration of the app. It was written to match the live state; apply with `scripts/deploy-infra` (needs `az login`).

## Check for drift

`scripts/deploy-infra --what-if` changes nothing and lists differences. A clean run shows these, which are noise from what-if, not drift:

- `principalId` on the role assignment (computed at deploy time).
- `sku.tier` on the plan and `features` on the workspace (reported as no-effect).
- `siteConfig.localMySqlEnabled` and `netFrameworkVersion` added to the site. They are ARM defaults and irrelevant to a Python app, but this was not verified by applying.

`what-if` cannot see app settings: Azure keeps them in a separate resource that it does not read back, so drift in settings is invisible to it. A deploy re-applies them, which corrects any drift. To compare by hand: `az functionapp config appsettings list -g <resource-group> -n <function-app>` (it prints the storage keys, so do not paste the output).

## What it manages

- Function App: Flex Consumption plan, Python 3.12, `maximumInstanceCount` (10), instance memory (512 MB), deployment storage auth, identities, HTTPS only.
- Application Insights linked to the Log Analytics workspace, 90-day retention on both.
- The `DNS Zone Contributor` role of the app's system-assigned identity, scoped to the zone.
- All six app settings: `AZURE_DNS_ZONE`, `AZURE_RESOURCE_GROUP`, `AZURE_SUBSCRIPTION_ID`, the App Insights connection string, and the two storage connection strings (`AzureWebJobsStorage`, `DEPLOYMENT_STORAGE_CONNECTION_STRING`). The storage string is built from the account key at deploy time, so no secret is in the repo. Values were checked equal to the live ones before this was written.

The instance cap has a comment in the file: 3 caused [the 2026-10-18 outage](incident-2026-10-18-instance-cap.md).

## What it does not manage

- The DNS zone and records, the storage account, the user-assigned identity `<identity>` and its roles.
- The custom hostname and certificate.
- Alerts (`ops/alerts.bicep`) and the workbook (`scripts/deploy-workbook`), which have their own scripts.
- `siteConfig.functionAppScaleLimit` reads 100 on the site, a Consumption-era setting. On Flex the cap is `scaleAndConcurrency.maximumInstanceCount`.

## App settings replace the whole list

The Azure docs say the update API replaces the entire app settings resource ([functions-infrastructure-as-code](https://learn.microsoft.com/en-us/azure/azure-functions/functions-infrastructure-as-code)). Any setting added by hand (portal or `az functionapp config appsettings set`) is deleted by the next deploy. Add new settings to `infra/main.bicep`.

## Applying it

By hand, not from the pipeline: the pipeline's identity only needs to deploy code, and an infra change should be a deliberate act. Run `--what-if` first.
