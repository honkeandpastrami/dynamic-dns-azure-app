// The Azure configuration of <function-app>, matched to the live state (`scripts/deploy-infra --what-if`
// should show no changes). Not managed here: DNS records (the router changes them at runtime). Details:
// docs/infrastructure.md.

param location string = '<region>'
param functionAppName string = '<function-app>'
param planName string = '<plan-name>'
param appInsightsName string = '<function-app>'
param workspaceName string = 'DefaultWorkspace-${subscription().subscriptionId}-<region-code>'
param storageAccountName string = '<storage-account>'
param deploymentContainerName string = '<deployment-container>'
param userAssignedIdentityName string = '<identity>'
param dnsZoneName string = 'example.com'
param customHostname string = 'ddns.example.com'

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

// The user-assigned identity is also the pipeline's login (GitHub OIDC). Built-in roles; the assignments already
// exist under these names.
var websiteContributorRoleId = 'de139f84-1756-47ae-9be6-808fbbe84772'
var websiteRoleAssignmentName = '<guid>'
var blobContributorRoleId = 'ba92f5b4-2d11-453d-a403-e96b0029c9fe'
var blobRoleAssignmentName = '<guid>'

// Host storage (AzureWebJobsStorage) through the identity: Blob Data Owner is the documented minimum, Table Data
// Contributor lets the host write diagnostic events.
var blobOwnerRoleId = 'b7e6dc6d-f1e8-4753-8033-0f276bb0955b'
var tableContributorRoleId = '0a9a7e1f-b9d0-4cc4-a60d-0319b160aaa3'

resource dnsZone 'Microsoft.Network/dnsZones@2018-05-01' = {
  name: dnsZoneName
  location: 'global'
}

resource storageAccount 'Microsoft.Storage/storageAccounts@2023-05-01' = {
  name: storageAccountName
  location: location
  kind: 'StorageV2'
  sku: {
    name: 'Standard_LRS'
  }
  properties: {
    accessTier: 'Hot'
    minimumTlsVersion: 'TLS1_2'
    supportsHttpsTrafficOnly: true
    allowBlobPublicAccess: false
    allowCrossTenantReplication: false
    // Everything reaches the account through Entra ID (the host through the user-assigned identity, the pipeline and
    // CLI through role assignments). The account key is rejected.
    allowSharedKeyAccess: false
    defaultToOAuthAuthentication: true
    publicNetworkAccess: 'Enabled'
    networkAcls: {
      bypass: 'AzureServices'
      defaultAction: 'Allow'
      // Added by Defender for Storage; omitting it here would remove it on deploy.
      resourceAccessRules: [
        {
          resourceId: '/subscriptions/${subscription().subscriptionId}/providers/Microsoft.Security/datascanners/StorageDataScanner'
          tenantId: subscription().tenantId
        }
      ]
    }
  }

  resource blobService 'blobServices' = {
    name: 'default'

    resource deploymentContainer 'containers' = {
      name: deploymentContainerName
    }
  }
}

resource userAssignedIdentity 'Microsoft.ManagedIdentity/userAssignedIdentities@2023-01-31' = {
  name: userAssignedIdentityName
  location: location

  // Lets the deploy workflow log in as this identity (environment `production` of this repo).
  resource githubLogin 'federatedIdentityCredentials' = {
    name: '<federated-credential>'
    properties: {
      issuer: 'https://token.actions.githubusercontent.com'
      subject: 'repo:honkeandpastrami/dynamic-dns-azure-app:environment:production'
      audiences: ['api://AzureADTokenExchange']
    }
  }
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
        // Host storage through the user-assigned identity, no account key.
        { name: 'AzureWebJobsStorage__accountName', value: storageAccountName }
        { name: 'AzureWebJobsStorage__credential', value: 'managedidentity' }
        { name: 'AzureWebJobsStorage__clientId', value: userAssignedIdentity.properties.clientId }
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

// The identity deploys code to the site (pipeline) ...
resource websiteRole 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: websiteRoleAssignmentName
  scope: functionApp
  properties: {
    roleDefinitionId: subscriptionResourceId('Microsoft.Authorization/roleDefinitions', websiteContributorRoleId)
    principalId: userAssignedIdentity.properties.principalId
    principalType: 'ServicePrincipal'
  }
}

// ... and the platform reads the deployment package with it (functionAppConfig.deployment.storage above).
resource blobRole 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: blobRoleAssignmentName
  scope: storageAccount::blobService::deploymentContainer
  properties: {
    roleDefinitionId: subscriptionResourceId('Microsoft.Authorization/roleDefinitions', blobContributorRoleId)
    principalId: userAssignedIdentity.properties.principalId
    principalType: 'ServicePrincipal'
  }
}

// Custom hostname with a free App Service managed certificate. The certificate is only read: Azure rejects creating
// or updating it through this endpoint on a Flex Consumption plan ("use Microsoft.Web/sites/certificates"), and that
// endpoint cannot read the existing one. It was created in the portal; renewal is automatic. The DNS records it
// needs (CNAME `ddns`, TXT `asuid.ddns`) are records, so they stay outside Bicep.
resource certificate 'Microsoft.Web/certificates@2024-04-01' existing = {
  name: '${customHostname}-${functionAppName}'
}

resource hostnameBinding 'Microsoft.Web/sites/hostNameBindings@2024-04-01' = {
  parent: functionApp
  name: customHostname
  properties: {
    hostNameType: 'Verified'
    sslState: 'SniEnabled'
    thumbprint: certificate.properties.thumbprint
  }
}

module alerts '../ops/alerts.bicep' = {
  name: 'alerts'
  params: {
    workspaceId: workspace.id
    location: location
    appInsightsId: appInsights.id
    healthUrl: 'https://${customHostname}/api/health'
  }
}

// Generated by ops/build_workbook.py (CI checks it is current). The id is fixed so a deploy updates in place.
resource workbook 'Microsoft.Insights/workbooks@2023-06-01' = {
  name: '<guid>'
  location: location
  kind: 'shared'
  properties: {
    displayName: '<function-app>'
    category: 'workbook'
    sourceId: workspace.id
    serializedData: loadTextContent('../ops/workbook.json')
  }
}

resource hostBlobRole 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: guid(storageAccount.id, userAssignedIdentity.id, blobOwnerRoleId)
  scope: storageAccount
  properties: {
    roleDefinitionId: subscriptionResourceId('Microsoft.Authorization/roleDefinitions', blobOwnerRoleId)
    principalId: userAssignedIdentity.properties.principalId
    principalType: 'ServicePrincipal'
  }
}

resource hostTableRole 'Microsoft.Authorization/roleAssignments@2022-04-01' = {
  name: guid(storageAccount.id, userAssignedIdentity.id, tableContributorRoleId)
  scope: storageAccount
  properties: {
    roleDefinitionId: subscriptionResourceId('Microsoft.Authorization/roleDefinitions', tableContributorRoleId)
    principalId: userAssignedIdentity.properties.principalId
    principalType: 'ServicePrincipal'
  }
}
