use crate::config::WebConfig;
use tracing::debug;
use reqwest::Client;
use rust_i18n::t;

pub async fn execute(config: &WebConfig) -> anyhow::Result<String> {
    let client = Client::new();
    debug!("{}", t!("fetching_url", url = config.url));
    
    let resp = client.get(&config.url).send().await?;
    let text = resp.text().await?;
    Ok(text)
}
