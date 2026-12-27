// The Azure configuration of the dynamic DNS function app. Every name is a parameter: a deployment keeps its values
// in its own parameters file (see docs/infrastructure.md). Not managed here: DNS records (the router changes them at
// runtime).

param location string = resourceGroup().location
param functionAppName string
param planName string
param appInsightsName string = functionAppName
// The portal's default workspace name ends in a short region code (e.g. WUS2), which Bicep cannot derive.
param workspaceRegionCode string = location
param workspaceName string = 'DefaultWorkspace-${subscription().subscriptionId}-${workspaceRegionCode}'
param storageAccountName string
param deploymentContainerName string = 'app-package-${functionAppName}'
param userAssignedIdentityName string = '${functionAppName}-identity'
param dnsZoneName string
@description('Custom hostname bound to the app, e.g. ddns.example.com. Empty: no binding (its managed certificate must exist first).')
param customHostname string = ''
@description('Use certificates of the app itself (Microsoft.Web/sites/certificates), the model for Flex Consumption. Set it when the app is first created: apps created without it have no migration path.')
param siteScopedCertificates bool = false
@description('Name of the managed certificate of customHostname, as the portal created it.')
param certificateName string = '${customHostname}-${functionAppName}'
param alertEmail string
@description('Prefix of the alert names. Apps that share a resource group need different ones.')
@maxLength(12)
param alertNamePrefix string = 'ddns'

// GitHub OIDC: the repository whose deploy workflow logs in as the user-assigned identity, as it appears in GitHub's
// `sub` claim: `owner@owner-id/name@repo-id` for repositories created after 2026-07-15 (or opted in to immutable
// subject claims), `owner/name` before. The login is allowed from its `githubEnvironment` only.
param githubRepository string
param githubEnvironment string = 'production'
param federatedCredentialName string = 'github-${uniqueString(githubRepository)}'

// An instance of 512 MB serves 4 HTTP requests at a time (the Flex Consumption default). Requests beyond what all
// instances can serve hung instead of queueing (an outage, when this was 3 and the app served 1 at a time per
// instance); 10 is a judgment call that was not load-tested.
param maximumInstanceCount int = 10
param instanceMemoryMB int = 512

param retentionInDays int = 90

// Role assignment and workbook names are GUIDs. The defaults are stable per deployment; a deployment that adopts
// existing resources passes their names so it does not try to create duplicates.
param dnsRoleAssignmentName string = guid(resourceGroup().id, functionAppName, 'dns')
param websiteRoleAssignmentName string = guid(resourceGroup().id, functionAppName, 'website')
param blobRoleAssignmentName string = guid(resourceGroup().id, functionAppName, 'deployment-blob')
param workbookName string = guid(resourceGroup().id, functionAppName, 'workbook')

// Built-in role "DNS Zone Contributor".
var dnsZoneContributorRoleId = 'befefa01-2a29-4197-83a8-272ff33ce314'

// The user-assigned identity is also the pipeline's login (GitHub OIDC). Built-in roles.
var websiteContributorRoleId = 'de139f84-1756-47ae-9be6-808fbbe84772'
var blobContributorRoleId = 'ba92f5b4-2d11-453d-a403-e96b0029c9fe'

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

  // Lets the deploy workflow log in as this identity.
  resource githubLogin 'federatedIdentityCredentials' = {
    name: federatedCredentialName
    properties: {
      issuer: 'https://token.actions.githubusercontent.com'
      subject: 'repo:${githubRepository}:environment:${githubEnvironment}'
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

resource functionApp 'Microsoft.Web/sites@2024-11-01' = {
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
    // Documented for the 2024-11-01 API but missing from Bicep's type definition.
    #disable-next-line BCP037
    siteScopedCertificatesEnabled: siteScopedCertificates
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
        name: 'custom' // the Rust binary, a custom handler (function/host.json)
        version: '1.0'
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

// Custom hostname with a free App Service managed certificate. The certificate is only read: it is created in the
// portal, and renewal is automatic. It belongs to the app (siteScopedCertificates) or, in apps created before that
// existed, to the resource group; neither endpoint can read the other's. The DNS records it needs (CNAME and
// `asuid.` TXT for the hostname) are records, so they stay outside Bicep.
resource siteCertificate 'Microsoft.Web/sites/certificates@2024-11-01' existing = if (!empty(customHostname) && siteScopedCertificates) {
  parent: functionApp
  name: certificateName
}

resource certificate 'Microsoft.Web/certificates@2024-04-01' existing = if (!empty(customHostname) && !siteScopedCertificates) {
  name: certificateName
}

resource hostnameBinding 'Microsoft.Web/sites/hostNameBindings@2024-04-01' = if (!empty(customHostname)) {
  parent: functionApp
  name: customHostname
  properties: {
    hostNameType: 'Verified'
    sslState: 'SniEnabled'
    thumbprint: siteScopedCertificates ? siteCertificate!.properties.thumbprint : certificate!.properties.thumbprint
  }
}

module alerts '../ops/alerts.bicep' = {
  name: '${alertNamePrefix}-alerts'
  params: {
    workspaceId: workspace.id
    location: location
    appInsightsId: appInsights.id
    alertEmail: alertEmail
    namePrefix: alertNamePrefix
    healthUrl: 'https://${empty(customHostname) ? functionApp.properties.defaultHostName : customHostname}/api/health'
  }
}

// Generated by ops/build_workbook.py (CI checks it is current). The id is fixed so a deploy updates in place.
resource workbook 'Microsoft.Insights/workbooks@2023-06-01' = {
  name: workbookName
  location: location
  kind: 'shared'
  properties: {
    displayName: functionAppName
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
