use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::time::Instant;

use crate::schema::{DiskDevice, DiskProcessIo, DiskStats, MountInfo};
use crate::system::read_trimmed;

#[derive(Debug, Clone, Copy, Default)]
struct DiskCounters {
    reads_completed: u64,
    sectors_read: u64,
    writes_completed: u64,
    sectors_written: u64,
}

pub struct DiskCollector {
    prev: Option<(DiskCounters, Instant)>,
    prev_proc_io: HashMap<u32, (u64, u64)>,
    prev_proc_time: Option<Instant>,
    cached_io_procs: Vec<DiskProcessIo>,
    devices: Vec<DiskDevice>,
    tick_counter: u64,
}

impl DiskCollector {
    pub fn new() -> Self {
        Self {
            prev: None,
            prev_proc_io: HashMap::new(),
            prev_proc_time: None,
            cached_io_procs: Vec::new(),
            devices: discover_block_devices(),
            tick_counter: 0,
        }
    }

    pub fn sample(&mut self, nvme_temp_c: Option<f64>, nand_temp_c: Option<f64>) -> DiskStats {
        let now = Instant::now();
        let current = read_physical_disk_counters();

        let (read_bps, write_bps, read_iops, write_iops) = match self.prev {
            Some((prev, pt)) => {
                let dt = now.duration_since(pt).as_secs_f64();
                if dt > 0.0 {
                    let dr_bytes =
                        current.sectors_read.saturating_sub(prev.sectors_read) as f64 * 512.0;
                    let dw_bytes =
                        current.sectors_written.saturating_sub(prev.sectors_written) as f64 * 512.0;
                    let dr_io = current.reads_completed.saturating_sub(prev.reads_completed) as f64;
                    let dw_io = current
                        .writes_completed
                        .saturating_sub(prev.writes_completed)
                        as f64;
                    (dr_bytes / dt, dw_bytes / dt, dr_io / dt, dw_io / dt)
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                }
            }
            None => (0.0, 0.0, 0.0, 0.0),
        };

        self.prev = Some((current, now));

        if self.tick_counter.is_multiple_of(2) {
            self.scan_proc_io(now);
        }
        self.tick_counter += 1;

        DiskStats {
            read_bytes_per_sec: round1(read_bps),
            write_bytes_per_sec: round1(write_bps),
            read_iops: round1(read_iops),
            write_iops: round1(write_iops),
            total_read_bytes: current.sectors_read.saturating_mul(512),
            total_written_bytes: current.sectors_written.saturating_mul(512),
            nvme_temp_c,
            nand_temp_c,
            devices: self.devices.clone(),
            mounts: read_mounts(),
            top_io_processes: self.cached_io_procs.clone(),
        }
    }

    fn scan_proc_io(&mut self, now: Instant) {
        let dt = self
            .prev_proc_time
            .map(|pt| now.duration_since(pt).as_secs_f64())
            .unwrap_or(0.0);

        let Ok(entries) = fs::read_dir("/proc") else {
            return;
        };

        let mut next_io = HashMap::new();
        let mut results = Vec::new();

        for entry in entries.flatten() {
            let fname = entry.file_name();
            let Some(pid_str) = fname.to_str() else {
                continue;
            };
            let Ok(pid) = pid_str.parse::<u32>() else {
                continue;
            };

            let Ok(content) = fs::read_to_string(format!("/proc/{pid}/io")) else {
                continue;
            };
            let mut rbytes: u64 = 0;
            let mut wbytes: u64 = 0;
            for line in content.lines() {
                if let Some(v) = line.strip_prefix("read_bytes:") {
                    rbytes = v.trim().parse().unwrap_or(0);
                } else if let Some(v) = line.strip_prefix("write_bytes:") {
                    wbytes = v.trim().parse().unwrap_or(0);
                }
            }

            if dt > 0.0
                && let Some(&(pr, pw)) = self.prev_proc_io.get(&pid)
            {
                let dr = rbytes.saturating_sub(pr) as f64 / dt;
                let dw = wbytes.saturating_sub(pw) as f64 / dt;
                if dr + dw > 1.0 {
                    let name = fs::read_to_string(format!("/proc/{pid}/comm"))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| format!("pid-{pid}"));
                    results.push(DiskProcessIo {
                        pid,
                        name,
                        read_bytes_per_sec: round1(dr),
                        write_bytes_per_sec: round1(dw),
                    });
                }
            }
            next_io.insert(pid, (rbytes, wbytes));
        }

        self.prev_proc_io = next_io;
        self.prev_proc_time = Some(now);

        results.sort_by(|a, b| {
            let ta = a.read_bytes_per_sec + a.write_bytes_per_sec;
            let tb = b.read_bytes_per_sec + b.write_bytes_per_sec;
            tb.partial_cmp(&ta).unwrap_or(std::cmp::Ordering::Equal)
        });
        results.truncate(5);
        self.cached_io_procs = results;
    }
}

