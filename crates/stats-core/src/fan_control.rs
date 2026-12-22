use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::schema::FanControlStatus;
use crate::system::read_trimmed;

const TRUSTED_FAN_HELPER_PATH: &str = "/usr/lib/omarchy-stats/omarchy-stats-fan-helper";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanPreset {
    Auto,
    Percent(u8),
    Max,
    Rpm(u32),
}

impl FanPreset {
    pub fn parse(input: &str) -> Result<Self, String> {
        let s = input.trim().to_ascii_lowercase();
        match s.as_str() {
            "auto" | "0" | "default" => Ok(Self::Auto),
            "max" | "full" | "100" | "100%" => Ok(Self::Max),
            _ => {
                if let Some(rpm_str) = s.strip_suffix("rpm") {
                    let rpm: u32 = rpm_str
                        .trim()
                        .parse()
                        .map_err(|_| format!("invalid RPM value: {input}"))?;
                    return Ok(if rpm == 0 { Self::Auto } else { Self::Rpm(rpm) });
                }
                let pct_str = s.strip_suffix('%').unwrap_or(&s);
                let pct: u8 = pct_str.trim().parse().map_err(|_| {
                    format!("invalid fan preset '{input}' (use auto, 25, 50, 80, max, or <N>rpm)")
                })?;
                if pct == 0 {
                    Ok(Self::Auto)
                } else if pct >= 100 {
                    Ok(Self::Max)
                } else {
                    Ok(Self::Percent(pct))
                }
            }
        }
    }

    pub fn target_rpm(self, min_rpm: u32, max_rpm: u32) -> u32 {
        match self {
            Self::Auto => 0,
            Self::Max => max_rpm,
            Self::Percent(pct) => {
                let p = pct.clamp(1, 100) as f64 / 100.0;
                let span = max_rpm.saturating_sub(min_rpm) as f64;
                (min_rpm as f64 + span * p).round() as u32
            }
            Self::Rpm(rpm) => rpm.clamp(min_rpm, max_rpm),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Auto => "Auto (SMC)".to_string(),
            Self::Max => "Max (100%)".to_string(),
            Self::Percent(p) => format!("{p}%"),
            Self::Rpm(r) => format!("{r} RPM"),
        }
    }
}

#[derive(Debug, Clone)]
struct FanNode {
    index: u8,
    name: String,
    target_path: PathBuf,
    prior_rpm: u32,
    min_rpm: u32,
    max_rpm: u32,
    mode: u32,
}

fn find_macsmc_fan_nodes() -> Vec<FanNode> {
    let mut nodes = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return nodes;
    };
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();

    for dir in dirs {
        let source = read_trimmed(&format!("{}/name", dir.display())).unwrap_or_default();
        if source != "macsmc_hwmon" {
            continue;
        }
        let Ok(files) = fs::read_dir(&dir) else {
            continue;
        };
        let mut target_files: Vec<String> = files
            .flatten()
            .filter_map(|e| {
                let s = e.file_name().to_string_lossy().into_owned();
                if s.starts_with("fan") && s.ends_with("_target") {
                    Some(s)
                } else {
                    None
                }
            })
            .collect();
        target_files.sort();

        for fname in target_files {
            let prefix = fname.trim_end_matches("_target");
            let Some(index) = prefix
                .strip_prefix("fan")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|&n| (1..=8).contains(&n))
            else {
                continue;
            };
            let target_path = dir.join(&fname);
            let mode = fs::metadata(&target_path)
                .map(|m| m.mode() & 0o777)
                .unwrap_or(0);
            let prior_rpm = read_u32(&dir, &fname).unwrap_or(0);
            let min_rpm = read_u32(&dir, &format!("{prefix}_min")).unwrap_or(1200);
            let max_rpm = read_u32(&dir, &format!("{prefix}_max")).unwrap_or(6000);
            let name = read_trimmed(&format!("{}/{}_label", dir.display(), prefix))
                .unwrap_or_else(|| prefix.to_string());
            nodes.push(FanNode {
                index,
                name,
                target_path,
                prior_rpm,
                min_rpm,
                max_rpm,
                mode,
            });
        }
    }
    nodes
}

