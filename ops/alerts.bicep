// Alerts for <function-app>. Deploy with scripts/deploy-alerts. Design: docs/monitoring.md.
// Traffic is one home router, so both alerts are deliberately coarse: probe every 6 hours, any single 5xx counts.

param appInsightsName string = '<function-app>'
param workspaceId string
param alertEmail string = 'alerts@example.com'
// Must match the Application Insights resource's region (the resource group's can differ).
param location string

var healthUrl = 'https://ddns.example.com/api/health'
var testName = 'ddns-health'

resource appInsights 'Microsoft.Insights/components@2020-02-02' existing = {
  name: appInsightsName
}

resource actionGroup 'Microsoft.Insights/actionGroups@2023-01-01' = {
  name: 'ddns-alerts'
  location: 'global'
  properties: {
    groupShortName: 'ddns'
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

// Alert 1: /api/health must answer 200 {"status": "OK"} from 3 US locations; each retries 3 times before it
// reports a failure. The incident (docs/incident-2026-10-18-instance-cap.md) was requests that hang.
resource healthTest 'Microsoft.Insights/webtests@2022-06-15' = {
  name: testName
  location: location
  kind: 'standard'
  tags: {
    'hidden-link:${appInsights.id}': 'Resource'
  }
  properties: {
    Name: testName
    SyntheticMonitorId: testName
    Description: 'GET /api/health, expects 200 and "status": "OK"'
    Kind: 'standard'
    Enabled: true
    Frequency: 21600
    Timeout: 30
    RetryEnabled: true
    Locations: [
      { Id: 'us-ca-sjc-azr' } // West US
      { Id: 'us-fl-mia-edge' } // Central US
      { Id: 'us-va-ash-azr' } // East US
    ]
    Request: {
      RequestUrl: healthUrl
      HttpVerb: 'GET'
      ParseDependentRequests: false
      FollowRedirects: false
    }
    ValidationRules: {
      ExpectedHttpStatusCode: 200
      SSLCheck: true
      SSLCertRemainingLifetimeCheck: 14
      ContentValidation: {
        ContentMatch: '"status": "OK"'
        IgnoreCase: false
        PassIfTextFound: true
      }
    }
  }
}

// Fires when at least 2 of the 3 locations report a failure within 12 h (two 6 h runs).
resource healthAlert 'Microsoft.Insights/metricAlerts@2018-03-01' = {
  name: 'ddns-health-down'
  location: 'global'
  tags: {
    'hidden-link:${appInsights.id}': 'Resource'
    'hidden-link:${healthTest.id}': 'Resource'
  }
  properties: {
    description: '/api/health failed from at least 2 of 3 locations. See docs/incident-2026-10-18-instance-cap.md.'
    severity: 1
    enabled: true
    scopes: [
      healthTest.id
      appInsights.id
    ]
    evaluationFrequency: 'PT1H'
    windowSize: 'PT12H'
    criteria: {
      'odata.type': 'Microsoft.Azure.Monitor.WebtestLocationAvailabilityCriteria'
      webTestId: healthTest.id
      componentId: appInsights.id
      failedLocationCount: 2
    }
    actions: [
      { actionGroupId: actionGroup.id }
    ]
  }
}

// Alert 2: any 5xx. Success is not derived from the status code (a 400 is Success=true), so match ResultCode too.
resource errorAlert 'Microsoft.Insights/scheduledQueryRules@2022-06-15' = {
  name: 'ddns-server-error'
  location: location
  properties: {
    displayName: 'ddns: 5xx response'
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
