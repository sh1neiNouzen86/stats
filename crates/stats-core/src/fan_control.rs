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
                let pct: u8 = pct_str
                    .trim()
                    .parse()
                    .map_err(|_| format!("invalid fan preset '{input}' (use auto, 25, 50, 80, max, or <N>rpm)"))?;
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
        let Ok(files) = fs::read_dir(&dir) else { continue };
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
            let min_rpm = read_u32(&dir, &format!("{prefix}_min")).unwrap_or(1200);
            let max_rpm = read_u32(&dir, &format!("{prefix}_max")).unwrap_or(6000);
            let name = read_trimmed(&format!("{}/{}_label", dir.display(), prefix))
                .unwrap_or_else(|| prefix.to_string());
            nodes.push(FanNode {
                index,
                name,
                target_path,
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
    let direct_user_writable = nodes
        .iter()
        .all(|n| fs::OpenOptions::new().write(true).open(&n.target_path).is_ok());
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

/// Applies a fan preset across all Apple SMC fans using the `macsmc_hwmon` kernel ABI:
/// writing `0` to `fan<N>_target` restores SMC automatic mode (`macsmc_hwmon_fan_auto`);
/// writing a positive RPM switches to manual mode (`macsmc_hwmon_fan_manual`) at that target RPM.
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

    let mut applied = Vec::new();
    for node in &nodes {
        let rpm = preset.target_rpm(node.min_rpm, node.max_rpm);
        let payload = format!("{rpm}\n");

        // Try direct write first (works if running as root or with a udev rule),
        // otherwise elevate via the narrow, root-owned `omarchy-stats-fan-helper`
        // that validates fan index and kernel [min, max] bounds at the privilege boundary.
        let write_res = match fs::write(&node.target_path, &payload) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                write_via_helper(node.index, rpm)
            }
            Err(e) => Err(format!("write {} failed: {e}", node.target_path.display())),
        };

        write_res?;
        if rpm == 0 {
            applied.push(format!("{}: Auto (SMC)", node.name));
        } else {
            applied.push(format!("{}: {} RPM ({})", node.name, rpm, preset.label()));
        }
    }

    Ok(applied.join(", "))
}

/// Applies Apple SMC battery charge limit (80% or 100%) via Omarchy's official helper.
pub fn apply_battery_charge_limit(limit: u8) -> Result<String, String> {
    if limit != 80 && limit != 100 {
        return Err("Apple SMC charge limit supports 80 or 100.".to_string());
    }
    let helper = Path::new("/usr/bin/omarchy-battery-charge-limit");
    if !is_trusted_root_binary(helper) {
        return Err("omarchy-battery-charge-limit not installed as a root-owned binary.".to_string());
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

fn write_via_helper(fan_index: u8, rpm: u32) -> Result<(), String> {
    let helper = find_trusted_fan_helper().ok_or_else(|| {
        "Privileged fan control requires the root-owned helper at /usr/lib/omarchy-stats/omarchy-stats-fan-helper (install via packaging/PKGBUILD or see README.md).".to_string()
    })?;

    let is_root = unsafe { libc::geteuid() } == 0;
    let output = if is_root {
        Command::new(&helper)
            .arg(fan_index.to_string())
            .arg(rpm.to_string())
            .output()
    } else {
        Command::new("pkexec")
            .arg(&helper)
            .arg(fan_index.to_string())
            .arg(rpm.to_string())
            .output()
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
        let Ok(children) = fs::read_dir(&hwmon) else { continue };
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
        let tmp = std::env::temp_dir().join(format!("stats-untrusted-helper-{}", std::process::id()));
        let _ = fs::write(&tmp, b"#!/bin/sh\n");
        if unsafe { libc::geteuid() } != 0 {
            assert!(!is_trusted_root_binary(&tmp));
        }
        let _ = fs::remove_file(&tmp);
        assert!(!is_trusted_root_binary(Path::new("/nonexistent/omarchy-stats-fan-helper")));
    }
}
