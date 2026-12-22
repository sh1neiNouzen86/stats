use std::collections::HashSet;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MAX_FAN_INDEX: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FanWrite {
    fan_index: u8,
    rpm: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    /// Restore SMC automatic control (`0`) across all discovered `macsmc_hwmon` fans.
    AutoAll,
    /// Apply one or more validated `(fan_index, rpm)` writes atomically with rollback on partial failure.
    Set(Vec<FanWrite>),
}

fn parse_args<I>(mut args: I) -> Result<Request, String>
where
    I: Iterator<Item = String>,
{
    let _prog = args.next();
    let rest: Vec<String> = args.collect();
    if rest.is_empty() {
        return Err(
            "usage: omarchy-stats-fan-helper auto | <fan_index:1-8> <rpm:0|min..max> [...]"
                .to_string(),
        );
    }
    if rest.len() == 1 && rest[0] == "auto" {
        return Ok(Request::AutoAll);
    }
    if !rest.len().is_multiple_of(2) || rest.len() > (MAX_FAN_INDEX as usize) * 2 {
        return Err("expected 'auto' or 1..=8 <fan_index> <rpm> pairs".to_string());
    }

    let mut seen = HashSet::new();
    let mut writes = Vec::with_capacity(rest.len() / 2);
    let (pairs, _) = rest.as_chunks::<2>();
    for [fan_arg, rpm_arg] in pairs {
        if fan_arg.is_empty() || !fan_arg.bytes().all(|b| b.is_ascii_digit()) {
            return Err("fan index must be an unsigned integer between 1 and 8".to_string());
        }
        let fan_index: u8 = fan_arg
            .parse()
            .map_err(|_| "fan index out of range".to_string())?;
        if !(1..=MAX_FAN_INDEX).contains(&fan_index) {
            return Err(format!("fan index must be between 1 and {MAX_FAN_INDEX}"));
        }
        if !seen.insert(fan_index) {
            return Err(format!("duplicate fan index {fan_index}"));
        }

        if rpm_arg.is_empty() || !rpm_arg.bytes().all(|b| b.is_ascii_digit()) {
            return Err(
                "rpm must be an unsigned integer (0 for auto, or within [min, max])".to_string(),
            );
        }
        let rpm: u32 = rpm_arg
            .parse()
            .map_err(|_| "rpm value out of range".to_string())?;

        writes.push(FanWrite { fan_index, rpm });
    }

    Ok(Request::Set(writes))
}

fn validate_rpm_bounds(rpm: u32, min_rpm: u32, max_rpm: u32) -> Result<(), String> {
    if min_rpm == 0 || max_rpm < min_rpm {
        return Err(format!(
            "refusing to write: invalid kernel fan bounds min={min_rpm} max={max_rpm}"
        ));
    }
    if rpm == 0 || (rpm >= min_rpm && rpm <= max_rpm) {
        Ok(())
    } else {
        Err(format!(
            "requested RPM {rpm} is outside permitted range [{min_rpm}, {max_rpm}] (or 0 for auto)"
        ))
    }
}

fn read_u32_no_symlink(path: &Path) -> Result<u32, String> {
    let meta =
        fs::symlink_metadata(path).map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("{} is not a regular sysfs file", path.display()));
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    raw.trim()
        .parse::<u32>()
        .map_err(|e| format!("invalid numeric value in {}: {e}", path.display()))
}

fn write_target_file(target_path: &Path, rpm: u32) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(target_path)
        .map_err(|e| format!("cannot open {} for writing: {e}", target_path.display()))?;
    // Write in a single syscall: Linux sysfs parses each write() call independently.
    let payload = format!("{rpm}\n");
    file.write_all(payload.as_bytes())
        .map_err(|e| format!("cannot write {rpm} to {}: {e}", target_path.display()))
}

fn find_macsmc_hwmon_dir(
    hwmon_root: &Path,
    expected_prefix: Option<&Path>,
) -> Result<PathBuf, String> {
    let entries = fs::read_dir(hwmon_root)
        .map_err(|e| format!("cannot read {}: {e}", hwmon_root.display()))?;
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();

    for dir in dirs {
        let name_path = dir.join("name");
        let Ok(name) = fs::read_to_string(&name_path) else {
            continue;
        };
        if name.trim() != "macsmc_hwmon" {
            continue;
        }
        let canon = fs::canonicalize(&dir)
            .map_err(|e| format!("cannot canonicalize {}: {e}", dir.display()))?;
        if let Some(prefix) = expected_prefix
            && !canon.starts_with(prefix)
        {
            return Err(format!(
                "refusing hwmon path {} outside {}",
                canon.display(),
                prefix.display()
            ));
        }
        return Ok(canon);
    }
    Err("macsmc_hwmon device not found".to_string())
}

