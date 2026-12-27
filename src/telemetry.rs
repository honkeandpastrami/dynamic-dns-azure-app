use serde_json::Value;

/// The log lines of one invocation. The Functions host writes them to Application Insights.
#[derive(Debug, Default)]
pub struct Log(Vec<String>);

impl Log {
    pub fn info(&mut self, message: impl Into<String>) {
        self.0.push(message.into());
    }

    /// Add one machine-parsable line (`ddns_event {json}`) so KQL can `parse_json()` it. Every event carries the
    /// running version.
    pub fn event(&mut self, version: &str, mut fields: Value) {
        fields["version"] = version.into();
        self.0.push(format!("ddns_event {fields}"));
    }

    pub fn into_lines(self) -> Vec<String> {
        self.0
    }
}
