// Alerts for <function-app>. Deploy with scripts/deploy-alerts. Design: docs/monitoring.md.
// Traffic is one home router, so the alert is deliberately coarse: any single 5xx counts.

param workspaceId string
param alertEmail string = 'alerts@example.com'
// The app's region (the resource group's can differ); scripts/deploy-alerts reads it from Application Insights.
param location string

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

// Any 5xx response. Success is not derived from the status code (a 400 is Success=true), so match ResultCode too.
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
