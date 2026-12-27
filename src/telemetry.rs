use serde_json::Value;

/// Log lines of one invocation. The Functions host sends them to Application Insights, all at `Information`.
#[derive(Debug, Default)]
pub struct Log(Vec<String>);

impl Log {
    pub fn info(&mut self, message: impl Into<String>) {
        self.0.push(message.into());
    }

    /// Adds a `ddns_event {json}` line, the format the queries in `ops/` parse.
    pub fn event(&mut self, version: &str, mut fields: Value) {
        fields["version"] = version.into();
        self.0.push(format!("ddns_event {fields}"));
    }

    pub fn into_lines(self) -> Vec<String> {
        self.0
    }
}
