use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::schema::TelemetrySnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum HistoryRange {
    #[default]
    Live,
    H1,
    H6,
    H12,
    H24,
}

impl HistoryRange {
    pub const ALL: [HistoryRange; 5] = [
        HistoryRange::Live,
        HistoryRange::H1,
        HistoryRange::H6,
        HistoryRange::H12,
        HistoryRange::H24,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::H1 => "1h",
            Self::H6 => "6h",
            Self::H12 => "12h",
            Self::H24 => "24h",
        }
    }

    pub fn hours(self) -> Option<u64> {
        match self {
            Self::Live => None,
            Self::H1 => Some(1),
            Self::H6 => Some(6),
            Self::H12 => Some(12),
            Self::H24 => Some(24),
        }
    }

    pub fn minutes(self) -> Option<usize> {
        self.hours().map(|h| (h * 60) as usize)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "live" | "0" => Some(Self::Live),
            "1h" | "h1" | "1" => Some(Self::H1),
            "6h" | "h6" | "6" => Some(Self::H6),
            "12h" | "h12" | "12" => Some(Self::H12),
            "24h" | "h24" | "24" => Some(Self::H24),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryMetric {
    CpuTotal,
    CpuEcore,
    CpuPcore,
    Gpu,
    Ram,
    DiskRead,
    DiskWrite,
    NetRx,
    NetTx,
    SystemPower,
    GpuPower,
    BatteryPower,
    HottestTemp,
    FanRpm,
}

#[derive(Debug, Clone)]
pub struct RingSeries {
    cap: usize,
    data: VecDeque<f64>,
}

impl RingSeries {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(2),
            data: VecDeque::with_capacity(cap.max(2)),
        }
    }

    pub fn push(&mut self, value: f64) {
        if self.data.len() >= self.cap {
            self.data.pop_front();
        }
        self.data.push_back(value);
    }

    pub fn values(&self) -> Vec<f64> {
        self.data.iter().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn min(&self) -> f64 {
        self.data.iter().copied().fold(f64::INFINITY, f64::min)
    }

    pub fn max(&self) -> f64 {
        self.data.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    pub fn avg(&self) -> f64 {
        if self.data.is_empty() {
            0.0
        } else {
            self.data.iter().sum::<f64>() / self.data.len() as f64
        }
    }
}

/// Rolling telemetry accumulator tracking live time-series history across all modules.
#[derive(Debug, Clone)]
pub struct HistoryAccumulator {
    pub cap: usize,
    pub timestamps_ms: VecDeque<u64>,
    pub cpu: RingSeries,
    pub cpu_ecore: RingSeries,
    pub cpu_pcore: RingSeries,
    pub gpu: RingSeries,
    pub ram: RingSeries,
    pub disk_read: RingSeries,
    pub disk_write: RingSeries,
    pub net_rx: RingSeries,
    pub net_tx: RingSeries,
    pub system_power: RingSeries,
    pub gpu_power: RingSeries,
    pub battery_power: RingSeries,
    pub hottest_temp: RingSeries,
    pub fan_rpm: RingSeries,
    pub samples: u64,
}

impl HistoryAccumulator {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(2);
        Self {
            cap,
            timestamps_ms: VecDeque::with_capacity(cap),
            cpu: RingSeries::new(cap),
            cpu_ecore: RingSeries::new(cap),
            cpu_pcore: RingSeries::new(cap),
            gpu: RingSeries::new(cap),
            ram: RingSeries::new(cap),
            disk_read: RingSeries::new(cap),
            disk_write: RingSeries::new(cap),
            net_rx: RingSeries::new(cap),
            net_tx: RingSeries::new(cap),
            system_power: RingSeries::new(cap),
            gpu_power: RingSeries::new(cap),
            battery_power: RingSeries::new(cap),
            hottest_temp: RingSeries::new(cap),
            fan_rpm: RingSeries::new(cap),
            samples: 0,
        }
    }

    pub fn record(&mut self, snap: &TelemetrySnapshot) {
        if self.timestamps_ms.len() >= self.cap {
            self.timestamps_ms.pop_front();
        }
        self.timestamps_ms.push_back(snap.timestamp_ms);

        let (ecore, pcore) = cluster_usages(snap);
        self.cpu.push(snap.cpu.total_pct);
        self.cpu_ecore.push(ecore);
        self.cpu_pcore.push(pcore);
        self.gpu.push(snap.gpu.usage_pct);
        self.ram.push(snap.ram.used_pct);
        self.disk_read.push(snap.disk.read_bytes_per_sec);
        self.disk_write.push(snap.disk.write_bytes_per_sec);
        self.net_rx.push(snap.network.rx_bytes_per_sec);
        self.net_tx.push(snap.network.tx_bytes_per_sec);
        self.system_power.push(
            snap.sensors
                .total_power_w
                .unwrap_or_else(|| snap.battery.power_w.abs()),
        );
        self.gpu_power.push(snap.gpu.power_w);
        self.battery_power.push(snap.battery.power_w.abs());
        self.hottest_temp
            .push(snap.sensors.hottest_temp_c.unwrap_or(0.0));
        self.fan_rpm
            .push(snap.sensors.max_fan_rpm.unwrap_or(0) as f64);
        self.samples += 1;
    }

    pub fn metric_values(&self, metric: HistoryMetric) -> Vec<f64> {
        match metric {
            HistoryMetric::CpuTotal => self.cpu.values(),
            HistoryMetric::CpuEcore => self.cpu_ecore.values(),
            HistoryMetric::CpuPcore => self.cpu_pcore.values(),
            HistoryMetric::Gpu => self.gpu.values(),
            HistoryMetric::Ram => self.ram.values(),
            HistoryMetric::DiskRead => self.disk_read.values(),
            HistoryMetric::DiskWrite => self.disk_write.values(),
            HistoryMetric::NetRx => self.net_rx.values(),
            HistoryMetric::NetTx => self.net_tx.values(),
            HistoryMetric::SystemPower => self.system_power.values(),
            HistoryMetric::GpuPower => self.gpu_power.values(),
            HistoryMetric::BatteryPower => self.battery_power.values(),
            HistoryMetric::HottestTemp => self.hottest_temp.values(),
            HistoryMetric::FanRpm => self.fan_rpm.values(),
        }
    }

    pub fn timestamps(&self) -> Vec<u64> {
        self.timestamps_ms.iter().copied().collect()
    }
}