fn discover_fan_indices(hwmon_dir: &Path) -> Result<Vec<u8>, String> {
    let entries =
        fs::read_dir(hwmon_dir).map_err(|e| format!("cannot read {}: {e}", hwmon_dir.display()))?;
    let mut indices = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(idx) = name
            .strip_prefix("fan")
            .and_then(|s| s.strip_suffix("_target"))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|&n| (1..=MAX_FAN_INDEX).contains(&n))
        {
            indices.push(idx);
        }
    }
    indices.sort_unstable();
    indices.dedup();
    if indices.is_empty() {
        return Err("no macsmc_hwmon fan targets found".to_string());
    }
    Ok(indices)
}

#[derive(Debug, Clone)]
struct PreparedFan {
    fan_index: u8,
    target_path: PathBuf,
    prior_rpm: u32,
    requested_rpm: u32,
}

fn fmt_state(rpm: u32) -> String {
    if rpm == 0 {
        "auto (0)".to_string()
    } else {
        format!("manual ({rpm} RPM)")
    }
}

fn apply_in_hwmon(hwmon_dir: &Path, req: Request) -> Result<(), String> {
    match req {
        Request::AutoAll => {
            let indices = discover_fan_indices(hwmon_dir)?;
            let mut states = Vec::with_capacity(indices.len());
            let mut had_error = false;
            for idx in indices {
                let target_path = hwmon_dir.join(format!("fan{idx}_target"));
                let res = fs::symlink_metadata(&target_path)
                    .map_err(|e| format!("stat failed: {e}"))
                    .and_then(|m| {
                        if !m.file_type().is_file() {
                            Err("not a regular file".to_string())
                        } else if (m.mode() & 0o222) == 0 {
                            Err(format!("read-only (mode {:04o})", m.mode() & 0o777))
                        } else {
                            write_target_file(&target_path, 0)
                        }
                    });
                match res {
                    Ok(()) => states.push(format!("fan{idx}: restored to auto (0)")),
                    Err(e) => {
                        had_error = true;
                        let cur = read_u32_no_symlink(&target_path)
                            .map(fmt_state)
                            .unwrap_or_else(|_| "unknown".to_string());
                        states.push(format!("fan{idx}: failed ({e}; current={cur})"));
                    }
                }
            }
            if had_error {
                Err(format!(
                    "partial auto restore — resulting states: {}",
                    states.join("; ")
                ))
            } else {
                Ok(())
            }
        }
        Request::Set(writes) => {
            // Phase 1: Validate every fan target, kernel bounds, and snapshot prior state BEFORE writing anything.
            let mut prepared = Vec::with_capacity(writes.len());
            for w in writes {
                let target_path = hwmon_dir.join(format!("fan{}_target", w.fan_index));
                let meta = fs::symlink_metadata(&target_path)
                    .map_err(|e| format!("fan target {} not found: {e}", target_path.display()))?;
                if !meta.file_type().is_file() {
                    return Err(format!("{} is not a regular file", target_path.display()));
                }
                if (meta.mode() & 0o222) == 0 {
                    return Err(format!(
                        "{} is read-only in kernel (mode {:04o}); booted DTB lacks apple,fan-manual-control",
                        target_path.display(),
                        meta.mode() & 0o777
                    ));
                }
                let min_rpm =
                    read_u32_no_symlink(&hwmon_dir.join(format!("fan{}_min", w.fan_index)))?;
                let max_rpm =
                    read_u32_no_symlink(&hwmon_dir.join(format!("fan{}_max", w.fan_index)))?;
                validate_rpm_bounds(w.rpm, min_rpm, max_rpm)?;
                let prior_rpm = read_u32_no_symlink(&target_path).unwrap_or(0);
                prepared.push(PreparedFan {
                    fan_index: w.fan_index,
                    target_path,
                    prior_rpm,
                    requested_rpm: w.rpm,
                });
            }

            // Phase 2: Write each fan. On failure after any earlier write, roll back earlier fans
            // and report the resulting state of EVERY fan.
            apply_prepared_with_rollback(&prepared, write_target_file)
        }
    }
}

