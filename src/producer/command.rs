use crate::config::CommandConfig;
use tokio::process::Command;
use tracing::debug;
use rust_i18n::t;

pub async fn execute(config: &CommandConfig) -> anyhow::Result<String> {
    debug!("{}", t!("running_command", command = config.command));
    let output = Command::new("sh")
        .arg("-c")
        .arg(&config.command)
        .output()
        .await?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok(format!("STDOUT:\n{}\nSTDERR:\n{}", stdout, stderr))
}
