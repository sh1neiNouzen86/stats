# Stats for MacBook M-Series (Omarchy)

> **Attribution — Please star the original project!**
> This project is a Linux / Apple Silicon rewrite inspired by **[exelban/stats](https://github.com/exelban/stats)** by **Serhiy Mytrovtsiy**, the iconic open-source macOS menu bar system monitor.
> If you find this useful, **please head over and star the original repository: [https://github.com/exelban/stats](https://github.com/exelban/stats)**!

![Stats for MacBook M-Series on Omarchy](preview.png)

A native system monitor built specifically for **Apple Silicon MacBooks** running **Omarchy** on **Arch Linux ARM**.

> **Hardware support note:** Developed and live-verified on **MacBook Pro 13-inch (M1, 2020)** first. Other Apple Silicon models (M1 Air/Pro/Max, M2, M3, M4) are supported via dynamic sysfs/SMC discovery but are **yet to be tested** — hardware reports and PRs are welcome!

- **Native Rust + GPUI + Quickshell** — zero macOS/Swift/Xcode code on `dev` (the original upstream Swift history remains untouched on `master`). Built as a shared Rust telemetry engine (`stats-core`), a lightweight streaming CLI (`stats-probe`), a GPU-accelerated **GPUI** Wayland desktop dashboard (`omarchy-stats`), and an **Omarchy Shell** bar plugin (`Quickshell` QML).
- **Direct Apple Silicon kernel telemetry** — reads `macsmc_hwmon`, `macsmc-battery`, `macsmc-ac`, `tps6598x` USB-C PD, Apple AGX `agx_stats` + `gpu_memory` + DRM `fdinfo`, heterogeneous E-Core / P-Core `cpufreq` & `topology`, ZRAM, and PSI memory pressure with minimal CPU/battery overhead.
- **Note on authorship:** This rewrite was created using **Gemini 4 Neon** in **agy CLI**.

## Architecture

| Component | Path | Stack | Role |
|---|---|---|---|
| **Telemetry Engine** | `crates/stats-core` | Rust | Shared Apple Silicon / Omarchy collectors, rolling `HistoryAccumulator`, live hardware verifier, SMC fan/battery control, and Omarchy `colors.toml` theme loader |
| **Streaming Probe CLI** | `crates/stats-probe` | Rust | Single-process JSONL telemetry stream (`stats-probe --stream`), one-shot snapshots (`--once`), live hardware self-test (`--verify`), and SMC fan/battery controls |
| **Desktop Dashboard** | `crates/stats-app` (`omarchy-stats`) | Rust + **GPUI** | GPU-accelerated native Wayland/Vulkan dashboard with live Omarchy theming, vector sparklines, and keyboard-first navigation |
| **Fan Privilege Helper** | `crates/stats-fan-helper` | Rust (`std`-only) | Narrow root-owned helper validating `macsmc_hwmon` fan index (`1..=8`) and kernel `[min, max]` RPM bounds at the privilege boundary |
| **Omarchy Bar Plugin** | `manifest.json`, `Panel.qml`, `components/` | Quickshell QML | Modular `exelban/stats`-style live bar pills and tabbed popup cards for `omarchy-shell` |

## Covered Modules

1. **CPU (Apple Silicon E-Core & P-Core Aware)** — Total / User / System / IOWait %, heterogeneous E-Core & P-Core clusters (live MHz, min/max MHz, governor), per-core live utilization bars, load average (1/5/15m), uptime, top CPU processes.
2. **GPU (Apple AGX Native)** — Live utilization % from `agx_stats` `busy_ns` deltas, requested frequency MHz, P-state, live GPU power (W), GPU die temperature (`temperature_raw / (temperature_scale * 64)`), jobs/s, unified VRAM usage (`gpu_memory`), and per-process GPU clients via `/proc/*/fdinfo/*` (`drm-driver: aurora`/`asahi`).
3. **Unified Memory, ZRAM & PSI** — Used / Available / Cached / Buffers / Active / Inactive / Unevictable, Swap, ZRAM original vs. compressed ratio (`/sys/block/zram0/mm_stat`), Linux PSI memory pressure (`/proc/pressure/memory`), top memory processes.
4. **Apple NVMe Disk** — Live Read/Write MB/s & IOPS (`/proc/diskstats`), NVMe Composite & Apple SMC NAND Flash temperatures, physical block device models, mounted volume usage, and top Disk I/O processes (`/proc/<pid>/io`).
5. **Network & Wi-Fi PHY** — Active interface auto-detection, live RX/TX speeds & session totals, zero-fork local IPv4/IPv6 (`getifaddrs`), default gateway, TCP/UDP socket counts, Wi-Fi SSID, signal dBm, link quality %, frequency MHz, RX/TX PHY bitrates, and optional background connectivity check (defaulting to **HTTP** via `https://captive.apple.com` with ICMP `1.1.1.1` fallback, matching upstream `exelban/stats` #3791).
6. **Battery & SMC Accumulator** — Live charge %, status, wear health % (`charge_full / charge_full_design`), cycle count, voltage/current/wattage, energy (Wh) & charge (mAh), hardware SMC coulomb counter (`charge_counter`), time remaining, AC adapter live wattage & negotiated power limit, SMC charge control (`80%` / `100%` via `omarchy-battery-charge-limit`), and per-port USB-C PD (`tps6598x`) state.
7. **Apple SMC Sensors & Fans** — Dynamic `macsmc_hwmon` + `nvme` + AGX discovery: all Temperatures, Power Rails (Total System, AC Input, 3.8V Rail, Heatpipe, GPU), Voltages, Currents, live sensor search/category filtering, pinning favorite sensors to Overview, and Fans (RPM / min / target / max + manual fan presets `Auto` / `25%` / `50%` / `80%` / `Max` when unlocked by the DeviceTree).
8. **Bluetooth & HID Peripherals** — Connected BlueZ devices and HID `/sys/class/power_supply` peripheral battery levels.
9. **Multi-Timezone World Clock** — Local clock + ISO week + world timezones (automatically inherits cities from `~/.config/omarchy/shell.json` `omarchy.elsewhen` when configured).
10. **Persistent 24h History & Multi-Series Charts** — Ring-buffered live stream plus 1-minute bucketed persistent history (`~/.local/state/omarchy-stats/history.jsonl`, 24h retention) with selectable `Live | 1h | 6h | 12h | 24h` ranges, smooth multi-series overlays (E-Core vs P-Core, RX vs TX, Disk R vs W, System vs GPU vs Battery power), axis labels, and hover crosshair readouts.
11. **Threshold Notifications** — Optional Omarchy desktop threshold alerts (CPU, GPU, RAM, Temperature, Low Battery) with streak hysteresis and the global **"Keep notifications after recovery"** option (matching upstream `exelban/stats` #3816).

## External Dependencies

- **Runtime (Omarchy bar plugin):** Omarchy Shell (`omarchy-shell` / Quickshell) and `stats-probe` (built locally by `./setup` or installed from GitHub Releases / `packaging/PKGBUILD`). Optional: `iw` (Wi-Fi PHY bitrate/SSID details), `bluetoothctl` (connected Bluetooth devices), `omarchy-battery-charge-limit` (built into Omarchy for 80%/100% charge threshold), and `polkit` (`pkexec`) only if you interactively click a fan preset or battery charge limit button.
- **Build-time (when building from source via `./setup` or `makepkg`):** Rust toolchain (`cargo` / `rustc`), `pkgconf`, `wayland`, `libxkbcommon`, `libxcb`, `fontconfig`, `freetype2`, and `vulkan-headers` / `vulkan-icd-loader` (for the GPUI Wayland/Vulkan desktop dashboard).

## Installation

### Option 1: Omarchy Plugin + Local Build (Recommended)

Add the Omarchy shell plugin, build/install `stats-probe` and the `omarchy-stats` GPUI dashboard (Omarchy does not run plugin setup hooks automatically on `plugin add`):

```bash
omarchy plugin add https://github.com/sh1neiNouzen86/stats --enable \
  && ~/.config/omarchy/plugins/io.github.sh1neinouzen86.stats/setup
```

*(Optional)* Enable privileged Apple SMC manual fan control by installing the root-owned narrow helper and Polkit policy:

```bash
sudo install -Dm755 ~/.config/omarchy/plugins/io.github.sh1neinouzen86.stats/target/release/omarchy-stats-fan-helper /usr/lib/omarchy-stats/omarchy-stats-fan-helper
sudo install -Dm644 ~/.config/omarchy/plugins/io.github.sh1neinouzen86.stats/share/io.github.sh1neinouzen86.stats.fan.policy /usr/share/polkit-1/actions/io.github.sh1neinouzen86.stats.fan.policy
```

*(Optional)* Place or move Stats to a specific Omarchy bar section (skip if `--enable` already placed it where you want):

```bash
omarchy bar put io.github.sh1neinouzen86.stats --section right
```

### Option 2: Prebuilt Release Tarball (GitHub Releases)

Download the `aarch64-unknown-linux-gnu` release archive (Apple Silicon / Omarchy) from [GitHub Releases](https://github.com/sh1neiNouzen86/stats/releases), verify `SHA256SUMS`, and install the binaries into `~/.local/bin`:

```bash
tar -xzf omarchy-stats-*-aarch64-unknown-linux-gnu.tar.gz
install -Dm755 stats-probe ~/.local/bin/stats-probe
install -Dm755 omarchy-stats ~/.local/bin/omarchy-stats
install -Dm644 share/omarchy-stats.desktop ~/.local/share/applications/omarchy-stats.desktop
install -Dm644 share/omarchy-stats.svg ~/.local/share/icons/hicolor/scalable/apps/omarchy-stats.svg
```

*(Optional)* Install the root-owned narrow fan control helper and Polkit policy from the extracted tarball:

```bash
sudo install -Dm755 omarchy-stats-fan-helper /usr/lib/omarchy-stats/omarchy-stats-fan-helper
sudo install -Dm644 share/io.github.sh1neinouzen86.stats.fan.policy /usr/share/polkit-1/actions/io.github.sh1neinouzen86.stats.fan.policy
```

### Option 3: Arch / Omarchy Package (`PKGBUILD`)

A ready-to-build Arch `PKGBUILD` is included in [`packaging/PKGBUILD`](packaging/PKGBUILD). It builds directly from your verified local repository checkout (`git archive HEAD` + `cargo build --frozen`, with no unverified remote download or `SKIP` checksum) and also installs the root-owned narrow fan control helper (`/usr/lib/omarchy-stats/omarchy-stats-fan-helper`) and its Polkit policy:

```bash
cd packaging
makepkg -si
```

## Removal / Uninstall

1. Remove the widget from the Omarchy bar and uninstall the plugin:

```bash
omarchy bar remove io.github.sh1neinouzen86.stats || true
omarchy plugin remove io.github.sh1neinouzen86.stats
```

2. *(If installed via `./setup` or tarball)* Remove the locally installed binaries, desktop entry, and icon:

```bash
rm -f ~/.local/bin/stats-probe \
      ~/.local/bin/omarchy-stats \
      ~/.local/share/applications/omarchy-stats.desktop \
      ~/.local/share/icons/hicolor/scalable/apps/omarchy-stats.svg
```

*(If you also installed the optional root-owned fan control helper manually)*:

```bash
sudo rm -f /usr/lib/omarchy-stats/omarchy-stats-fan-helper \
           /usr/share/polkit-1/actions/io.github.sh1neinouzen86.stats.fan.policy
sudo rmdir --ignore-fail-on-non-empty /usr/lib/omarchy-stats 2>/dev/null || true
```

If installed via `makepkg -si`, remove the package with `sudo pacman -Rns omarchy-stats`.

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
> 1. `macsmc-hwmon` exposes writable `fan<N>_target` (`0644`, where `0` = SMC auto and positive RPM = manual target) only when the booted DeviceTree node `/soc/smc@.../hwmon/fan-F0Ac` includes the boolean property `apple,fan-manual-control;`. On stock `linux-aurora` DTBs where `apple,fan-manual-control` is omitted, `fan1_target` is read-only (`0444`), and both `omarchy-stats` and `stats-probe` report the exact kernel lock state clearly.
> 2. When unlocked in the DTB, elevated writes require the root-owned narrow helper `/usr/lib/omarchy-stats/omarchy-stats-fan-helper` and its Polkit policy (installed automatically by `packaging/PKGBUILD`, or via the optional `sudo install` commands under Installation). Once installed, the **Auto / 25% / 50% / 80% / Max** buttons in `omarchy-stats` and the bar popup work interactively via Polkit.

## Permissions & Security

- **Offline by default & zero telemetry:** Hardware metrics are read strictly locally from `/proc` and `/sys`. Outbound network requests occur **only** if you explicitly enable the optional Network Connectivity Check (HTTP `https://captive.apple.com` by default, or ICMP `1.1.1.1`) in the Network tab / Alerts settings or via `stats-probe --connectivity`.
- **Interactive elevation only via narrow root-owned helpers:** Monitoring runs strictly unprivileged. Privilege elevation (`pkexec`) is only invoked when you explicitly trigger a manual Apple SMC fan target or battery charge limit change:
  - **Fan control** invokes only the narrow, root-owned binary `/usr/lib/omarchy-stats/omarchy-stats-fan-helper` (`crates/stats-fan-helper`, installed by `packaging/PKGBUILD` or the optional `sudo install` step with `share/io.github.sh1neinouzen86.stats.fan.policy`). Unprivileged callers pass only `auto` or `<fan_index:1-8> <rpm>` pairs—never a file path or arbitrary payload. The helper itself locates `macsmc_hwmon` under `/sys/devices/`, rejects symlinks, enforces `rpm == 0` (SMC auto) or kernel-reported `[fan<N>_min, fan<N>_max]` bounds at the privilege boundary, rolls back earlier fans on partial multi-fan failure, and never elevates a general-purpose file writer such as `tee`. The Polkit policy permits active local desktop sessions (`allow_active: yes`) while requiring admin authentication for remote/inactive sessions (`auth_admin`).
  - **Battery charge limit** invokes only Omarchy's own root-owned `/usr/bin/omarchy-battery-charge-limit` with `80` or `100`.
- **Does not touch user config without consent:** `./setup` only installs binaries and desktop assets into `$PREFIX` (`~/.local` by default).

## GPUI Dashboard Shortcuts (`omarchy-stats`)

| Key | Action |
|---|---|
| `0` – `9` | Jump to Overview (`0`) or any module (`1` CPU … `9` Clock) |
| `Tab` / `Shift+Tab` or `J` / `K` | Next / previous module |
| `/` | Filter sensors live (opens Sensors tab search) |
| `,` | Open Alerts & Network Connectivity settings |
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

## Upstream Parity

- Synced with upstream [`exelban/stats`](https://github.com/exelban/stats) feature updates through `v3.1.5+` (`9b0796cf`): persistent selectable history ranges (`Live | 1h | 6h | 12h | 24h`), HTTP-default network connectivity check, unused translation cleanup, and global "Keep notifications after recovery" option.

## Credits & License

- **Original project:** [exelban/stats](https://github.com/exelban/stats) by **Serhiy Mytrovtsiy** — if you like this Linux/Omarchy port, **please star [exelban/stats](https://github.com/exelban/stats)!**
- **License:** MIT — see [LICENSE](LICENSE).