impl Default for DiskCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn discover_block_devices() -> Vec<DiskDevice> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return devices;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_physical_disk(&name) {
            continue;
        }
        let base = entry.path();
        let sectors = read_trimmed(&format!("{}/size", base.display()))
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let size_bytes = sectors.saturating_mul(512);
        // Skip tiny Apple NVMe firmware namespaces (< 1 GB) like nvme0n2 (3M) / nvme0n3 (128M)
        if size_bytes < 1_000_000_000 {
            continue;
        }
        let model = read_trimmed(&format!("{}/device/model", base.display()))
            .unwrap_or_else(|| name.clone());
        devices.push(DiskDevice {
            name,
            model,
            size_bytes,
        });
    }
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

fn is_physical_disk(name: &str) -> bool {
    if name.starts_with("loop")
        || name.starts_with("ram")
        || name.starts_with("zram")
        || name.starts_with("dm-")
    {
        return false;
    }
    if let Some(rest) = name.strip_prefix("nvme") {
        return rest.contains('n') && !rest.contains('p');
    }
    if name.starts_with("sd") || name.starts_with("vd") {
        return !name.chars().last().is_some_and(|c| c.is_ascii_digit());
    }
    if name.starts_with("mmcblk") {
        return !name.contains('p');
    }
    false
}

fn read_physical_disk_counters() -> DiskCounters {
    let mut acc = DiskCounters::default();
    let Ok(content) = fs::read_to_string("/proc/diskstats") else {
        return acc;
    };
    for line in content.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        if !is_physical_disk(fields[2]) {
            continue;
        }
        acc.reads_completed = acc
            .reads_completed
            .saturating_add(fields[3].parse::<u64>().unwrap_or(0));
        acc.sectors_read = acc
            .sectors_read
            .saturating_add(fields[5].parse::<u64>().unwrap_or(0));
        acc.writes_completed = acc
            .writes_completed
            .saturating_add(fields[7].parse::<u64>().unwrap_or(0));
        acc.sectors_written = acc
            .sectors_written
            .saturating_add(fields[9].parse::<u64>().unwrap_or(0));
    }
    acc
}

fn read_mounts() -> Vec<MountInfo> {
    let mut mounts = Vec::new();
    let mut seen_devices: HashSet<String> = HashSet::new();

    let Ok(content) = fs::read_to_string("/proc/mounts") else {
        return mounts;
    };

    for line in content.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        let device = fields[0];
        let mount_point = unescape_mount(fields[1]);
        let fs_type = fields[2];

        if !device.starts_with("/dev/") {
            continue;
        }
        if matches!(
            fs_type,
            "squashfs" | "tmpfs" | "devtmpfs" | "proc" | "sysfs" | "overlay" | "fusectl"
        ) {
            continue;
        }
        if mount_point.starts_with("/var/lib/") || mount_point.starts_with("/snap/") {
            continue;
        }

        let dedup_key = format!("{device}:{mount_point}");
        if seen_devices.contains(device)
            && mount_point != "/"
            && !mount_point.starts_with("/run/media")
            && !mount_point.starts_with("/mnt")
        {
            continue;
        }
        if !seen_devices.insert(dedup_key) {
            continue;
        }
        seen_devices.insert(device.to_string());

        let Some((total, avail)) = statvfs_bytes(&mount_point) else {
            continue;
        };
        if total == 0 {
            continue;
        }
        let used = total.saturating_sub(avail);
        let used_pct = (used as f64 / total as f64 * 100.0).clamp(0.0, 100.0);

        mounts.push(MountInfo {
            mount_point,
            device: device.to_string(),
            fs_type: fs_type.to_string(),
            total_bytes: total,
            used_bytes: used,
            avail_bytes: avail,
            used_pct: round1(used_pct),
        });
    }

    mounts.sort_by(|a, b| {
        (a.mount_point != "/")
            .cmp(&(b.mount_point != "/"))
            .then_with(|| a.mount_point.cmp(&b.mount_point))
    });
    mounts.truncate(6);
    mounts
}

fn statvfs_bytes(path: &str) -> Option<(u64, u64)> {
    let c_path = CString::new(path).ok()?;
    let mut vfs: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut vfs) };
    if rc != 0 {
        return None;
    }
    let frsize = if vfs.f_frsize > 0 {
        vfs.f_frsize as u64
    } else {
        vfs.f_bsize as u64
    };
    let total = (vfs.f_blocks as u64).saturating_mul(frsize);
    let avail = (vfs.f_bavail as u64).saturating_mul(frsize);
    Some((total, avail))
}

fn unescape_mount(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
