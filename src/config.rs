use serde::{Deserialize, Serialize};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Args {
    #[arg(short, long)]
    pub config: Option<String>,

    #[arg(long)]
    pub redis_url: Option<String>,

    #[arg(long)]
    pub cpu_id: Option<usize>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    Install {
        #[arg(value_enum)]
        service_type: ServiceType,
    },
    Uninstall {
        #[arg(value_enum)]
        service_type: ServiceType,
    },
    Verify,
    Example {
        #[arg(short, long)]
        config: Option<String>,
    },
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceType {
    Systemd,
    RcService,
    Launchd,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub redis: RedisConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub producers: ProducersConfig,
    #[serde(default)]
    pub consumer: ConsumerConfig,
    #[serde(default)]
    pub cpu_id: usize,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            redis: RedisConfig::default(),
            logging: LoggingConfig::default(),
            producers: ProducersConfig::default(),
            consumer: ConsumerConfig::default(),
            cpu_id: 0,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoggingConfig {
    // output: terminal | file | both
    #[serde(default = "default_logging_output")]
    pub output: LogOutput,
    // file path when output includes file
    #[serde(default)]
    pub file_path: Option<String>,
    // tracing level filter, e.g. "trace", "debug", "info"
    #[serde(default = "default_logging_level")]
    pub level: String,
}

fn default_logging_output() -> LogOutput {
    LogOutput::Terminal
}

fn default_logging_level() -> String {
    // keep previous default verbosity
    "trace".to_string()
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogOutput {
    Terminal,
    File,
    Both,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            output: default_logging_output(),
            file_path: None,
            level: default_logging_level(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RedisConfig {
    pub url: String,
}

impl Default for RedisConfig {
    fn default() -> Self {
        Self {
            url: "redis://127.0.0.1:6379".to_string(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ProducersConfig {
    // New format: a list of named producer entries
    #[serde(default)]
    pub entries: Vec<ProducerEntry>,
}

impl Default for ProducersConfig {
    fn default() -> Self {
        Self { entries: Vec::new() }
    }
}

#[derive(Debug, Serialize, Clone)]
pub struct ProducerEntry {
    // name is the map key in YAML (e.g. - my_task: { ... })
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ProducerKind,
    // Redis internal table/key path, e.g. "producers:my_task"
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub run_once: bool,
    pub schedule: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProducerKind {
    Command,
    Osquery,
    Web,
}

// Custom deserialize to handle YAML shape: a sequence of single-key maps
impl<'de> serde::Deserialize<'de> for ProducerEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Error;
        use serde_yaml::Value;
        let map: std::collections::BTreeMap<String, Value> = serde::Deserialize::deserialize(deserializer)?;
        if map.len() != 1 {
            return Err(D::Error::custom("producer entry must be a single-key mapping"));
        }
        let (name, value) = map.into_iter().next().unwrap();
        // Deserialize inner value into an intermediate struct
        #[derive(Deserialize)]
        struct Inner {
            #[serde(rename = "type")]
            kind: ProducerKind,
            path: Option<String>,
            command: Option<String>,
            query: Option<String>,
            url: Option<String>,
            #[serde(default)]
            run_once: bool,
            schedule: String,
        }

        let inner: Inner = serde_yaml::from_value(value).map_err(D::Error::custom)?;

        Ok(ProducerEntry {
            name,
            kind: inner.kind,
            path: inner.path,
            command: inner.command,
            query: inner.query,
            url: inner.url,
            run_once: inner.run_once,
            schedule: inner.schedule,
        })
    }
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct CommandConfig {
    pub command: String,
    pub schedule: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct OsqueryConfig {
    pub query: String,
    pub schedule: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct WebConfig {
    pub url: String,
    pub schedule: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ConsumerConfig {
    #[serde(default = "crate::utils::default_buffer_size")]
    pub buffer_size: usize,
}

impl Default for ConsumerConfig {
    fn default() -> Self {
        Self {
            buffer_size: crate::utils::default_buffer_size(),
        }
    }
}
