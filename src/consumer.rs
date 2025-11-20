use crate::config::ConsumerConfig;
use crate::producer::ProducerReceiver;
use redis::AsyncCommands;
use tracing::{error, info, debug};
use rust_i18n::t;

pub async fn run(_config: ConsumerConfig, mut rx: ProducerReceiver, redis_url: String) {
    let client = match redis::Client::open(redis_url.clone()) {
        Ok(client) => client,
        Err(e) => {
            error!("{}", t!("external_consumer_redis_error", error = e));
            return;
        }
    };

    let mut con = match client.get_multiplexed_async_connection().await {
        Ok(con) => con,
        Err(e) => {
            error!("{}", t!("external_consumer_connect_error", error = e));
            return;
        }
    };

    info!("{}", t!("connected_redis", url = redis_url));

    loop {
        match rx.recv().await {
            Ok(msg) => {
                debug!("{}", t!("received_message", source = msg.source));
                // Generate an incrementing sequence in Redis (for uniqueness/tracking)
                let seq_key = "talos:seq";
                let seq: u64 = match con.incr(seq_key, 1).await {
                    Ok(s) => s,
                    Err(e) => {
                        error!("{}", t!("failed_incr_redis", error = e));
                        0
                    }
                };

                // Try to parse the incoming message data as JSON. If it's an object, insert talos_time.
                // Otherwise, build a wrapper object { talos_time, talos_seq, msg }
                let talos_time = chrono::Utc::now().to_rfc3339();
                let payload = match serde_json::from_str::<serde_json::Value>(&msg.data) {
                    Ok(mut v) => {
                        match v {
                            serde_json::Value::Object(ref mut map) => {
                                map.insert("talos_time".to_string(), serde_json::Value::String(talos_time.clone()));
                                map.insert("talos_seq".to_string(), serde_json::Value::Number(serde_json::Number::from(seq)));
                                serde_json::Value::Object(map.clone())
                            }
                            other => {
                                let mut m = serde_json::Map::new();
                                m.insert("talos_time".to_string(), serde_json::Value::String(talos_time.clone()));
                                m.insert("talos_seq".to_string(), serde_json::Value::Number(serde_json::Number::from(seq)));
                                m.insert("msg".to_string(), other);
                                serde_json::Value::Object(m)
                            }
                        }
                    }
                    Err(_) => {
                        // Not valid JSON, wrap as string
                        let mut m = serde_json::Map::new();
                        m.insert("talos_time".to_string(), serde_json::Value::String(talos_time.clone()));
                        m.insert("talos_seq".to_string(), serde_json::Value::Number(serde_json::Number::from(seq)));
                        m.insert("msg".to_string(), serde_json::Value::String(msg.data.clone()));
                        serde_json::Value::Object(m)
                    }
                };

                let json = match serde_json::to_string(&payload) {
                    Ok(j) => j,
                    Err(e) => {
                        error!("{}", t!("failed_serialize", error = e));
                        continue;
                    }
                };

                // Use message-specific redis_path if provided, otherwise default to "producer_data"
                let key = msg.redis_path.clone().unwrap_or_else(|| "producer_data".to_string());
                let _: () = match con.rpush::<_, _, ()>(key, json).await {
                    Ok(_) => (),
                    Err(e) => {
                        error!("{}", t!("failed_push_redis", error = e));
                    }
                };
            }
            Err(e) => {
                error!("{}", t!("failed_receive_message", error = e));
                // If channel is closed, exit
                break;
            }
        }
    }
}
