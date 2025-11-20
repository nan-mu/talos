use crate::config::OsqueryConfig;
use tokio::process::Command;
use tracing::debug;
use rust_i18n::t;

pub async fn execute(config: &OsqueryConfig) -> anyhow::Result<String> {
    debug!("{}", t!("running_osquery", query = config.query));
    // osqueryi --json "query"
    let output = Command::new("osqueryi")
        .arg("--json")
        .arg(&config.query)
        .output()
        .await?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