fn is_trusted_root_binary(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    if meta.uid() != 0 || (meta.mode() & 0o022) != 0 || (meta.mode() & 0o111) == 0 {
        return false;
    }
    for ancestor in path.ancestors().skip(1) {
        let Ok(ameta) = fs::symlink_metadata(ancestor) else {
            return false;
        };
        if !ameta.file_type().is_dir() || ameta.uid() != 0 || (ameta.mode() & 0o022) != 0 {
            return false;
        }
    }
    true
}

fn find_trusted_fan_helper() -> Option<PathBuf> {
    let p = Path::new(TRUSTED_FAN_HELPER_PATH);
    if is_trusted_root_binary(p) {
        Some(p.to_path_buf())
    } else {
        None
    }
}

pub fn probe_fan_control_status() -> FanControlStatus {
    let nodes = find_macsmc_fan_nodes();
    if nodes.is_empty() {
        return FanControlStatus {
            supported: false,
            writable: false,
            dt_manual_enabled: false,
            reason: "No Apple SMC fans detected (fanless MacBook)".to_string(),
        };
    }

    let dt_manual_enabled = dt_has_fan_manual_control();
    let any_writable_mode = nodes.iter().any(|n| (n.mode & 0o222) != 0);
    let direct_user_writable = nodes.iter().all(|n| {
        fs::OpenOptions::new()
            .write(true)
            .open(&n.target_path)
            .is_ok()
    });
    let has_helper = find_trusted_fan_helper().is_some();

    if !any_writable_mode {
        FanControlStatus {
            supported: false,
            writable: false,
            dt_manual_enabled,
            reason: format!(
                "Read-only in kernel (mode {:04o}) — booted DTB lacks apple,fan-manual-control",
                nodes[0].mode
            ),
        }
    } else if direct_user_writable {
        FanControlStatus {
            supported: true,
            writable: true,
            dt_manual_enabled: true,
            reason: "Unlocked (direct sysfs fan control ready)".to_string(),
        }
    } else if has_helper {
        FanControlStatus {
            supported: true,
            writable: false,
            dt_manual_enabled: true,
            reason: "Unlocked in kernel (uses narrow pkexec omarchy-stats-fan-helper)".to_string(),
        }
    } else {
        FanControlStatus {
            supported: true,
            writable: false,
            dt_manual_enabled: true,
            reason: "Unlocked in kernel (install root-owned /usr/lib/omarchy-stats/omarchy-stats-fan-helper to elevate)".to_string(),
        }
    }
}

fn fmt_state(rpm: u32) -> String {
    if rpm == 0 {
        "auto (0)".to_string()
    } else {
        format!("manual ({rpm} RPM)")
    }
}

