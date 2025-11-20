pub mod config;
pub mod consumer;
pub mod install;
pub mod producer;
#[cfg(test)]
pub mod tests;
pub mod utils;

use clap::Parser;
use config::{AppConfig, Args, Commands};
use rust_i18n::t;
use std::fs::File;
use std::io::{Read, Write};
use tracing::{debug, error, info};

rust_i18n::i18n!("locales");

fn init_logging(cfg: &crate::config::LoggingConfig) -> anyhow::Result<()> {
    // Simple logging initialization: always configure terminal output.
    // File or Both options are recognized in config, but file-targeted logging
    // is not yet implemented here — we default to terminal and log an info message.
    let level = match cfg.level.to_lowercase().as_str() {
        "trace" => tracing::Level::TRACE,
        "debug" => tracing::Level::DEBUG,
        "info" => tracing::Level::INFO,
        "warn" | "warning" => tracing::Level::WARN,
        "error" => tracing::Level::ERROR,
        _ => tracing::Level::TRACE,
    };

    let subscriber = tracing_subscriber::fmt()
        .event_format(utils::CustomFormatter)
        .with_max_level(level)
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    if cfg.output != crate::config::LogOutput::Terminal {
        info!(
            "file logging requested (output={:?}), but file logging not implemented yet; defaulting to terminal",
            cfg.output
        );
    }

    Ok(())
}

fn determine_config_path(args: &Args) -> anyhow::Result<String> {
    if let Some(path) = &args.config {
        return Ok(path.clone());
    }
    let mut path =
        dirs::home_dir().ok_or_else(|| anyhow::anyhow!("Could not find home directory"))?;
    path.push(".config");
    path.push("Talos");
    path.push("config.yml");
    Ok(path.to_string_lossy().to_string())
}

fn read_config_from_path(config_path: &str) -> anyhow::Result<AppConfig> {
    let mut config_str = String::new();
    if let Ok(mut f) = File::open(&config_path) {
        f.read_to_string(&mut config_str)?;
    } else {
        info!("{}", t!("config_not_found"));
    }
    let config: AppConfig = serde_yaml::from_str(&config_str).unwrap_or_default();
    Ok(config)
}

async fn process_cli(
    args: &Args,
    config: &mut AppConfig,
    config_path: &str,
) -> anyhow::Result<bool> {
    match &args.command {
        Some(Commands::Install { service_type }) => {
            install::install(*service_type, config_path).await?;
            return Ok(true);
        }
        Some(Commands::Uninstall { service_type }) => {
            install::uninstall(*service_type).await?;
            return Ok(true);
        }
        Some(Commands::Verify) => {
            info!("{}", t!("verifying_config"));

            use cron::Schedule;
            use std::str::FromStr;

            for entry in &config.producers.entries {
                if let Err(e) = Schedule::from_str(&entry.schedule) {
                    match entry.kind {
                        crate::config::ProducerKind::Command => anyhow::bail!(
                            "{}",
                            t!(
                                "invalid_schedule_command",
                                command = entry.command.clone().unwrap_or_default(),
                                error = e
                            )
                        ),
                        crate::config::ProducerKind::Osquery => anyhow::bail!(
                            "{}",
                            t!(
                                "invalid_schedule_osquery",
                                query = entry.query.clone().unwrap_or_default(),
                                error = e
                            )
                        ),
                        crate::config::ProducerKind::Web => anyhow::bail!(
                            "{}",
                            t!(
                                "invalid_schedule_web",
                                url = entry.url.clone().unwrap_or_default(),
                                error = e
                            )
                        ),
                    }
                }
            }

            let client = redis::Client::open(config.redis.url.clone())?;
            let mut con = client.get_multiplexed_async_connection().await?;
            let _: () = redis::cmd("PING").query_async(&mut con).await?;
            info!("{}", t!("redis_connection_success"));
            info!("{}", t!("config_valid"));
            return Ok(true);
        }
        Some(Commands::Example {
            config: example_path,
        }) => {
            let target_path = if let Some(p) = example_path {
                std::path::PathBuf::from(p)
            } else {
                let mut path = dirs::home_dir()
                    .ok_or_else(|| anyhow::anyhow!("Could not find home directory"))?;
                path.push(".config");
                path.push("Talos");
                path.push("config.yml");
                path
            };

            if let Some(parent) = target_path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            let default_config = AppConfig::default();
            let yaml = serde_yaml::to_string(&default_config)?;

            match File::create(&target_path) {
                Ok(mut f) => {
                    f.write_all(yaml.as_bytes())?;
                    info!(
                        "{}",
                        t!("example_generated", path = target_path.to_string_lossy())
                    );
                }
                Err(e) => {
                    error!("{}", t!("example_failed", error = e));
                }
            }
            return Ok(true);
        }
        None => Ok(false),
    }
}