fn apply_prepared_with_rollback<F>(prepared: &[PreparedFan], mut writer: F) -> Result<(), String>
where
    F: FnMut(&Path, u32) -> Result<(), String>,
{
    let mut succeeded_indices: Vec<usize> = Vec::new();
    let mut failure: Option<(usize, String)> = None;

    for (i, fan) in prepared.iter().enumerate() {
        match writer(&fan.target_path, fan.requested_rpm) {
            Ok(()) => succeeded_indices.push(i),
            Err(e) => {
                failure = Some((i, e));
                break;
            }
        }
    }

    let Some((failed_pos, fail_err)) = failure else {
        return Ok(());
    };

    // Roll back every fan that was already written before the failure.
    let mut rollback_notes: Vec<(usize, String)> = Vec::new();
    for &idx in succeeded_indices.iter().rev() {
        let fan = &prepared[idx];
        let restore_target = fan.prior_rpm;
        match writer(&fan.target_path, restore_target) {
            Ok(()) => {
                rollback_notes.push((idx, format!("rolled back to {}", fmt_state(restore_target))))
            }
            Err(rb_err) => {
                // If restoring a prior manual target failed, attempt safe fallback to SMC auto (0).
                if restore_target != 0 && writer(&fan.target_path, 0).is_ok() {
                    rollback_notes.push((
                        idx,
                        "prior target restore failed; restored to auto (0)".to_string(),
                    ));
                } else {
                    rollback_notes.push((
                        idx,
                        format!(
                            "REMAINS IN {} (rollback failed: {rb_err})",
                            fmt_state(fan.requested_rpm)
                        ),
                    ));
                }
            }
        }
    }

    let mut summary = Vec::with_capacity(prepared.len());
    for (i, fan) in prepared.iter().enumerate() {
        if i == failed_pos {
            summary.push(format!(
                "fan{}: write failed ({fail_err}); unchanged at {}",
                fan.fan_index,
                fmt_state(fan.prior_rpm)
            ));
        } else if let Some((_, note)) = rollback_notes.iter().find(|(k, _)| *k == i) {
            summary.push(format!("fan{}: {note}", fan.fan_index));
        } else {
            summary.push(format!(
                "fan{}: untouched at {}",
                fan.fan_index,
                fmt_state(fan.prior_rpm)
            ));
        }
    }

    Err(format!(
        "multi-fan update aborted; resulting state: {}. Run `stats-probe --fan auto` to restore automatic control on all fans.",
        summary.join("; ")
    ))
}

