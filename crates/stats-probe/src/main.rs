use std::io::{self, Write};
use std::thread;
use std::time::Duration;

use stats_core::{CollectorEngine, run_live_verification, schema::TelemetrySnapshot};

enum Mode {
    Once,
    Stream,
    Verify { samples: usize, interval_ms: u64 },
}

struct Config {
    mode: Mode,
    pretty: bool,
    interval_ms: u64,
    warmup_ms: u64,
}

fn parse_args() -> Result<Option<Config>, String> {
    let mut cfg = Config {
        mode: Mode::Once,
        pretty: false,
        interval_ms: 1500,
        warmup_ms: 150,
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
                    "stats-probe — Apple Silicon / Asahi Linux hardware telemetry collector\n\n\
                     USAGE:\n  \
                       stats-probe [OPTIONS]\n\n\
                     OPTIONS:\n  \
                       --once, -1             Emit a single JSON snapshot and exit (default)\n  \
                       --stream, -s           Continuously stream JSONL snapshots to stdout\n  \
                       --verify               Run live multi-sample hardware & accumulator verification\n  \
                       --interval-ms, -i MS   Sampling interval in ms for --stream (default: 1500)\n  \
                       --warmup-ms MS         Initial delta warmup in ms (default: 150)\n  \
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
            let _ = engine.sample();
            if cfg.warmup_ms > 0 {
                thread::sleep(Duration::from_millis(cfg.warmup_ms));
            }
            let interval = Duration::from_millis(cfg.interval_ms);
            loop {
                let snap = engine.sample();
                if let Err(e) = emit_snapshot(&snap, cfg.pretty) {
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
