use crate::config::ServiceType;
use tokio::process::Command;
use tracing::info;
use std::fs;
use rust_i18n::t;

pub async fn install(service_type: ServiceType, config_path: &str) -> anyhow::Result<()> {
    let exe_path = std::env::current_exe()?;
    let exe_path_str = exe_path.to_str().unwrap();
    let config_abs_path = std::fs::canonicalize(config_path)?;
    let config_path_str = config_abs_path.to_str().unwrap();

    match service_type {
        ServiceType::Systemd => {
            let content = format!(
                r#"[Unit]
Description=Talos Service
After=network.target

[Service]
ExecStart={} --config {}
Restart=always
User=root

[Install]
WantedBy=multi-user.target
"#,
                exe_path_str, config_path_str
            );
            fs::write("/etc/systemd/system/talos.service", content)?;
            Command::new("systemctl").arg("enable").arg("talos").status().await?;
            Command::new("systemctl").arg("start").arg("talos").status().await?;
        }
        ServiceType::RcService => {
            let content = format!(
                r#"#!/sbin/openrc-run

name="talos"
command="{}"
command_args="--config {}"
pidfile="/run/talos.pid"
command_background=true
"#,
                exe_path_str, config_path_str
            );
            fs::write("/etc/init.d/talos", content)?;
            Command::new("chmod").arg("+x").arg("/etc/init.d/talos").status().await?;
            Command::new("rc-update").arg("add").arg("talos").arg("default").status().await?;
            Command::new("rc-service").arg("talos").arg("start").status().await?;
        }
        ServiceType::Launchd => {
            let content = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.talos.service</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>--config</string>
        <string>{}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
</dict>
</plist>
"#,
                exe_path_str, config_path_str
            );
            let home = std::env::var("HOME")?;
            let plist_path = format!("{}/Library/LaunchAgents/com.talos.service.plist", home);
            // Ensure directory exists
            if let Some(parent) = std::path::Path::new(&plist_path).parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&plist_path, content)?;
            Command::new("launchctl").arg("load").arg(&plist_path).status().await?;
        }
    }
    info!("{}", t!("install_complete", service = format!("{:?}", service_type)));
    Ok(())
}

pub async fn uninstall(service_type: ServiceType) -> anyhow::Result<()> {
    match service_type {
        ServiceType::Systemd => {
            Command::new("systemctl").arg("stop").arg("talos").status().await?;
            Command::new("systemctl").arg("disable").arg("talos").status().await?;
            fs::remove_file("/etc/systemd/system/talos.service")?;
            Command::new("systemctl").arg("daemon-reload").status().await?;
        }
        ServiceType::RcService => {
            Command::new("rc-service").arg("talos").arg("stop").status().await?;
            Command::new("rc-update").arg("del").arg("talos").arg("default").status().await?;
            fs::remove_file("/etc/init.d/talos")?;
        }
        ServiceType::Launchd => {
            let home = std::env::var("HOME")?;
            let plist_path = format!("{}/Library/LaunchAgents/com.talos.service.plist", home);
            Command::new("launchctl").arg("unload").arg(&plist_path).status().await?;
            fs::remove_file(plist_path)?;
        }
    }
    info!("{}", t!("uninstall_complete", service = format!("{:?}", service_type)));
    Ok(())
}
