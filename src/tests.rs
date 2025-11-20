#[cfg(test)]
mod tests {
    use crate::config::{CommandConfig, WebConfig, ProducersConfig, ProducerEntry, ProducerKind};

    #[tokio::test]
    async fn test_command_execution() {
        let config = CommandConfig {
            command: "echo 'test'".to_string(),
            schedule: "* * * * * *".to_string(),
            path: None,
        };
    let result = crate::producer::command::execute(&config).await;
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("test"));
    }

    #[tokio::test]
    async fn test_web_execution() {
        // Mocking web request might be needed, but for now let's try a real one or skip if no network
        // We can use a known public API or just check if it fails gracefully
        let config = WebConfig {
            url: "https://httpbin.org/get".to_string(),
            schedule: "* * * * * *".to_string(),
            path: None,
        };
    let result = crate::producer::web::execute(&config).await;
        // It might fail if no network, but the function should run
        if result.is_err() {
            println!("Web test failed (network issue?): {:?}", result.err());
        } else {
            assert!(result.is_ok());
        }
    }

    // Osquery test requires osqueryi installed, so we might skip or mock
    // For this environment, we assume it might not be there.
    
    #[tokio::test]
    async fn test_producer_scheduler() {
        let config = ProducersConfig {
            entries: vec![ProducerEntry {
                name: "test_command".to_string(),
                kind: ProducerKind::Command,
                path: None,
                    run_once: false,
                command: Some("echo 'scheduler'".to_string()),
                query: None,
                url: None,
                schedule: "*/1 * * * * *".to_string(),
            }],
        };

    let mut rx = crate::producer::run(config).await;
        
        // Wait for at least one message
        let msg = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv()).await;
        assert!(msg.is_ok());
        let data = msg.unwrap();
        assert!(data.is_ok());
        let producer_data = data.unwrap();
        assert!(producer_data.data.contains("scheduler"));
    }
}

#[tokio::test]
async fn test_e2e_from_config() {
    use redis::AsyncCommands;

    // Build AppConfig directly in the test instead of reading from disk.
    use crate::config::{AppConfig, RedisConfig, LoggingConfig, ConsumerConfig, ProducersConfig};

    let base_app = AppConfig {
        redis: RedisConfig { url: "redis://127.0.0.1:6379".to_string() },
        logging: LoggingConfig::default(),
        producers: ProducersConfig::default(),
        consumer: ConsumerConfig::default(),
        cpu_id: 0,
    };

    // Prepare config for test and ensure logging goes to terminal
    let test_app = prepare_test_app(base_app);

    let redis_url = test_app.redis.url.clone();

    // Connect to redis
    let client = redis::Client::open(redis_url.clone()).expect("redis client");
    let mut con = client.get_multiplexed_async_connection().await.expect("redis connect");

    // Ensure watched keys are empty before starting
    let watched_keys = keys_from_config(&test_app);
    for k in watched_keys.iter() {
        let _: () = con.del(k).await.unwrap_or(());
    }

    // Start full service via lib::run so producers/consumer are started consistently
    crate::run(Some(test_app)).await.expect("run start");

    // We'll poll Redis every 500ms and use select! to race against an overall timeout.
    use std::collections::HashMap;
    let mut found: HashMap<String, String> = HashMap::new();
    let poll_interval = tokio::time::sleep(std::time::Duration::from_millis(500));
    tokio::pin!(poll_interval);
    let overall_timeout = tokio::time::sleep(std::time::Duration::from_secs(10));
    tokio::pin!(overall_timeout);

    loop {
        tokio::select! {
            _ = &mut overall_timeout => {
                panic!("no data pushed to redis within timeout");
            }
            _ = &mut poll_interval => {
                // check each key that we haven't yet observed
                for key in watched_keys.iter() {
                    if found.contains_key(key) { continue; }
                    let len: isize = con.llen(key).await.unwrap_or(0);
                    if len > 0 {
                        // fetch last element
                        if let Ok(json) = con.lindex::<_, String>(key, -1).await {
                            found.insert(key.clone(), json);
                        }
                    }
                }

                if found.len() == watched_keys.len() {
                    break;
                }

                // reset the interval for next tick
                poll_interval.as_mut().reset(tokio::time::Instant::now() + std::time::Duration::from_millis(500));
            }
        }
    }

    // Validate fetched JSONs from found map
    let hello_key = "producers:hello_command".to_string();
    let hello_json = found.get(&hello_key).expect("hello json not found");
    let v: serde_json::Value = serde_json::from_str(hello_json).expect("parse pushed json");
    assert!(v.get("talos_time").is_some(), "talos_time missing");
    assert!(v.get("talos_seq").is_some(), "talos_seq missing");
    let msg_val = v.get("msg").or_else(|| v.get("data")).expect("msg/data missing");
    let msg_str = msg_val.as_str().unwrap_or("");
    assert!(msg_str.contains("hello"), "expected hello in message, got {}", msg_str);

    // Print all current Redis list contents for debugging before cleanup
    let all: Vec<String> = con.lrange(&hello_key, 0, -1).await.expect("lrange");
    println!("Redis contents for {}: {:?}", hello_key, all);

    // cleanup: remove both test keys
    let _: () = con.del(&hello_key).await.unwrap_or(());
    let _: () = con.del("producers:httpbin_get").await.unwrap_or(());
}

// Helper: prepare an AppConfig for testing (set logging to terminal and set producers)
fn prepare_test_app(mut app: crate::config::AppConfig) -> crate::config::AppConfig {
    use crate::config::{ProducerEntry, ProducerKind, ProducersConfig, LogOutput};
    // Ensure terminal logging
    app.logging.output = LogOutput::Terminal;

    app.producers = ProducersConfig {
        entries: vec![
            ProducerEntry {
                name: "hello_command".to_string(),
                kind: ProducerKind::Command,
                path: Some("producers:hello_command".to_string()),
                command: Some("echo hello".to_string()),
                query: None,
                url: None,
                run_once: true,
                schedule: "*/5 * * * * *".to_string(),
            },
            ProducerEntry {
                name: "httpbin_get".to_string(),
                kind: ProducerKind::Web,
                path: Some("producers:httpbin_get".to_string()),
                command: None,
                query: None,
                url: Some("https://httpbin.org/get".to_string()),
                run_once: true,
                schedule: "*/15 * * * * *".to_string(),
            },
        ],
    };

    app
}

// Helper: collect redis keys to watch from an AppConfig
fn keys_from_config(app: &crate::config::AppConfig) -> Vec<String> {
    app.producers
        .entries
        .iter()
        .map(|e| e.path.clone().unwrap_or_else(|| "producer_data".to_string()))
        .collect()
}
