use talos::run;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Normal startup: no test-provided config
    run(None).await?;
    Ok(())
}
