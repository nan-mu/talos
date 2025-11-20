# Talos

Talos 是一个用 Rust 编写的轻量级、高性能定时任务运行器和数据收集器。它旨在按计划执行各种类型的“生产者”任务，并将结果通过管道传输到“消费者”（目前为 Redis）。

## 功能特性

- **灵活的生产者**：
  - **Command**：执行任意 Shell 命令。
  - **Osquery**：使用 `osqueryi` 对操作系统运行 SQL 查询。
  - **Web**：从 HTTP/HTTPS 端点获取数据。
- **Cron 调度**：使用标准 Cron 语法进行精确的任务调度。
- **Redis 消费者**：收集的数据被序列化为 JSON 并推送到 Redis 列表。
- **服务管理**：内置支持作为系统服务安装/卸载：
  - `systemd` (Linux)
  - `OpenRC` (Alpine/Gentoo)
  - `launchd` (macOS)
- **CPU 亲和性**：支持将服务绑定到特定的 CPU 核心。
- **国际化**：支持英语和中文（简体）。

## 前置条件

- **Rust**：用于构建项目的稳定版工具链（2024 edition）。
- **Redis**：用于数据消费的运行中 Redis 实例。
- **Osquery**（可选）：如果您计划使用 `osquery` 类型的生产者，则需要安装。

## 安装

### 从源码构建

```bash
cargo build --release
```

二进制文件将位于 `target/release/talos`。

## 配置

Talos 使用 YAML 配置文件。默认情况下，它会在 `~/.config/Talos/config.yml` 查找配置。

您可以使用以下命令生成默认的示例配置：

```bash
talos example
# 或者指定路径
talos example --config ./my_config.yml
```

### 配置结构

```yaml
redis:
  url: "redis://127.0.0.1:6379"

# Logging configuration
# `output`: one of `terminal`, `file`, or `both`. Defaults to `terminal`.
# `file_path`: optional path to write log file when `file` or `both` is selected.
# `level`: tracing level (trace, debug, info, warn, error). Defaults to `trace`.
logging:
  output: terminal
  # file_path: "talos.log"
  level: "trace"

producers:
  - hello_command:
      type: command
      path: "talos:hello_command"
      command: "echo hello"
      run_once: false
      schedule: "*/5 * * * * *"

  - osquery_processes:
      type: osquery
      path: "talos:osquery_processes"
      query: "select * from processes limit 1"
      run_once: false
      schedule: "*/10 * * * * *"

  - httpbin_get:
      type: web
      path: "talos:httpbin_get"
      url: "https://httpbin.org/get"
      run_once: false
      schedule: "*/15 * * * * *"

consumer:
  buffer_size: 100

cpu_id: 0
```

## 使用方法

### 运行服务

```bash
# 使用默认配置路径运行 (~/.config/Talos/config.yml)
./talos

# 使用指定配置运行
./talos --config /path/to/config.yml

# 覆盖 Redis URL
./talos --redis-url redis://localhost:6379
```

### CLI 命令

Talos 提供了几个用于管理的子命令：

- **验证配置**：
  检查配置文件是否有效以及 Redis 是否可达。
  ```bash
  ./talos verify --config config.yml
  ```

- **生成示例配置**：
  ```bash
  ./talos example --config new_config.yml
  ```

### 服务管理

Talos 可以将自己安装为后台服务。注意：这些命令通常需要 `sudo` 或 root 权限。

**安装服务：**

```bash
# 适用于 Systemd (Linux)
sudo ./talos install systemd

# 适用于 OpenRC (Alpine)
sudo ./talos install rc-service

# 适用于 Launchd (macOS)
./talos install launchd
```

**卸载服务：**

```bash
sudo ./talos uninstall systemd
```

## 开发

### Docker 环境

提供了一个 `docker-compose.yml` 用于开发，它会启动一个 Redis 实例和一个开发容器。

```bash
docker-compose up -d
```

### 运行测试

```bash
cargo test
```

## 许可证

[MIT](LICENSE)
