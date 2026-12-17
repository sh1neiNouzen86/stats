use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MAX_FAN_INDEX: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Request {
    fan_index: u8,
    rpm: u32,
}

fn parse_args<I>(mut args: I) -> Result<Request, String>
where
    I: Iterator<Item = String>,
{
    let _prog = args.next();
    let fan_arg = args
        .next()
        .ok_or_else(|| "usage: omarchy-stats-fan-helper <fan_index:1-8> <rpm:0|min..max>".to_string())?;
    let rpm_arg = args
        .next()
        .ok_or_else(|| "usage: omarchy-stats-fan-helper <fan_index:1-8> <rpm:0|min..max>".to_string())?;
    if args.next().is_some() {
        return Err("unexpected extra arguments".to_string());
    }

    if fan_arg.is_empty() || !fan_arg.bytes().all(|b| b.is_ascii_digit()) {
        return Err("fan index must be an unsigned integer between 1 and 8".to_string());
    }
    let fan_index: u8 = fan_arg
        .parse()
        .map_err(|_| "fan index out of range".to_string())?;
    if !(1..=MAX_FAN_INDEX).contains(&fan_index) {
        return Err(format!("fan index must be between 1 and {MAX_FAN_INDEX}"));
    }

    if rpm_arg.is_empty() || !rpm_arg.bytes().all(|b| b.is_ascii_digit()) {
        return Err("rpm must be an unsigned integer (0 for auto, or within [min, max])".to_string());
    }
    let rpm: u32 = rpm_arg
        .parse()
        .map_err(|_| "rpm value out of range".to_string())?;

    Ok(Request { fan_index, rpm })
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
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("cannot stat {}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!("{} is not a regular sysfs file", path.display()));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    raw.trim()
        .parse::<u32>()
        .map_err(|e| format!("invalid numeric value in {}: {e}", path.display()))
}

fn find_macsmc_hwmon_dir(hwmon_root: &Path, expected_prefix: Option<&Path>) -> Result<PathBuf, String> {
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

fn apply_in_hwmon(hwmon_dir: &Path, req: Request) -> Result<(), String> {
    let target_name = format!("fan{}_target", req.fan_index);
    let min_name = format!("fan{}_min", req.fan_index);
    let max_name = format!("fan{}_max", req.fan_index);

    let target_path = hwmon_dir.join(&target_name);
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

    let min_rpm = read_u32_no_symlink(&hwmon_dir.join(&min_name))?;
    let max_rpm = read_u32_no_symlink(&hwmon_dir.join(&max_name))?;
    validate_rpm_bounds(req.rpm, min_rpm, max_rpm)?;

    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&target_path)
        .map_err(|e| format!("cannot open {} for writing: {e}", target_path.display()))?;
    writeln!(file, "{}", req.rpm)
        .map_err(|e| format!("cannot write {} to {}: {e}", req.rpm, target_path.display()))?;
    Ok(())
}

fn run() -> Result<(), String> {
    let req = parse_args(env::args())?;
    let hwmon_dir = find_macsmc_hwmon_dir(Path::new("/sys/class/hwmon"), Some(Path::new("/sys/devices")))?;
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
    fn parses_only_strict_numeric_fan_index_and_rpm() {
        assert_eq!(
            parse_args(mk_args(&["helper", "1", "0"])).unwrap(),
            Request { fan_index: 1, rpm: 0 }
        );
        assert_eq!(
            parse_args(mk_args(&["helper", "2", "4500"])).unwrap(),
            Request { fan_index: 2, rpm: 4500 }
        );
        assert!(parse_args(mk_args(&["helper"])).is_err());
        assert!(parse_args(mk_args(&["helper", "0", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "9", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "../etc/passwd", "3000"])).is_err());
        assert!(parse_args(mk_args(&["helper", "1", "-1"])).is_err());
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

        let found = find_macsmc_hwmon_dir(&base, None).unwrap();
        assert_eq!(found, fs::canonicalize(&hwmon).unwrap());

        // Valid write within range
        apply_in_hwmon(&found, Request { fan_index: 1, rpm: 4500 }).unwrap();
        assert_eq!(fs::read_to_string(hwmon.join("fan1_target")).unwrap(), "4500\n");

        // Valid auto reset
        apply_in_hwmon(&found, Request { fan_index: 1, rpm: 0 }).unwrap();
        assert_eq!(fs::read_to_string(hwmon.join("fan1_target")).unwrap(), "0\n");

        // Reject out-of-range RPM
        assert!(apply_in_hwmon(&found, Request { fan_index: 1, rpm: 9000 }).is_err());
        assert!(apply_in_hwmon(&found, Request { fan_index: 1, rpm: 500 }).is_err());

        // Reject read-only fan_target (simulating stock DTB)
        fs::set_permissions(hwmon.join("fan1_target"), fs::Permissions::from_mode(0o444)).unwrap();
        assert!(apply_in_hwmon(&found, Request { fan_index: 1, rpm: 3000 }).is_err());
        fs::set_permissions(hwmon.join("fan1_target"), fs::Permissions::from_mode(0o644)).unwrap();

        let _ = fs::remove_dir_all(&base);
    }
}