fn run() -> Result<(), String> {
    let req = parse_args(env::args())?;
    let hwmon_dir = find_macsmc_hwmon_dir(
        Path::new("/sys/class/hwmon"),
        Some(Path::new("/sys/devices")),
    )?;
    apply_in_hwmon(&hwmon_dir, req)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("omarchy-stats-fan-helper: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mk_args<'a>(items: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
        items.iter().map(|s| (*s).to_string())
    }

    #[test]
    fn parses_auto_and_strict_numeric_pairs() {
        assert_eq!(
            parse_args(mk_args(&["helper", "auto"])).unwrap(),
            Request::AutoAll
        );
        assert_eq!(
            parse_args(mk_args(&["helper", "1", "0"])).unwrap(),
            Request::Set(vec![FanWrite {
                fan_index: 1,
                rpm: 0
            }])
        );
        assert_eq!(
            parse_args(mk_args(&["helper", "1", "4500", "2", "4200"])).unwrap(),
            Request::Set(vec![
                FanWrite {
                    fan_index: 1,
                    rpm: 4500
                },
                FanWrite {
                    fan_index: 2,
                    rpm: 4200
                },
            ])
        );
        assert!(parse_args(mk_args(&["helper"])).is_err());
        assert!(parse_args(mk_args(&["helper", "0", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "9", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "../etc/passwd", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "1", "-1"])).is_err());
        assert!(parse_args(mk_args(&["helper", "1", "3000", "1", "4000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "1", "3000", "extra"])).is_err());
    }

    #[test]
    fn enforces_kernel_rpm_bounds_and_auto_zero() {
        assert!(validate_rpm_bounds(0, 1199, 7199).is_ok());
        assert!(validate_rpm_bounds(1199, 1199, 7199).is_ok());
        assert!(validate_rpm_bounds(7199, 1199, 7199).is_ok());
        assert!(validate_rpm_bounds(500, 1199, 7199).is_err());
        assert!(validate_rpm_bounds(7200, 1199, 7199).is_err());
        assert!(validate_rpm_bounds(0, 0, 7199).is_err());
        assert!(validate_rpm_bounds(2000, 5000, 1000).is_err());
    }

    #[test]
    fn validates_and_writes_inside_mock_hwmon() {
        let base = env::temp_dir().join(format!("stats-fan-helper-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let hwmon = base.join("hwmon0");
        fs::create_dir_all(&hwmon).unwrap();
        fs::write(hwmon.join("name"), "macsmc_hwmon\n").unwrap();
        fs::write(hwmon.join("fan1_min"), "1199\n").unwrap();
        fs::write(hwmon.join("fan1_max"), "7199\n").unwrap();
        fs::write(hwmon.join("fan1_target"), "0\n").unwrap();
        fs::write(hwmon.join("fan2_min"), "1200\n").unwrap();
        fs::write(hwmon.join("fan2_max"), "6800\n").unwrap();
        fs::write(hwmon.join("fan2_target"), "0\n").unwrap();

        let found = find_macsmc_hwmon_dir(&base, None).unwrap();
        assert_eq!(found, fs::canonicalize(&hwmon).unwrap());

        // Multi-fan valid write
        apply_in_hwmon(
            &found,
            Request::Set(vec![
                FanWrite {
                    fan_index: 1,
                    rpm: 4500,
                },
                FanWrite {
                    fan_index: 2,
                    rpm: 4200,
                },
            ]),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(hwmon.join("fan1_target")).unwrap(),
            "4500\n"
        );
        assert_eq!(
            fs::read_to_string(hwmon.join("fan2_target")).unwrap(),
            "4200\n"
        );

        // AutoAll restores both fans to 0
        apply_in_hwmon(&found, Request::AutoAll).unwrap();
        assert_eq!(
            fs::read_to_string(hwmon.join("fan1_target")).unwrap(),
            "0\n"
        );
        assert_eq!(
            fs::read_to_string(hwmon.join("fan2_target")).unwrap(),
            "0\n"
        );

        // Pre-validation rejects before touching fan1 if fan2 is out of range
        assert!(
            apply_in_hwmon(
                &found,
                Request::Set(vec![
                    FanWrite {
                        fan_index: 1,
                        rpm: 4500
                    },
                    FanWrite {
                        fan_index: 2,
                        rpm: 9000
                    },
                ]),
            )
            .is_err()
        );
        assert_eq!(
            fs::read_to_string(hwmon.join("fan1_target")).unwrap(),
            "0\n"
        );

        // Reject read-only fan_target (simulating stock DTB)
        fs::set_permissions(hwmon.join("fan1_target"), fs::Permissions::from_mode(0o444)).unwrap();
        assert!(
            apply_in_hwmon(
                &found,
                Request::Set(vec![FanWrite {
                    fan_index: 1,
                    rpm: 3000
                }]),
            )
            .is_err()
        );
        fs::set_permissions(hwmon.join("fan1_target"), fs::Permissions::from_mode(0o644)).unwrap();

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rolls_back_earlier_fan_and_reports_all_fan_states_on_partial_write_failure() {
        let prepared = vec![
            PreparedFan {
                fan_index: 1,
                target_path: PathBuf::from("/mock/fan1_target"),
                prior_rpm: 0,
                requested_rpm: 5000,
            },
            PreparedFan {
                fan_index: 2,
                target_path: PathBuf::from("/mock/fan2_target"),
                prior_rpm: 0,
                requested_rpm: 4800,
            },
        ];

        // Case 1: fan2 fails, fan1 rollback to auto (0) succeeds
        let mut log: Vec<(String, u32)> = Vec::new();
        let err = apply_prepared_with_rollback(&prepared, |path, rpm| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            log.push((name.clone(), rpm));
            if name == "fan2_target" {
                Err("EIO".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap_err();

        assert_eq!(
            log,
            vec![
                ("fan1_target".to_string(), 5000),
                ("fan2_target".to_string(), 4800),
                ("fan1_target".to_string(), 0),
            ]
        );
        assert!(err.contains("fan1: rolled back to auto (0)"));
        assert!(err.contains("fan2: write failed (EIO)"));
        assert!(err.contains("stats-probe --fan auto"));

        // Case 2: fan2 fails AND fan1 rollback also fails -> explicitly reports fan1 remains manual
        let mut fan1_calls = 0;
        let err2 = apply_prepared_with_rollback(&prepared, |path, _rpm| {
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

        assert!(err2.contains("fan1: REMAINS IN manual (5000 RPM)"));
        assert!(err2.contains("fan2: write failed (EIO)"));
        assert!(err2.contains("stats-probe --fan auto"));
    }
}