fn apply_direct_with_recovery<F>(
    nodes: &[FanNode],
    preset: FanPreset,
    mut writer: F,
) -> Result<String, String>
where
    F: FnMut(&Path, u32) -> Result<(), String>,
{
    if preset == FanPreset::Auto {
        // Recovery action: attempt to restore automatic control on every fan independently.
        let mut states = Vec::with_capacity(nodes.len());
        let mut had_error = false;
        for node in nodes {
            match writer(&node.target_path, 0) {
                Ok(()) => states.push(format!("{}: Auto (SMC)", node.name)),
                Err(e) => {
                    had_error = true;
                    states.push(format!(
                        "{}: failed to restore auto ({e}; remains {})",
                        node.name,
                        fmt_state(node.prior_rpm)
                    ));
                }
            }
        }
        return if had_error {
            Err(format!(
                "Partial restore to automatic control — resulting state: {}",
                states.join("; ")
            ))
        } else {
            Ok(states.join(", "))
        };
    }

    let targets: Vec<u32> = nodes
        .iter()
        .map(|n| preset.target_rpm(n.min_rpm, n.max_rpm))
        .collect();

    let mut succeeded: Vec<usize> = Vec::new();
    let mut failure: Option<(usize, String)> = None;

    for (i, node) in nodes.iter().enumerate() {
        match writer(&node.target_path, targets[i]) {
            Ok(()) => succeeded.push(i),
            Err(e) => {
                failure = Some((i, e));
                break;
            }
        }
    }

    let Some((failed_pos, fail_err)) = failure else {
        let applied: Vec<String> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{}: {} RPM ({})", n.name, targets[i], preset.label()))
            .collect();
        return Ok(applied.join(", "));
    };

    // Roll back any earlier fan written before the failure.
    let mut rollback_notes: Vec<(usize, String)> = Vec::new();
    for &idx in succeeded.iter().rev() {
        let node = &nodes[idx];
        match writer(&node.target_path, node.prior_rpm) {
            Ok(()) => {
                rollback_notes.push((idx, format!("rolled back to {}", fmt_state(node.prior_rpm))))
            }
            Err(rb_err) => {
                if node.prior_rpm != 0 && writer(&node.target_path, 0).is_ok() {
                    rollback_notes.push((
                        idx,
                        "prior target restore failed; restored to auto (0)".to_string(),
                    ));
                } else {
                    rollback_notes.push((
                        idx,
                        format!(
                            "REMAINS IN {} (rollback failed: {rb_err})",
                            fmt_state(targets[idx])
                        ),
                    ));
                }
            }
        }
    }

    let mut summary = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        if i == failed_pos {
            summary.push(format!(
                "{}: write failed ({fail_err}); unchanged at {}",
                node.name,
                fmt_state(node.prior_rpm)
            ));
        } else if let Some((_, note)) = rollback_notes.iter().find(|(k, _)| *k == i) {
            summary.push(format!("{}: {note}", node.name));
        } else {
            summary.push(format!(
                "{}: untouched at {}",
                node.name,
                fmt_state(node.prior_rpm)
            ));
        }
    }

    Err(format!(
        "Preset {} aborted — resulting state: {}. Run `stats-probe --fan auto` to restore automatic control on all fans.",
        preset.label(),
        summary.join("; ")
    ))
}

/// Applies a fan preset across all Apple SMC fans using the `macsmc_hwmon` kernel ABI:
/// writing `0` to `fan<N>_target` restores SMC automatic mode (`macsmc_hwmon_fan_auto`);
/// writing a positive RPM switches to manual mode (`macsmc_hwmon_fan_manual`) at that target RPM.
///
/// Multi-fan presets are applied as a single batch (either directly when all targets are writable,
/// or in one invocation of the narrow root-owned `omarchy-stats-fan-helper`). Any partial failure
/// rolls back earlier fans and reports the resulting state of every fan.
pub fn apply_fan_preset(preset: FanPreset) -> Result<String, String> {
    let nodes = find_macsmc_fan_nodes();
    if nodes.is_empty() {
        return Err("No Apple SMC fans detected on this machine.".to_string());
    }

    let status = probe_fan_control_status();
    if !status.supported {
        return Err(format!(
            "Cannot set fan to {}: {}. Add `apple,fan-manual-control;` to the SMC fan node in your DeviceTree and rebuild m1n1.",
            preset.label(),
            status.reason
        ));
    }

    if status.writable {
        return apply_direct_with_recovery(&nodes, preset, |path, rpm| {
            fs::write(path, format!("{rpm}\n"))
                .map_err(|e| format!("write {} failed: {e}", path.display()))
        });
    }

    // Privileged path: execute one batch invocation of the narrow root-owned helper so
    // pre-validation, rollback, and per-fan state reporting happen atomically at the boundary.
    if preset == FanPreset::Auto {
        invoke_fan_helper(&["auto".to_string()])?;
        let applied: Vec<String> = nodes
            .iter()
            .map(|n| format!("{}: Auto (SMC)", n.name))
            .collect();
        Ok(applied.join(", "))
    } else {
        let mut args = Vec::with_capacity(nodes.len() * 2);
        let mut applied = Vec::with_capacity(nodes.len());
        for node in &nodes {
            let rpm = preset.target_rpm(node.min_rpm, node.max_rpm);
            args.push(node.index.to_string());
            args.push(rpm.to_string());
            applied.push(format!("{}: {} RPM ({})", node.name, rpm, preset.label()));
        }
        invoke_fan_helper(&args)?;
        Ok(applied.join(", "))
    }
}

