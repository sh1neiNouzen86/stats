use std::io::{self, Write};
use std::thread;
use std::time::Duration;

use stats_core::accumulator::PersistentHistory;
use stats_core::config::{AppConfig, ConnectivityMode};
use stats_core::fan_control::{
    FanPreset, apply_battery_charge_limit, apply_fan_preset, probe_fan_control_status,
};
use stats_core::{CollectorEngine, run_live_verification, schema::TelemetrySnapshot};

enum Mode {
    Once,
    Stream,
    Verify { samples: usize, interval_ms: u64 },
    FanStatus,
    FanSet(FanPreset),
    ChargeLimit(u8),
}

struct Config {
    mode: Mode,
    pretty: bool,
    interval_ms: u64,
    warmup_ms: u64,
    record_history: bool,
    connectivity: Option<bool>,
    connectivity_mode: Option<ConnectivityMode>,
}

fn parse_args() -> Result<Option<Config>, String> {
    let mut cfg = Config {
        mode: Mode::Once,
        pretty: false,
        interval_ms: 1500,
        warmup_ms: 150,
        record_history: true,
        connectivity: None,
        connectivity_mode: None,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stream" | "-s" => cfg.mode = Mode::Stream,
            "--once" | "-1" => cfg.mode = Mode::Once,
            "--verify" => {
                cfg.mode = Mode::Verify {
                    samples: 4,
                    interval_ms: 400,
                };
            }
            "--fan-status" => cfg.mode = Mode::FanStatus,
            "--fan" => {
                let val = args.next().ok_or_else(|| {
                    "--fan requires a preset (auto, 25, 50, 80, max, or <N>rpm)".to_string()
                })?;
                cfg.mode = Mode::FanSet(FanPreset::parse(&val)?);
            }
            "--charge-limit" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--charge-limit requires 80 or 100".to_string())?;
                let limit: u8 = val
                    .parse()
                    .map_err(|_| format!("invalid --charge-limit: {val}"))?;
                cfg.mode = Mode::ChargeLimit(limit);
            }
            "--no-history" => cfg.record_history = false,
            "--connectivity" => cfg.connectivity = Some(true),
            "--no-connectivity" => cfg.connectivity = Some(false),
            "--connectivity-mode" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--connectivity-mode requires http or icmp".to_string())?;
                let mode = ConnectivityMode::parse(&val).ok_or_else(|| {
                    format!("invalid --connectivity-mode: {val} (expected http or icmp)")
                })?;
                cfg.connectivity_mode = Some(mode);
                cfg.connectivity = Some(true);
            }
            "--pretty" | "-p" => cfg.pretty = true,
            "--interval-ms" | "-i" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--interval-ms requires a value".to_string())?;
                let ms: u64 = val
                    .parse()
                    .map_err(|_| format!("invalid --interval-ms: {val}"))?;
                cfg.interval_ms = ms.clamp(200, 60_000);
            }
            "--warmup-ms" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--warmup-ms requires a value".to_string())?;
                let ms: u64 = val
                    .parse()
                    .map_err(|_| format!("invalid --warmup-ms: {val}"))?;
                cfg.warmup_ms = ms.clamp(0, 5_000);
            }
            "--version" | "-V" => {
                println!("stats-probe {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--help" | "-h" => {
                println!(
                    "stats-probe — Apple Silicon hardware telemetry & control for Omarchy\n\n\
                     USAGE:\n  \
                       stats-probe [OPTIONS]\n\n\
                     OPTIONS:\n  \
                       --once, -1             Emit a single JSON snapshot and exit (default)\n  \
                       --stream, -s           Continuously stream JSONL snapshots to stdout\n  \
                       --verify               Run live multi-sample hardware & accumulator verification\n  \
                       --fan-status           Inspect Apple SMC fan speed, RPM presets, and kernel lock state\n  \
                       --fan PRESET           Set SMC fan target: auto | 25 | 50 | 80 | max | <N>rpm\n  \
                       --charge-limit 80|100  Set Apple SMC battery charge threshold via omarchy-battery-charge-limit\n  \
                       --interval-ms, -i MS   Sampling interval in ms for --stream (default: 1500)\n  \
                       --warmup-ms MS         Initial delta warmup in ms (default: 150)\n  \
                       --no-history           Disable persisting minute buckets in --stream mode\n  \
                       --connectivity         Enable background network connectivity check (default HTTP)\n  \
                       --connectivity-mode M  Connectivity check mode: http (default) | icmp\n  \
                       --pretty, -p           Pretty-print JSON output\n  \
                       --version, -V          Print version\n  \
                       --help, -h             Print this help"
                );
                return Ok(None);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    Ok(Some(cfg))
}

fn emit_snapshot(snap: &TelemetrySnapshot, pretty: bool) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    if pretty {
        serde_json::to_writer_pretty(&mut stdout, snap)?;
    } else {
        serde_json::to_writer(&mut stdout, snap)?;
    }
    stdout.write_all(b"\n")?;
    stdout.flush()
}

fn main() {
    let cfg = match parse_args() {
        Ok(Some(c)) => c,
        Ok(None) => return,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };

    match cfg.mode {
        Mode::FanStatus => {
            let mut engine = CollectorEngine::new();
            let snap = engine.sample();
            let fc = probe_fan_control_status();
            println!(
                "Manual fan control: {} ({})",
                if fc.supported { "UNLOCKED" } else { "LOCKED" },
                fc.reason
            );
            for f in &snap.sensors.fans {
                println!(
                    "  {}: {} RPM (target {:?} | min {} | max {})",
                    f.name, f.rpm, f.target_rpm, f.min_rpm, f.max_rpm
                );
                println!(
                    "    Presets: 25%={} RPM | 50%={} RPM | 80%={} RPM | Max={} RPM",
                    FanPreset::Percent(25).target_rpm(f.min_rpm, f.max_rpm),
                    FanPreset::Percent(50).target_rpm(f.min_rpm, f.max_rpm),
                    FanPreset::Percent(80).target_rpm(f.min_rpm, f.max_rpm),
                    FanPreset::Max.target_rpm(f.min_rpm, f.max_rpm),
                );
            }
        }
        Mode::FanSet(preset) => match apply_fan_preset(preset) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        },
        Mode::ChargeLimit(limit) => match apply_battery_charge_limit(limit) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        },
        Mode::Verify {
            samples,
            interval_ms,
        } => {
            let report = run_live_verification(samples, interval_ms);
            println!("=== Omarchy Stats Live Hardware & Accumulator Verification ===");
            for item in &report.checks {
                println!("[{:4}] {:14} {}", item.status, item.module, item.detail);
            }
            if !report.passed() {
                std::process::exit(1);
            }
        }
        Mode::Stream => {
            let mut engine = CollectorEngine::new();
            let app_cfg = AppConfig::load();
            let mut conn_cfg = app_cfg.connectivity;
            if let Some(en) = cfg.connectivity {
                conn_cfg.enabled = en;
            }
            if let Some(m) = cfg.connectivity_mode {
                conn_cfg.mode = m;
            }
            engine.set_connectivity_config(conn_cfg);

            let mut history = if cfg.record_history {
                Some(PersistentHistory::open_default())
            } else {
                None
            };

            let _ = engine.sample();
            if cfg.warmup_ms > 0 {
                thread::sleep(Duration::from_millis(cfg.warmup_ms));
            }
            let interval = Duration::from_millis(cfg.interval_ms);
            loop {
                let snap = engine.sample();
                if let Some(ref mut hist) = history {
                    hist.record(&snap);
                }
                if let Err(e) = emit_snapshot(&snap, cfg.pretty) {
                    if let Some(ref mut hist) = history {
                        hist.flush();
                    }
                    if e.kind() == io::ErrorKind::BrokenPipe {
                        break;
                    }
                    eprintln!("write error: {e}");
                    std::process::exit(1);
                }
                thread::sleep(interval);
            }
        }
        Mode::Once => {
            let mut engine = CollectorEngine::new();
            if cfg.warmup_ms > 0 {
                let _ = engine.sample();
                thread::sleep(Duration::from_millis(cfg.warmup_ms));
            }
            let snap = engine.sample();
            if let Err(e) = emit_snapshot(&snap, cfg.pretty)
                && e.kind() != io::ErrorKind::BrokenPipe
            {
                eprintln!("write error: {e}");
                std::process::exit(1);
            }
        }
    }
}