fn cluster_usages(snap: &TelemetrySnapshot) -> (f64, f64) {
    let mut e_sum = 0.0;
    let mut e_cnt = 0usize;
    let mut p_sum = 0.0;
    let mut p_cnt = 0usize;
    for c in &snap.cpu.clusters {
        if c.kind == "E" {
            e_sum += c.usage_pct;
            e_cnt += 1;
        } else if c.kind == "P" {
            p_sum += c.usage_pct;
            p_cnt += 1;
        }
    }
    let e = if e_cnt > 0 {
        e_sum / e_cnt as f64
    } else {
        snap.cpu.total_pct
    };
    let p = if p_cnt > 0 {
        p_sum / p_cnt as f64
    } else {
        snap.cpu.total_pct
    };
    (e, p)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryBucket {
    /// Unix timestamp rounded down to the start of the minute (in seconds).
    pub minute_ts: u64,
    pub samples: u32,
    pub cpu: f64,
    #[serde(default)]
    pub cpu_ecore: f64,
    #[serde(default)]
    pub cpu_pcore: f64,
    pub gpu: f64,
    pub ram: f64,
    pub disk_read: f64,
    pub disk_write: f64,
    pub net_rx: f64,
    pub net_tx: f64,
    pub system_power: f64,
    pub gpu_power: f64,
    pub battery_power: f64,
    pub hottest_temp: f64,
    pub fan_rpm: f64,
}

impl HistoryBucket {
    pub fn metric(&self, metric: HistoryMetric) -> f64 {
        match metric {
            HistoryMetric::CpuTotal => self.cpu,
            HistoryMetric::CpuEcore => self.cpu_ecore,
            HistoryMetric::CpuPcore => self.cpu_pcore,
            HistoryMetric::Gpu => self.gpu,
            HistoryMetric::Ram => self.ram,
            HistoryMetric::DiskRead => self.disk_read,
            HistoryMetric::DiskWrite => self.disk_write,
            HistoryMetric::NetRx => self.net_rx,
            HistoryMetric::NetTx => self.net_tx,
            HistoryMetric::SystemPower => self.system_power,
            HistoryMetric::GpuPower => self.gpu_power,
            HistoryMetric::BatteryPower => self.battery_power,
            HistoryMetric::HottestTemp => self.hottest_temp,
            HistoryMetric::FanRpm => self.fan_rpm,
        }
    }
}

#[derive(Debug, Clone)]
struct RunningBucket {
    minute_ts: u64,
    samples: u32,
    cpu: f64,
    cpu_ecore: f64,
    cpu_pcore: f64,
    gpu: f64,
    ram: f64,
    disk_read: f64,
    disk_write: f64,
    net_rx: f64,
    net_tx: f64,
    system_power: f64,
    gpu_power: f64,
    battery_power: f64,
    hottest_temp: f64,
    fan_rpm: f64,
}

impl RunningBucket {
    fn new(minute_ts: u64) -> Self {
        Self {
            minute_ts,
            samples: 0,
            cpu: 0.0,
            cpu_ecore: 0.0,
            cpu_pcore: 0.0,
            gpu: 0.0,
            ram: 0.0,
            disk_read: 0.0,
            disk_write: 0.0,
            net_rx: 0.0,
            net_tx: 0.0,
            system_power: 0.0,
            gpu_power: 0.0,
            battery_power: 0.0,
            hottest_temp: 0.0,
            fan_rpm: 0.0,
        }
    }

    fn add(&mut self, snap: &TelemetrySnapshot) {
        let (ecore, pcore) = cluster_usages(snap);
        self.samples += 1;
        self.cpu += snap.cpu.total_pct;
        self.cpu_ecore += ecore;
        self.cpu_pcore += pcore;
        self.gpu += snap.gpu.usage_pct;
        self.ram += snap.ram.used_pct;
        self.disk_read += snap.disk.read_bytes_per_sec;
        self.disk_write += snap.disk.write_bytes_per_sec;
        self.net_rx += snap.network.rx_bytes_per_sec;
        self.net_tx += snap.network.tx_bytes_per_sec;
        self.system_power += snap
            .sensors
            .total_power_w
            .unwrap_or_else(|| snap.battery.power_w.abs());
        self.gpu_power += snap.gpu.power_w;
        self.battery_power += snap.battery.power_w.abs();
        self.hottest_temp += snap.sensors.hottest_temp_c.unwrap_or(0.0);
        self.fan_rpm += snap.sensors.max_fan_rpm.unwrap_or(0) as f64;
    }

    fn finalize(&self) -> HistoryBucket {
        let n = self.samples.max(1) as f64;
        HistoryBucket {
            minute_ts: self.minute_ts,
            samples: self.samples,
            cpu: self.cpu / n,
            cpu_ecore: self.cpu_ecore / n,
            cpu_pcore: self.cpu_pcore / n,
            gpu: self.gpu / n,
            ram: self.ram / n,
            disk_read: self.disk_read / n,
            disk_write: self.disk_write / n,
            net_rx: self.net_rx / n,
            net_tx: self.net_tx / n,
            system_power: self.system_power / n,
            gpu_power: self.gpu_power / n,
            battery_power: self.battery_power / n,
            hottest_temp: self.hottest_temp / n,
            fan_rpm: self.fan_rpm / n,
        }
    }
}

/// Time-aligned series returned for either Live or historical (1h/6h/12h/24h) chart ranges.
#[derive(Debug, Clone)]
pub struct QuerySeries {
    pub values: Vec<Option<f64>>,
    pub timestamps_ms: Vec<u64>,
    pub range: HistoryRange,
}

impl QuerySeries {
    pub fn dense_values(&self) -> Vec<f64> {
        self.values.iter().filter_map(|v| *v).collect()
    }

    pub fn min(&self) -> Option<f64> {
        self.values.iter().filter_map(|v| *v).reduce(f64::min)
    }

    pub fn max(&self) -> Option<f64> {
        self.values.iter().filter_map(|v| *v).reduce(f64::max)
    }

    pub fn avg(&self) -> Option<f64> {
        let mut sum = 0.0;
        let mut cnt = 0usize;
        for v in self.values.iter().flatten() {
            sum += *v;
            cnt += 1;
        }
        if cnt > 0 {
            Some(sum / cnt as f64)
        } else {
            None
        }
    }
}

const RETENTION_SECS: u64 = 24 * 3600 + 300; // 24h + 5m grace

/// Minute-bucketed persistent history store (24h retention) enabling selectable
/// `Live | 1h | 6h | 12h | 24h` chart ranges (matching upstream exelban/stats #1194).
#[derive(Debug)]
pub struct PersistentHistory {
    path: Option<PathBuf>,
    buckets: BTreeMap<u64, HistoryBucket>,
    current: Option<RunningBucket>,
    last_file_len: u64,
    writes_since_compact: u32,
}

impl PersistentHistory {
    pub fn default_path() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_STATE_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("omarchy-stats/history.jsonl"));
        }
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join(".local/state/omarchy-stats/history.jsonl"))
    }

    pub fn open_default() -> Self {
        match Self::default_path() {
            Some(path) => Self::open(&path),
            None => Self::in_memory(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            buckets: BTreeMap::new(),
            current: None,
            last_file_len: 0,
            writes_since_compact: 0,
        }
    }

    pub fn open(path: &Path) -> Self {
        let mut hist = Self {
            path: Some(path.to_path_buf()),
            buckets: BTreeMap::new(),
            current: None,
            last_file_len: 0,
            writes_since_compact: 0,
        };
        hist.load_from_disk();
        hist
    }

    pub fn bucket_count(&self) -> usize {
        self.buckets.len()
    }

    pub fn record(&mut self, snap: &TelemetrySnapshot) {
        let ts_secs = if snap.timestamp_ms > 0 {
            snap.timestamp_ms / 1000
        } else {
            now_secs()
        };
        let minute_ts = (ts_secs / 60) * 60;

        let finished = match &mut self.current {
            Some(cur) if cur.minute_ts == minute_ts => {
                cur.add(snap);
                None
            }
            Some(cur) => {
                let done = cur.finalize();
                let mut next = RunningBucket::new(minute_ts);
                next.add(snap);
                self.current = Some(next);
                Some(done)
            }
            None => {
                let mut next = RunningBucket::new(minute_ts);
                next.add(snap);
                self.current = Some(next);
                None
            }
        };

        if let Some(bucket) = finished {
            self.commit_bucket(bucket);
        }
    }

    /// Flushes the in-progress minute bucket to memory & disk (e.g. on clean shutdown).
    pub fn flush(&mut self) {
        if let Some(cur) = self.current.take()
            && cur.samples > 0
        {
            self.commit_bucket(cur.finalize());
        }
    }

    /// Picks up buckets appended by another process (e.g. `stats-probe --stream`).
    pub fn reload_if_changed(&mut self) {
        let Some(ref path) = self.path else {
            return;
        };
        let Ok(meta) = fs::metadata(path) else {
            return;
        };
        if meta.len() != self.last_file_len {
            self.load_from_disk();
        }
    }

    pub fn query(
        &self,
        metric: HistoryMetric,
        range: HistoryRange,
        live_acc: &HistoryAccumulator,
        now_ms: u64,
    ) -> QuerySeries {
        let Some(total_minutes) = range.minutes() else {
            let vals = live_acc
                .metric_values(metric)
                .into_iter()
                .map(Some)
                .collect();
            return QuerySeries {
                values: vals,
                timestamps_ms: live_acc.timestamps(),
                range: HistoryRange::Live,
            };
        };

        let now_sec = if now_ms > 0 {
            now_ms / 1000
        } else {
            now_secs()
        };
        let current_minute = (now_sec / 60) * 60;
        let start_minute = current_minute.saturating_sub(((total_minutes - 1) as u64) * 60);

        let mut values = Vec::with_capacity(total_minutes);
        let mut timestamps_ms = Vec::with_capacity(total_minutes);

        for i in 0..total_minutes {
            let minute = start_minute + (i as u64) * 60;
            timestamps_ms.push(minute * 1000);
            let val = if let Some(cur) = &self.current
                && cur.minute_ts == minute
                && cur.samples > 0
            {
                Some(cur.finalize().metric(metric))
            } else {
                self.buckets.get(&minute).map(|b| b.metric(metric))
            };
            values.push(val);
        }

        QuerySeries {
            values,
            timestamps_ms,
            range,
        }
    }

    fn commit_bucket(&mut self, bucket: HistoryBucket) {
        let cutoff = bucket.minute_ts.saturating_sub(RETENTION_SECS);
        self.buckets.insert(bucket.minute_ts, bucket.clone());
        self.buckets.retain(|&ts, _| ts >= cutoff);

        self.writes_since_compact += 1;
        if self.writes_since_compact >= 30 {
            self.compact_to_disk();
            self.writes_since_compact = 0;
        } else {
            self.append_bucket_to_disk(&bucket);
        }
    }

    fn load_from_disk(&mut self) {
        let Some(ref path) = self.path else {
            return;
        };
        let Ok(file) = fs::File::open(path) else {
            return;
        };
        if let Ok(meta) = file.metadata() {
            self.last_file_len = meta.len();
        }
        let cutoff = now_secs().saturating_sub(RETENTION_SECS);
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(bucket) = serde_json::from_str::<HistoryBucket>(trimmed)
                && bucket.minute_ts >= cutoff
            {
                self.buckets.insert(bucket.minute_ts, bucket);
            }
        }
        self.buckets.retain(|&ts, _| ts >= cutoff);
    }

    fn append_bucket_to_disk(&mut self, bucket: &HistoryBucket) {
        let Some(ref path) = self.path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(line) = serde_json::to_string(bucket)
            && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = writeln!(f, "{line}");
            if let Ok(meta) = f.metadata() {
                self.last_file_len = meta.len();
            }
        }
    }

    fn compact_to_disk(&mut self) {
        let Some(ref path) = self.path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let tmp = path.with_extension(format!("jsonl.tmp.{}", std::process::id()));
        if let Ok(mut f) = fs::File::create(&tmp) {
            for bucket in self.buckets.values() {
                if let Ok(line) = serde_json::to_string(bucket) {
                    let _ = writeln!(f, "{line}");
                }
            }
            let _ = f.flush();
            if fs::rename(&tmp, path).is_ok()
                && let Ok(meta) = fs::metadata(path)
            {
                self.last_file_len = meta.len();
            } else {
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CollectorEngine;

    #[test]
    fn ring_series_accumulates_and_evicts() {
        let mut s = RingSeries::new(3);
        s.push(10.0);
        s.push(20.0);
        s.push(30.0);
        s.push(40.0);
        assert_eq!(s.values(), vec![20.0, 30.0, 40.0]);
        assert_eq!(s.min(), 20.0);
        assert_eq!(s.max(), 40.0);
        assert!((s.avg() - 30.0).abs() < 0.01);
    }

    #[test]
    fn persistent_history_buckets_persists_and_queries_ranges() {
        let dir =
            std::env::temp_dir().join(format!("omarchy-stats-hist-test-{}", std::process::id()));
        let path = dir.join("history.jsonl");
        let _ = fs::remove_dir_all(&dir);

        let mut engine = CollectorEngine::new();
        let mut snap = engine.sample();
        let base_min = (now_secs() / 60) * 60;

        {
            let mut hist = PersistentHistory::open(&path);
            snap.timestamp_ms = (base_min - 120) * 1000 + 5_000;
            snap.cpu.total_pct = 20.0;
            hist.record(&snap);

            snap.timestamp_ms = (base_min - 120) * 1000 + 25_000;
            snap.cpu.total_pct = 40.0;
            hist.record(&snap);

            // Roll into next minute
            snap.timestamp_ms = (base_min - 60) * 1000 + 10_000;
            snap.cpu.total_pct = 60.0;
            hist.record(&snap);

            // Flush current minute
            hist.flush();
            assert_eq!(hist.bucket_count(), 2);
        }

        // Reopen from disk and query 1h range
        let hist2 = PersistentHistory::open(&path);
        assert_eq!(hist2.bucket_count(), 2);
        let acc = HistoryAccumulator::new(60);
        let q = hist2.query(
            HistoryMetric::CpuTotal,
            HistoryRange::H1,
            &acc,
            base_min * 1000,
        );
        assert_eq!(q.values.len(), 60);
        // Index 57 is base_min - 120s (avg of 20 and 40 = 30), index 58 is base_min - 60s (60)
        assert!((q.values[57].unwrap() - 30.0).abs() < 0.01);
        assert!((q.values[58].unwrap() - 60.0).abs() < 0.01);
        assert!(q.values[59].is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