/// Applies Apple SMC battery charge limit (80% or 100%) via Omarchy's official helper.
pub fn apply_battery_charge_limit(limit: u8) -> Result<String, String> {
    if limit != 80 && limit != 100 {
        return Err("Apple SMC charge limit supports 80 or 100.".to_string());
    }
    let helper = Path::new("/usr/bin/omarchy-battery-charge-limit");
    if !is_trusted_root_binary(helper) {
        return Err(
            "omarchy-battery-charge-limit not installed as a root-owned binary.".to_string(),
        );
    }

    let is_root = unsafe { libc::geteuid() } == 0;
    let output = if is_root {
        Command::new(helper).arg(limit.to_string()).output()
    } else {
        Command::new("pkexec")
            .arg(helper)
            .arg(limit.to_string())
            .output()
    }
    .map_err(|e| format!("failed to invoke charge limit helper: {e}"))?;

    if output.status.success() {
        Ok(format!("Battery charge limit set to {limit}%"))
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("charge limit command exited with {}", output.status)
        } else {
            stderr
        })
    }
}

fn invoke_fan_helper(args: &[String]) -> Result<(), String> {
    let helper = find_trusted_fan_helper().ok_or_else(|| {
        "Privileged fan control requires the root-owned helper at /usr/lib/omarchy-stats/omarchy-stats-fan-helper (install via packaging/PKGBUILD or see README.md).".to_string()
    })?;

    let is_root = unsafe { libc::geteuid() } == 0;
    let output = if is_root {
        Command::new(&helper).args(args).output()
    } else {
        Command::new("pkexec").arg(&helper).args(args).output()
    }
    .map_err(|e| format!("failed to invoke {}: {e}", helper.display()))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("{} exited with {}", helper.display(), output.status)
        } else {
            stderr
        })
    }
}

fn dt_has_fan_manual_control() -> bool {
    let Ok(entries) = fs::read_dir("/proc/device-tree/soc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("smc@") {
            continue;
        }
        let hwmon = entry.path().join("hwmon");
        let Ok(children) = fs::read_dir(&hwmon) else {
            continue;
        };
        for child in children.flatten() {
            let cname = child.file_name().to_string_lossy().into_owned();
            if cname.starts_with("fan-") && child.path().join("apple,fan-manual-control").exists() {
                return true;
            }
        }
    }
    false
}

