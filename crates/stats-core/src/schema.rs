use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct TelemetrySnapshot {
    pub timestamp_ms: u64,
    pub system: SystemInfo,
    pub cpu: CpuStats,
    pub gpu: GpuStats,
    pub ram: RamStats,
    pub disk: DiskStats,
    pub network: NetworkStats,
    pub battery: BatteryStats,
    pub sensors: SensorsStats,
    pub bluetooth: BluetoothStats,
    pub clock: ClockStats,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub model: String,
    pub chip: String,
    pub arch: String,
    pub kernel: String,
    pub hostname: String,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuStats {
    pub total_pct: f64,
    pub user_pct: f64,
    pub system_pct: f64,
    pub iowait_pct: f64,
    pub load_1: f64,
    pub load_5: f64,
    pub load_15: f64,
    pub core_count: usize,
    pub clusters: Vec<CpuCluster>,
    pub cores: Vec<CpuCore>,
    pub top_processes: Vec<ProcessUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuCluster {
    pub id: u32,
    pub kind: String,
    pub name: String,
    pub core_count: usize,
    pub usage_pct: f64,
    pub freq_mhz: f64,
    pub min_mhz: f64,
    pub max_mhz: f64,
    pub governor: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CpuCore {
    pub id: usize,
    pub cluster_id: u32,
    pub kind: String,
    pub usage_pct: f64,
    pub freq_mhz: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessUsage {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f64,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuStats {
    pub available: bool,
    pub name: String,
    pub driver: String,
    pub usage_pct: f64,
    pub freq_mhz: f64,
    pub pstate: u32,
    pub power_w: f64,
    pub temp_c: Option<f64>,
    pub jobs_per_sec: f64,
    pub total_jobs: u64,
    pub busy_ns: u64,
    pub mem_committed_bytes: u64,
    pub mem_resident_bytes: u64,
    pub mem_kernel_bytes: u64,
    pub mem_limit_bytes: u64,
    pub mem_client_limit_bytes: u64,
    pub mem_used_pct: f64,
    pub top_processes: Vec<GpuProcessUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GpuProcessUsage {
    pub pid: u32,
    pub name: String,
    pub resident_bytes: u64,
    pub active_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RamStats {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
    pub cached_bytes: u64,
    pub buffers_bytes: u64,
    pub active_bytes: u64,
    pub inactive_bytes: u64,
    pub unevictable_bytes: u64,
    pub used_pct: f64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_pct: f64,
    pub zram: Option<ZramStats>,
    pub pressure: MemoryPressure,
    pub top_processes: Vec<ProcessUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ZramStats {
    pub orig_data_bytes: u64,
    pub compr_data_bytes: u64,
    pub mem_used_bytes: u64,
    pub ratio: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemoryPressure {
    pub some_avg10: f64,
    pub some_avg60: f64,
    pub full_avg10: f64,
    pub full_avg60: f64,
    pub level: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskStats {
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
    pub read_iops: f64,
    pub write_iops: f64,
    pub total_read_bytes: u64,
    pub total_written_bytes: u64,
    pub nvme_temp_c: Option<f64>,
    pub nand_temp_c: Option<f64>,
    pub devices: Vec<DiskDevice>,
    pub mounts: Vec<MountInfo>,
    pub top_io_processes: Vec<DiskProcessIo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskDevice {
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskProcessIo {
    pub pid: u32,
    pub name: String,
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MountInfo {
    pub mount_point: String,
    pub device: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub avail_bytes: u64,
    pub used_pct: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ConnectivityStatus {
    pub enabled: bool,
    pub mode: String, // "http" | "icmp"
    pub host: String,
    pub online: Option<bool>,
    pub latency_ms: Option<f64>,
    pub http_status: Option<u16>,
    pub checked_at_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkStats {
    pub interface: String,
    pub kind: String,
    pub up: bool,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub rx_total_bytes: u64,
    pub tx_total_bytes: u64,
    pub ipv4: String,
    pub ipv6: String,
    pub gateway: String,
    pub tcp_connections: usize,
    pub udp_sockets: usize,
    pub wifi_ssid: String,
    pub wifi_signal_dbm: Option<i32>,
    pub wifi_link_quality: Option<u32>,
    pub wifi_freq_mhz: Option<f64>,
    pub wifi_rx_mbps: Option<f64>,
    pub wifi_tx_mbps: Option<f64>,
    pub interfaces: Vec<NetInterfaceSummary>,
    pub connectivity: ConnectivityStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetInterfaceSummary {
    pub name: String,
    pub kind: String,
    pub up: bool,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub ipv4: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatteryStats {
    pub present: bool,
    pub capacity_pct: f64,
    pub status: String,
    pub health_status: String,
    pub health_pct: f64,
    pub cycle_count: u32,
    pub temp_c: Option<f64>,
    pub voltage_v: f64,
    pub current_a: f64,
    pub power_w: f64,
    pub charge_now_mah: f64,
    pub charge_full_mah: f64,
    pub charge_design_mah: f64,
    pub charge_counter_mah: Option<f64>,
    pub energy_now_wh: f64,
    pub energy_full_wh: f64,
    pub energy_design_wh: f64,
    pub time_to_empty_mins: Option<u32>,
    pub time_to_full_mins: Option<u32>,
    pub ac_online: bool,
    pub ac_power_w: f64,
    pub ac_limit_w: f64,
    pub charge_behaviour: String,
    pub charge_start_threshold: Option<u32>,
    pub charge_end_threshold: Option<u32>,
    pub usb_pd_ports: Vec<UsbPdPort>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsbPdPort {
    pub name: String,
    pub online: bool,
    pub usb_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SensorsStats {
    pub total_power_w: Option<f64>,
    pub hottest_temp_c: Option<f64>,
    pub hottest_temp_name: String,
    pub max_fan_rpm: Option<u32>,
    pub fan_control: FanControlStatus,
    pub temperatures: Vec<SensorReading>,
    pub powers: Vec<SensorReading>,
    pub voltages: Vec<SensorReading>,
    pub currents: Vec<SensorReading>,
    pub fans: Vec<FanReading>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FanControlStatus {
    pub supported: bool,
    pub writable: bool,
    pub dt_manual_enabled: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SensorReading {
    pub name: String,
    pub source: String,
    pub value: f64,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FanReading {
    pub name: String,
    pub rpm: u32,
    pub min_rpm: u32,
    pub max_rpm: u32,
    pub target_rpm: Option<u32>,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BluetoothStats {
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BluetoothDevice {
    pub name: String,
    pub address: String,
    pub kind: String,
    pub battery_pct: Option<u32>,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClockStats {
    pub local_time: String,
    pub local_date: String,
    pub local_zone: String,
    pub iso_week: i8,
    pub zones: Vec<WorldClockEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorldClockEntry {
    pub name: String,
    pub zone: String,
    pub time: String,
    pub date: String,
    pub offset: String,
    pub day_delta: i8,
}
