# HLstatsX:CE Rust Daemon

A memory-safe, async Rust replacement for the legacy Perl daemon (`scripts/hlstats.pl`).
It uses the same `hlstats.conf` format and MySQL schema, built for low CPU usage and smooth event throughput on busy (40+ player) servers.

## What It Improves
- **Async UDP loop + bounded queue (`tokio`)** — prevents CPU spikes and unbounded memory growth during event bursts.
- **Batched MySQL writes (`sqlx`)** — flushes queued events inside transactions on a configurable batch size or interval.
- **Slice-based log parser** — parses HLDS / Source / CS2 log lines directly without chained regex backtracking.
- **Async RCON client** — sends commands back to game servers without blocking log ingestion.
- **Single static-style binary** — builds for Windows 32/64-bit and Linux 32/64-bit.

## Building from Source
```bash
cd scripts/rust
cargo build --release
```

The binary is output to:
- Linux: `scripts/rust/target/release/hlstatsx-daemon`
- Windows: `scripts/rust/target/release/hlstatsx-daemon.exe`

## Running
Reuse your existing `scripts/hlstats.conf`:
```bash
./hlstatsx-daemon --config ../hlstats.conf
```

On Windows PowerShell:
```powershell
.\hlstatsx-daemon.exe --config ..\hlstats.conf
```

If `--config` / `-c` is omitted, it defaults to `hlstats.conf` in the current working directory.

## Configuration
All standard `hlstats.conf` keys work as-is (`DBHost`, `DBUsername`, `DBPassword`, `DBName`, `BindIP`, `Port`, `EventQueueSize`, `DebugLevel`).

Optional Rust-specific keys:
- `DBPoolSize` (default: `8`) — maximum concurrent MySQL connections.
- `FlushIntervalMs` (default: `500`) — max time before flushing a partial event batch.

## Prebuilt Binaries (GitHub Actions)
The `.github/workflows/rust-daemon-release.yml` workflow builds release binaries for:
- `windows-x64` (`x86_64-pc-windows-msvc`)
- `windows-x86` (`i686-pc-windows-msvc`)
- `linux-x86_64` (`x86_64-unknown-linux-gnu`)
- `linux-x86` (`i686-unknown-linux-gnu`)

Releases are published manually via `workflow_dispatch` with SHA256 checksums and a commit changelog.
