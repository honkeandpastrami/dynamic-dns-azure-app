// Alerts for the dynamic DNS function app. Deployed by infra/main.bicep (scripts/deploy-infra). Design: docs/monitoring.md.
// Traffic is one home router, so the alert is deliberately coarse: any single 5xx counts.

param workspaceId string
param alertEmail string
// The app's region (the resource group's can differ); infra/main.bicep passes it.
param location string
param appInsightsId string
param healthUrl string
param namePrefix string

resource actionGroup 'Microsoft.Insights/actionGroups@2023-01-01' = {
  name: '${namePrefix}-alerts'
  location: 'global'
  properties: {
    groupShortName: namePrefix
    enabled: true
    emailReceivers: [
      {
        name: 'alerts'
        emailAddress: alertEmail
        useCommonAlertSchema: true
      }
    ]
  }
}

// Any 5xx response. Success is not derived from the status code (a 400 is Success=true), so match ResultCode too.
resource errorAlert 'Microsoft.Insights/scheduledQueryRules@2022-06-15' = {
  name: '${namePrefix}-server-error'
  location: location
  properties: {
    displayName: '${namePrefix}: 5xx response'
    description: 'At least one request returned 5xx in the last 6 h. Query it in AppRequests.'
    severity: 2
    enabled: true
    evaluationFrequency: 'PT6H'
    windowSize: 'PT6H'
    scopes: [workspaceId]
    autoMitigate: false
    criteria: {
      allOf: [
        {
          query: 'AppRequests | where Success == false or toint(ResultCode) >= 500'
          timeAggregation: 'Count'
          operator: 'GreaterThan'
          threshold: 0
          failingPeriods: {
            numberOfEvaluationPeriods: 1
            minFailingPeriodsToAlert: 1
          }
        }
      ]
    }
    actions: {
      actionGroups: [actionGroup.id]
    }
  }
}

// Availability probe: GET /api/health every 15 min from three locations. This is what catches
// a hang at the instance cap, which never reaches the app and so never logs a 5xx.
resource healthTest 'Microsoft.Insights/webtests@2022-06-15' = {
  name: '${namePrefix}-health'
  location: location
  kind: 'standard'
  tags: {
    'hidden-link:${appInsightsId}': 'Resource'
  }
  properties: {
    Name: '${namePrefix}-health'
    SyntheticMonitorId: '${namePrefix}-health'
    Description: 'GET /api/health, expects 200 and "status": "OK"'
    Kind: 'standard'
    Enabled: true
    Frequency: 900
    Timeout: 30
    RetryEnabled: true
    Locations: [
      { Id: 'us-ca-sjc-azr' }
      { Id: 'us-fl-mia-edge' }
      { Id: 'us-va-ash-azr' }
    ]
    Request: {
      RequestUrl: healthUrl
      HttpVerb: 'GET'
      FollowRedirects: false
      ParseDependentRequests: false
    }
    ValidationRules: {
      ExpectedHttpStatusCode: 200
      SSLCheck: true
    }
  }
}

resource healthDown 'Microsoft.Insights/metricAlerts@2018-03-01' = {
  name: '${namePrefix}-health-down'
  location: 'global'
  tags: {
    'hidden-link:${appInsightsId}': 'Resource'
    'hidden-link:${healthTest.id}': 'Resource'
  }
  properties: {
    description: '/api/health failed from at least 2 of 3 locations. A hang at the instance cap looks like this.'
    severity: 1
    enabled: true
    evaluationFrequency: 'PT1H'
    windowSize: 'PT12H'
    scopes: [healthTest.id, appInsightsId]
    criteria: {
      'odata.type': 'Microsoft.Azure.Monitor.WebtestLocationAvailabilityCriteria'
      webTestId: healthTest.id
      componentId: appInsightsId
      failedLocationCount: 2
    }
    actions: [
      { actionGroupId: actionGroup.id }
    ]
  }
}
