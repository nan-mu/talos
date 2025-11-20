pub mod command;
pub mod osquery;
pub mod web;

use crate::config::{
    CommandConfig, OsqueryConfig, ProducerEntry, ProducerKind, ProducersConfig, WebConfig,
};
use anyhow::anyhow;
use cron::Schedule;
use rust_i18n::t;
use serde::{Deserialize, Serialize};
use std::collections::BinaryHeap;
use std::convert::TryFrom;
use std::str::FromStr;
use tokio::sync::broadcast;
use tokio::time::Duration;
use tracing::error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProducerData {
    pub source: String,
    pub data: String,
    pub timestamp: i64,
    // Optional redis key/path where this data should be stored
    pub redis_path: Option<String>,
}

pub type ProducerReceiver = broadcast::Receiver<ProducerData>;
pub type ProducerSender = broadcast::Sender<ProducerData>;

#[derive(Debug, Clone)]
pub enum Task {
    Command(CommandConfig),
    Osquery(OsqueryConfig),
    Web(WebConfig),
}

// Scheduled record used by centralized scheduler
#[derive(Clone)]
struct Scheduled {
    schedule: Schedule,
    next: chrono::DateTime<chrono::Local>,
    // sequence to keep FIFO for equal timestamps
    seq: u64,
    task: Task,
}

// Implement ordering so BinaryHeap pops the earliest `next` first.
impl PartialEq for Scheduled {
    fn eq(&self, other: &Self) -> bool {
        self.next == other.next
    }
}
impl Eq for Scheduled {}
impl PartialOrd for Scheduled {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        // invert ordering so the smallest `next` is considered greatest for the max-heap
        Some(other.next.cmp(&self.next))
    }
}
impl Ord for Scheduled {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // invert ordering so the smallest `next` is popped first
        other.next.cmp(&self.next)
    }
}

impl TryFrom<ProducerEntry> for Scheduled {
    type Error = anyhow::Error;

    fn try_from(entry: ProducerEntry) -> Result<Self, Self::Error> {
        use chrono::Local;
        let sched = Schedule::from_str(&entry.schedule)
            .map_err(|e| anyhow!("failed parse schedule: {}: {}", entry.schedule, e))?;

        match entry.kind {
            ProducerKind::Command => {
                let cmd = entry
                    .command
                    .ok_or_else(|| anyhow!("missing command for producer {}", entry.name))?;
                let cfg = CommandConfig {
                    command: cmd,
                    schedule: entry.schedule.clone(),
                    path: entry.path.clone(),
                };
                let next = if entry.run_once {
                    chrono::Local::now()
                } else if let Some(n) = sched.upcoming(Local).next() {
                    n
                } else {
                    return Err(anyhow!("no upcoming schedule for {}", entry.name));
                };

                Ok(Scheduled {
                    schedule: sched,
                    next,
                    seq: 0,
                    task: Task::Command(cfg),
                })
            }
            ProducerKind::Osquery => {
                let q = entry
                    .query
                    .ok_or_else(|| anyhow!("missing query for producer {}", entry.name))?;
                let cfg = OsqueryConfig {
                    query: q,
                    schedule: entry.schedule.clone(),
                    path: entry.path.clone(),
                };
                let next = if entry.run_once {
                    chrono::Local::now()
                } else if let Some(n) = sched.upcoming(Local).next() {
                    n
                } else {
                    return Err(anyhow!("no upcoming schedule for {}", entry.name));
                };

                Ok(Scheduled {
                    schedule: sched,
                    next,
                    seq: 0,
                    task: Task::Osquery(cfg),
                })
            }
            ProducerKind::Web => {
                let u = entry
                    .url
                    .ok_or_else(|| anyhow!("missing url for producer {}", entry.name))?;
                let cfg = WebConfig {
                    url: u,
                    schedule: entry.schedule.clone(),
                    path: entry.path.clone(),
                };
                let next = if entry.run_once {
                    chrono::Local::now()
                } else if let Some(n) = sched.upcoming(Local).next() {
                    n
                } else {
                    return Err(anyhow!("no upcoming schedule for {}", entry.name));
                };

                Ok(Scheduled {
                    schedule: sched,
                    next,
                    seq: 0,
                    task: Task::Web(cfg),
                })
            }
        }
    }
}

/// Centralized scheduler: initialize a queue sorted by next run time, then loop:
/// pop the earliest task, sleep until it's due, run it, send the result, compute next run and reinsert.
/// This avoids spawning one scheduler per task and lets us compute waits as differences between tasks.
/// The run() function below will spawn a background task that performs this loop.
pub async fn run(config: ProducersConfig) -> ProducerReceiver {
    let (data_tx, data_rx) = broadcast::channel(100);
    // Build initial schedule queue
    tokio::spawn(async move {
        let mut queue: BinaryHeap<Scheduled> = BinaryHeap::new();
        let mut seq_counter: u64 = 0;

        for entry in config.entries {
            match Scheduled::try_from(entry) {
                Ok(mut s) => {
                    s.seq = seq_counter;
                    seq_counter = seq_counter.wrapping_add(1);
                    tracing::debug!("scheduled task seq={} next={}", s.seq, s.next);
                    queue.push(s);
                }
                Err(e) => {
                    error!("{}", e);
                    panic!("Unexpected error during scheduling");
                }
            }
        }

        // main scheduling loop
        loop {
            if queue.is_empty() {
                panic!("no scheduled tasks available");
            }

            // pop earliest scheduled task (ordering implemented so earliest next is popped first)
            let mut sched = match queue.pop() {
                Some(s) => s,
                None => continue,
            };

            let now = chrono::Local::now();
            let wait = if sched.next > now {
                match (sched.next - now).to_std() {
                    Ok(d) => d,
                    Err(_) => Duration::from_secs(0),
                }
            } else {
                Duration::from_secs(0)
            };

            tracing::debug!(
                "popping task seq={} next={} now={}",
                sched.seq,
                sched.next,
                now
            );
            tokio::time::sleep(wait).await;

            // execute task
            let data_tx = data_tx.clone();
            let task = sched.task.clone();
            tokio::spawn(async move {
                let (source, result, path) = match &task {
                    Task::Command(c) => (
                        format!("command:{}", c.command),
                        command::execute(c).await,
                        c.path.clone(),
                    ),
                    Task::Osquery(c) => (
                        format!("osquery:{}", c.query),
                        osquery::execute(c).await,
                        c.path.clone(),
                    ),
                    Task::Web(c) => (
                        format!("web:{}", c.url),
                        web::execute(c).await,
                        c.path.clone(),
                    ),
                };

                match result {
                    Ok(data) => {
                        let msg = ProducerData {
                            source: source.clone(),
                            data,
                            timestamp: chrono::Utc::now().timestamp(),
                            redis_path: path.clone(),
                        };
                        if let Err(e) = data_tx.send(msg) {
                            error!("{}", t!("failed_send_producer", error = e));
                        }
                    }
                    Err(e) => {
                        error!("{}", t!("task_failed", name = source, error = e));
                    }
                }
            });

            // compute and insert next run for this scheduled task
            if let Some(next_run) = sched.schedule.upcoming(chrono::Local).next() {
                sched.next = next_run;
                sched.seq = seq_counter;
                seq_counter = seq_counter.wrapping_add(1);
                tracing::debug!("rescheduled task seq={} next={}", sched.seq, sched.next);
                queue.push(sched);
            }
        }
    });

    data_rx
}