fn read_u32(dir: &Path, file: &str) -> Option<u32> {
    fs::read_to_string(dir.join(file))
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_mock_fans() -> Vec<FanNode> {
        vec![
            FanNode {
                index: 1,
                name: "Left Fan".to_string(),
                target_path: PathBuf::from("/mock/fan1_target"),
                prior_rpm: 0,
                min_rpm: 1200,
                max_rpm: 6000,
                mode: 0o644,
            },
            FanNode {
                index: 2,
                name: "Right Fan".to_string(),
                target_path: PathBuf::from("/mock/fan2_target"),
                prior_rpm: 0,
                min_rpm: 1200,
                max_rpm: 6000,
                mode: 0o644,
            },
        ]
    }

    #[test]
    fn preset_parsing_and_rpm_math() {
        assert_eq!(FanPreset::parse("auto").unwrap(), FanPreset::Auto);
        assert_eq!(FanPreset::parse("25%").unwrap(), FanPreset::Percent(25));
        assert_eq!(FanPreset::parse("50").unwrap(), FanPreset::Percent(50));
        assert_eq!(FanPreset::parse("80%").unwrap(), FanPreset::Percent(80));
        assert_eq!(FanPreset::parse("max").unwrap(), FanPreset::Max);
        assert_eq!(FanPreset::parse("full").unwrap(), FanPreset::Max);
        assert_eq!(FanPreset::parse("4500rpm").unwrap(), FanPreset::Rpm(4500));

        // M1 13" MBP range: 1199..7199
        assert_eq!(FanPreset::Auto.target_rpm(1199, 7199), 0);
        assert_eq!(FanPreset::Percent(25).target_rpm(1199, 7199), 2699);
        assert_eq!(FanPreset::Percent(50).target_rpm(1199, 7199), 4199);
        assert_eq!(FanPreset::Percent(80).target_rpm(1199, 7199), 5999);
        assert_eq!(FanPreset::Max.target_rpm(1199, 7199), 7199);
    }

    #[test]
    fn rejects_non_root_or_missing_helper_paths() {
        let tmp =
            std::env::temp_dir().join(format!("stats-untrusted-helper-{}", std::process::id()));
        let _ = fs::write(&tmp, b"#!/bin/sh\n");
        if unsafe { libc::geteuid() } != 0 {
            assert!(!is_trusted_root_binary(&tmp));
        }
        let _ = fs::remove_file(&tmp);
        assert!(!is_trusted_root_binary(Path::new(
            "/nonexistent/omarchy-stats-fan-helper"
        )));
    }

    #[test]
    fn multi_fan_partial_failure_rolls_back_and_reports_every_fan() {
        let fans = two_mock_fans();
        let mut writes = Vec::new();
        let err = apply_direct_with_recovery(&fans, FanPreset::Percent(80), |path, rpm| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            writes.push((name.clone(), rpm));
            if name == "fan2_target" {
                Err("EIO".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap_err();

        assert_eq!(
            writes,
            vec![
                ("fan1_target".to_string(), 5040),
                ("fan2_target".to_string(), 5040),
                ("fan1_target".to_string(), 0),
            ]
        );
        assert!(err.contains("Left Fan: rolled back to auto (0)"));
        assert!(err.contains("Right Fan: write failed (EIO); unchanged at auto (0)"));
        assert!(err.contains("stats-probe --fan auto"));
    }

    #[test]
    fn multi_fan_rollback_failure_reports_manual_fan_and_auto_restores_all() {
        let fans = two_mock_fans();
        let mut fan1_calls = 0;
        let err = apply_direct_with_recovery(&fans, FanPreset::Max, |path, _| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == "fan1_target" {
                fan1_calls += 1;
                if fan1_calls == 1 {
                    Ok(())
                } else {
                    Err("rollback EIO".to_string())
                }
            } else {
                Err("EIO".to_string())
            }
        })
        .unwrap_err();
        assert!(err.contains("Left Fan: REMAINS IN manual (6000 RPM)"));
        assert!(err.contains("Right Fan: write failed (EIO)"));
        assert!(err.contains("stats-probe --fan auto"));

        // Auto recovery tries every fan even when fan1 fails
        let mut auto_calls = Vec::new();
        let auto_err = apply_direct_with_recovery(&fans, FanPreset::Auto, |path, rpm| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            auto_calls.push((name.clone(), rpm));
            if name == "fan1_target" {
                Err("busy".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(
            auto_calls,
            vec![
                ("fan1_target".to_string(), 0),
                ("fan2_target".to_string(), 0)
            ]
        );
        assert!(auto_err.contains("Left Fan: failed to restore auto"));
        assert!(auto_err.contains("Right Fan: Auto (SMC)"));
    }
}
