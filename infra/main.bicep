// The Azure configuration of <function-app>, matched to the live state (`scripts/deploy-infra --what-if`
// should show no changes). Not managed here: the DNS zone and its records, the storage account, the user-assigned
// identity, the custom hostname and certificate, and the alerts (ops/alerts.bicep). Details: docs/infrastructure.md.

param location string = '<region>'
param functionAppName string = '<function-app>'
param planName string = '<plan-name>'
param appInsightsName string = '<function-app>'
param workspaceName string = 'DefaultWorkspace-${subscription().subscriptionId}-<region-code>'
param storageAccountName string = '<storage-account>'
param deploymentContainerName string = '<deployment-container>'
param userAssignedIdentityName string = '<identity>'
param dnsZoneName string = 'example.com'

// Flex Consumption runs Python HTTP at concurrency 1 per instance, so this is also the number of concurrent
// requests. 3 caused the 2026-10-18 outage (docs/incident-2026-10-18-instance-cap.md); 10 is a judgment call
// that was not load-tested. Do not lower it without reading that document.
param maximumInstanceCount int = 10
param instanceMemoryMB int = 512

param retentionInDays int = 90

// Built-in role "DNS Zone Contributor". The assignment already exists under this name; keep it so a deploy
// does not try to create a duplicate.
var dnsZoneContributorRoleId = 'befefa01-2a29-4197-83a8-272ff33ce314'
var dnsRoleAssignmentName = '<guid>'

// The app's storage connection string, built from the account key at deploy time so no secret is in the repo.
// The live app uses the same string for both settings below.
var storageConnectionString = 'DefaultEndpointsProtocol=https;AccountName=${storageAccountName};AccountKey=${storageAccount.listKeys().keys[0].value};EndpointSuffix=${environment().suffixes.storage}'

resource dnsZone 'Microsoft.Network/dnsZones@2018-05-01' existing = {
  name: dnsZoneName
}

resource storageAccount 'Microsoft.Storage/storageAccounts@2023-05-01' existing = {
  name: storageAccountName
}

resource userAssignedIdentity 'Microsoft.ManagedIdentity/userAssignedIdentities@2023-01-31' existing = {
  name: userAssignedIdentityName
}

resource workspace 'Microsoft.OperationalInsights/workspaces@2023-09-01' = {
  name: workspaceName
  location: location
  properties: {
    sku: {
      name: 'PerGB2018'
    }
    retentionInDays: retentionInDays
    features: {
      enableLogAccessUsingOnlyResourcePermissions: true
    }
    workspaceCapping: {
      dailyQuotaGb: -1
    }
    publicNetworkAccessForIngestion: 'Enabled'
    publicNetworkAccessForQuery: 'Enabled'
  }
}

resource appInsights 'Microsoft.Insights/components@2020-02-02' = {
  name: appInsightsName
  location: location
  kind: 'web'
  properties: {
    Application_Type: 'web'
    Flow_Type: 'Redfield'
    Request_Source: 'IbizaWebAppExtensionCreate'
    IngestionMode: 'LogAnalytics'
    WorkspaceResourceId: workspace.id
    RetentionInDays: retentionInDays
    DisableLocalAuth: false
    publicNetworkAccessForIngestion: 'Enabled'
    publicNetworkAccessForQuery: 'Enabled'
  }
}

resource plan 'Microsoft.Web/serverfarms@2024-04-01' = {
  name: planName
  location: location
  kind: 'functionapp'
  sku: {
    name: 'FC1'
    tier: 'FlexConsumption'
  }
  properties: {
    reserved: true
  }
}

resource functionApp 'Microsoft.Web/sites@2024-04-01' = {
  name: functionAppName
  location: location
  kind: 'functionapp,linux'
  tags: {
    'hidden-link: /app-insights-resource-id': appInsights.id
  }
  identity: {
    type: 'SystemAssigned, UserAssigned'
    userAssignedIdentities: {
      '${userAssignedIdentity.id}': {}
    }
  }
  properties: {
    serverFarmId: plan.id
    httpsOnly: true
    clientAffinityEnabled: false
    publicNetworkAccess: 'Enabled'
    keyVaultReferenceIdentity: 'SystemAssigned'
    siteConfig: {
      // These replace the app's whole settings list on every deploy: a setting not listed here is removed.
      appSettings: [
        { name: 'APPLICATIONINSIGHTS_CONNECTION_STRING', value: appInsights.properties.ConnectionString }
        { name: 'AZURE_DNS_ZONE', value: dnsZoneName }
        { name: 'AZURE_RESOURCE_GROUP', value: resourceGroup().name }
        { name: 'AZURE_SUBSCRIPTION_ID', value: subscription().subscriptionId }
        { name: 'AzureWebJobsStorage', value: storageConnectionString }
        { name: 'DEPLOYMENT_STORAGE_CONNECTION_STRING', value: storageConnectionString }
      ]
    }
    functionAppConfig: {
      deployment: {
        storage: {
          type: 'blobContainer'
          value: 'https://${storageAccountName}.blob.${environment().suffixes.storage}/${deploymentContainerName}'
          authentication: {
            type: 'UserAssignedIdentity'
            userAssignedIdentityResourceId: userAssignedIdentity.id
          }
        }
      }
      runtime: {
        name: 'python'
        version: '3.12'
      }
      scaleAndConcurrency: {
        maximumInstanceCount: maximumInstanceCount
        instanceMemoryMB: instanceMemoryMB
      }
      // Live value, returned by the 2024-04-01 API but missing from Bicep's type definition.
      #disable-next-line BCP037
      siteUpdateStrategy: {
        type: 'Recreate'
      }
    }
  }
}

// What the function reads in the DNS zone: the app's system-assigned identity, scoped to the zone only.
resource dnsRole 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: dnsRoleAssignmentName
  scope: dnsZone
  properties: {
    roleDefinitionId: subscriptionResourceId('Microsoft.Authorization/roleDefinitions', dnsZoneContributorRoleId)
    principalId: functionApp.identity.principalId
    principalType: 'ServicePrincipal'
  }
}
