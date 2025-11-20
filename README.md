# Talos

Talos is a lightweight, high-performance scheduled task runner and data collector written in Rust. It is designed to execute various types of "producer" tasks on a schedule and pipe the results into a "consumer" (currently Redis).

## Features

- **Flexible Producers**:
  - **Command**: Execute arbitrary shell commands.
  - **Osquery**: Run SQL queries against the operating system using `osqueryi`.
  - **Web**: Fetch data from HTTP/HTTPS endpoints.
- **Cron Scheduling**: Precise task scheduling using standard cron syntax.
- **Redis Consumer**: collected data is serialized to JSON and pushed to a Redis list.
- **Service Management**: Built-in support for installing/uninstalling as a system service:
  - `systemd` (Linux)
  - `OpenRC` (Alpine/Gentoo)
  - `launchd` (macOS)
- **CPU Affinity**: Option to pin the service to a specific CPU core.
- **Internationalization**: Supports English and Chinese (Simplified).

## Prerequisites

- **Rust**: Stable toolchain (2024 edition) to build the project.
- **Redis**: A running Redis instance for data consumption.
- **Osquery** (Optional): Required if you plan to use `osquery` type producers.

## Installation

### Build from Source

```bash
cargo build --release
```

The binary will be available at `target/release/talos`.

## Configuration

Talos uses a YAML configuration file. By default, it looks for `~/.config/Talos/config.yml`.

You can generate a default example configuration using:

```bash
talos example
# or specify a path
talos example --config ./my_config.yml
```

### Configuration Structure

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

## Usage

### Running the Service

```bash
# Run with default config path (~/.config/Talos/config.yml)
./talos

# Run with specific config
./talos --config /path/to/config.yml

# Override Redis URL
./talos --redis-url redis://localhost:6379
```

### CLI Commands

Talos provides several subcommands for management:

- **Verify Configuration**:
  Checks if the configuration file is valid and if Redis is reachable.
  ```bash
  ./talos verify --config config.yml
  ```

- **Generate Example Config**:
  ```bash
  ./talos example --config new_config.yml
  ```

### Service Management

Talos can install itself as a background service. Note: These commands typically require `sudo` or root privileges.

**Install Service:**

```bash
# For Systemd (Linux)
sudo ./talos install systemd

# For OpenRC (Alpine)
sudo ./talos install rc-service

# For Launchd (macOS)
./talos install launchd
```

**Uninstall Service:**

```bash
sudo ./talos uninstall systemd
```

## Development

### Docker Environment

A `docker-compose.yml` is provided for development, spinning up a Redis instance and a dev container.

```bash
docker-compose up -d
```

### Running Tests

```bash
cargo test
```

## License

[MIT](LICENSE)
