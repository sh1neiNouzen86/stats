# Stats for MacBook M-Series (Omarchy / Asahi Linux)

A full native rewrite of [exelban/stats](https://github.com/exelban/stats) built specifically for **Apple Silicon MacBooks (M1 / M2 / M3 / M4)** running **Omarchy** on **Asahi Linux / Arch Linux ARM**.

- **Zero macOS / Swift / Xcode dependencies** — rewritten from scratch in **Rust** (`stats-core` + `stats-probe` + **GPUI** desktop dashboard) with a native **Omarchy Shell Bar Plugin** (`Quickshell` / QML).
- **Direct Apple Silicon kernel telemetry** — reads `macsmc_hwmon`, `macsmc-battery`, `macsmc-ac`, `tps6598x` USB-C PD, Apple AGX `agx_stats` + `gpu_memory` + DRM `fdinfo`, heterogeneous E-Core / P-Core `cpufreq` & `topology`, ZRAM, and PSI memory pressure with near-zero CPU/battery overhead.

## Architecture

| Component | Path | Stack | Role |
|---|---|---|---|
| **Telemetry Engine** | `crates/stats-core` | Rust | Shared Apple Silicon / Asahi Linux collectors, rolling `HistoryAccumulator`, live hardware verifier, and Omarchy `colors.toml` theme loader |
| **Streaming Probe CLI** | `crates/stats-probe` | Rust | Lightweight single-process JSONL telemetry stream (`stats-probe --stream`), one-shot snapshots (`--once`), and live sensor/accumulator self-test (`--verify`) |
| **Desktop Dashboard** | `crates/stats-app` (`omarchy-stats`) | Rust + **GPUI** | GPU-accelerated native Wayland/Vulkan dashboard with live Omarchy theming, vector sparklines, and keyboard-first navigation |
| **Omarchy Bar Plugin** | `manifest.json`, `Panel.qml`, `components/` | Quickshell QML | Modular `exelban/stats`-style live bar indicators and tabbed popup cards for `omarchy-shell` |

## Covered Modules

1. **CPU (Apple Silicon E-Core & P-Core Aware)** — Total / User / System / IOWait %, heterogeneous E-Core & P-Core clusters (live MHz, min/max MHz, governor), per-core live utilization bars, load average (1/5/15m), uptime, top CPU processes.
2. **GPU (Apple AGX / Asahi Native)** — Live utilization % from `agx_stats` `busy_ns` deltas, requested frequency MHz, P-state, live GPU power (W), GPU die temperature (`temperature_raw / (temperature_scale * 64)`), jobs/s, unified VRAM usage (`gpu_memory`), and per-process GPU clients via `/proc/*/fdinfo/*` (`drm-driver: aurora`/`asahi`).
3. **Unified Memory, ZRAM & PSI** — Used / Available / Cached / Buffers / Active / Inactive / Unevictable, Swap, ZRAM original vs. compressed ratio (`/sys/block/zram0/mm_stat`), Linux PSI memory pressure (`/proc/pressure/memory`), top memory processes.
4. **Apple NVMe Disk** — Live Read/Write MB/s & IOPS (`/proc/diskstats`), NVMe Composite & Apple SMC NAND Flash temperatures, physical block device models, mounted volume usage, and top Disk I/O processes (`/proc/<pid>/io`).
5. **Network & Wi-Fi PHY** — Active interface auto-detection, live RX/TX speeds & session totals, zero-fork local IPv4/IPv6 (`getifaddrs`), default gateway, TCP/UDP socket counts, Wi-Fi SSID, signal dBm, link quality %, frequency MHz, and RX/TX PHY bitrates.
6. **Battery & SMC Accumulator** — Live charge %, status, wear health % (`charge_full / charge_full_design`), cycle count, voltage/current/wattage, energy (Wh) & charge (mAh), hardware SMC coulomb counter (`charge_counter`), time remaining, AC adapter live wattage & negotiated power limit, SMC charge control status (`charge_behaviour` & start/end thresholds), and per-port USB-C PD (`tps6598x`) state.
7. **Apple SMC Sensors & Fans** — Dynamic `macsmc_hwmon` + `nvme` + AGX discovery: all Temperatures, Power Rails (Total System, AC Input, 3.8V Rail, Heatpipe, GPU), Voltages, Currents, and Fans (RPM / min / target / max; graceful 0-fan Air, 1-fan 13" Pro, 2-fan 14"/16" Pro).
8. **Bluetooth & HID Peripherals** — Connected BlueZ devices and HID `/sys/class/power_supply` peripheral battery levels.
9. **Multi-Timezone World Clock** — Local clock + ISO week + world timezones (automatically inherits cities from `~/.config/omarchy/shell.json` `omarchy.elsewhen` when configured).
10. **Rolling History Accumulator** — Ring-buffered 60-sample time-series history across CPU, GPU, RAM, Disk R/W, Net RX/TX, System Power, GPU Power, Battery Power, Hottest Temp, and Fan RPM.

## Quick Install (Omarchy)

```bash
# 1. Install as an Omarchy shell plugin
omarchy plugin add https://github.com/sh1neiNouzen86/stats

# 2. Build & install stats-probe + omarchy-stats (GPUI dashboard) + desktop entry
cd ~/.config/omarchy/plugins/io.github.sh1neinouzen86.stats
chmod +x setup && ./setup

# 3. Put Stats on your Omarchy bar
omarchy bar put io.github.sh1neinouzen86.stats --section right
```

## Live Sensor & Accumulator Verification

Run the built-in multi-sample hardware verification suite:

```bash
stats-probe --verify
```

Stream live JSONL telemetry:

```bash
stats-probe --stream --interval-ms 1000
```

## Apple SMC Fan Control & Battery Charge Limit

```bash
# Inspect fan RPM, preset targets, and kernel lock state
stats-probe --fan-status

# Set fan target across all Apple SMC fans (auto | 25 | 50 | 80 | max | <N>rpm)
stats-probe --fan max
stats-probe --fan 80
stats-probe --fan auto

# Set Apple SMC battery charge threshold via omarchy-battery-charge-limit
stats-probe --charge-limit 80
stats-probe --charge-limit 100
```

> **Note on `linux-aurora` / `macsmc-hwmon` manual fan control:**
> `macsmc-hwmon` exposes writable `fan<N>_target` (`0644`, where `0` = SMC auto and positive RPM = manual target) only when the booted DeviceTree node `/soc/smc@.../hwmon/fan-F0Ac` includes the boolean property `apple,fan-manual-control;`. On stock `linux-aurora` DTBs where `apple,fan-manual-control` is omitted, `fan1_target` is read-only (`0444`), and both `omarchy-stats` and `stats-probe` report the exact kernel lock state clearly. Once enabled in the DTB (and reloaded via `update-m1n1`), the **Auto / 25% / 50% / 80% / Max** buttons in `omarchy-stats` and the bar popup work automatically.

## GPUI Dashboard Shortcuts (`omarchy-stats`)

| Key | Action |
|---|---|
| `0` – `9` | Jump to Overview (`0`) or any module (`1` CPU … `9` Clock) |
| `Tab` / `Shift+Tab` or `J` / `K` | Next / previous module |
| `Space` | Pause / resume live sampling |
| `U` | Toggle `°C` / `°F` temperature units |
| `R` | Force sample & reload Omarchy theme |
| `?` | Show / hide shortcuts overlay |
| `Q` / `Esc` | Close overlay or quit |

## Bar Plugin Settings

Configure via `omarchy bar set io.github.sh1neinouzen86.stats <key> <value> --json` or `~/.config/omarchy/shell.json`:

- `intervalMs` (default `1500`)
- `showCpu` (`true`), `showGpu` (`true`), `showRam` (`true`), `showPower` (`true`)
- `showTemp` (`false`), `showNet` (`false`), `showFan` (`false`), `showBattery` (`false`)
- `probePath` (`""` — auto-discovers `stats-probe`)

## License

MIT — see [LICENSE](LICENSE). Original macOS Stats inspiration by [exelban/stats](https://github.com/exelban/stats).