pub async fn run(maybe_config: Option<AppConfig>) -> anyhow::Result<()> {
    // If a config is provided, use it directly (test mode): do not parse CLI args
    // or process CLI subcommands. In this mode we spawn background tasks and
    // return immediately so tests can proceed. If None, run the normal
    // CLI-driven service startup which blocks forever.

    if let Some(config) = maybe_config {
        // Initialize logging from provided config
        init_logging(&config.logging)?;

        // Debug non-default config
        debug!("{}", t!("active_config", config = format!("{:?}", config)));

        // Set CPU affinity (best-effort)
        if let Some(core_ids) = core_affinity::get_core_ids() {
            if let Some(core) = core_ids.get(config.cpu_id) {
                core_affinity::set_for_current(*core);
                info!("{}", t!("pinned_cpu", cpu = config.cpu_id));
            } else {
                error!("{}", t!("cpu_not_found", cpu = config.cpu_id));
            }
        }

        // Spawn producers and consumer and return immediately (non-blocking test mode)
        tokio::spawn(async move {
            let producer_rx = producer::run(config.producers.clone()).await;

            let redis_url = config.redis.url.clone();
            let consumer_config = config.consumer.clone();
            let r_url = redis_url.clone();
            let c_conf = consumer_config.clone();
            tokio::spawn(async move {
                consumer::run(c_conf, producer_rx, r_url).await;
            });
        });

        info!("{}", t!("service_started"));
        return Ok(());
    }

    // Normal CLI-driven path
    let args = Args::parse();

    let config_path = determine_config_path(&args)?;

    // Load config early so logging preferences are available
    let mut config = read_config_from_path(&config_path)?;

    init_logging(&config.logging)?;

    // Override with clap
    if let Some(url) = &args.redis_url {
        config.redis.url = url.clone();
    }
    if let Some(cpu) = args.cpu_id {
        config.cpu_id = cpu;
    }

    // Process CLI subcommands early; if one ran, exit afterward.
    if process_cli(&args, &mut config, &config_path).await? {
        return Ok(());
    }

    // Debug non-default config (simplified check)
    debug!("{}", t!("active_config", config = format!("{:?}", config)));

    // Set CPU affinity
    if let Some(core_ids) = core_affinity::get_core_ids() {
        if let Some(core) = core_ids.get(config.cpu_id) {
            core_affinity::set_for_current(*core);
            info!("{}", t!("pinned_cpu", cpu = config.cpu_id));
        } else {
            error!("{}", t!("cpu_not_found", cpu = config.cpu_id));
        }
    }

    // Spawn the long-running service tasks so they run in background.
    tokio::spawn(async move {
        // Start Producers (this returns a broadcast receiver)
        let producer_rx = producer::run(config.producers.clone()).await;

        // Start Consumer for Producers
        let redis_url = config.redis.url.clone();
        let consumer_config = config.consumer.clone();
        let r_url = redis_url.clone();
        let c_conf = consumer_config.clone();
        tokio::spawn(async move {
            consumer::run(c_conf, producer_rx, r_url).await;
        });
    });

    info!("{}", t!("service_started"));

    // Block forever so run does not return when running the service.
    std::future::pending::<()>().await;
    Ok(())
}
