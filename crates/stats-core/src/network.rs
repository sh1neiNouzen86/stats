use std::collections::HashMap;
use std::ffi::CStr;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::schema::{NetInterfaceSummary, NetworkStats};
use crate::system::read_trimmed;

struct PrimaryCandidate {
    name: String,
    kind: String,
    up: bool,
    rx_total: u64,
    tx_total: u64,
    rx_bps: f64,
    tx_bps: f64,
    score: i32,
}

#[derive(Debug, Clone, Default)]
struct WifiLinkCache {
    ssid: String,
    freq_mhz: Option<f64>,
    rx_mbps: Option<f64>,
    tx_mbps: Option<f64>,
    signal_dbm: Option<i32>,
    last_refresh: Option<Instant>,
}

pub struct NetworkCollector {
    prev_bytes: HashMap<String, (u64, u64)>,
    prev_time: Option<Instant>,
    wifi_cache: WifiLinkCache,
}

impl NetworkCollector {
    pub fn new() -> Self {
        Self {
            prev_bytes: HashMap::new(),
            prev_time: None,
            wifi_cache: WifiLinkCache::default(),
        }
    }

    pub fn sample(&mut self) -> NetworkStats {
        let now = Instant::now();
        let raw_devs = read_proc_net_dev();
        let addrs = read_interface_addrs();
        let dt = self
            .prev_time
            .map(|pt| now.duration_since(pt).as_secs_f64())
            .unwrap_or(0.0);

        let mut summaries = Vec::new();
        let mut primary: Option<PrimaryCandidate> = None;

        for (name, (rx, tx)) in &raw_devs {
            if is_ignored_interface(name) {
                continue;
            }
            let kind = classify_interface(name);
            let up = is_interface_up(name);

            let (rx_bps, tx_bps) = if dt > 0.0 {
                if let Some(&(prx, ptx)) = self.prev_bytes.get(name) {
                    (
                        rx.saturating_sub(prx) as f64 / dt,
                        tx.saturating_sub(ptx) as f64 / dt,
                    )
                } else {
                    (0.0, 0.0)
                }
            } else {
                (0.0, 0.0)
            };

            let (ipv4, _ipv6) = addrs.get(name).cloned().unwrap_or_default();

            summaries.push(NetInterfaceSummary {
                name: name.clone(),
                kind: kind.clone(),
                up,
                rx_bytes_per_sec: round1(rx_bps),
                tx_bytes_per_sec: round1(tx_bps),
                ipv4: ipv4.clone(),
            });

            let mut score = 0;
            if up {
                score += 100;
            }
            if !ipv4.is_empty() {
                score += 50;
            }
            if kind == "ethernet" {
                score += 20;
            } else if kind == "wifi" {
                score += 15;
            }
            if rx_bps + tx_bps > 0.0 {
                score += 10;
            }

            let replace = match &primary {
                None => true,
                Some(cur) => score > cur.score,
            };
            if replace {
                primary = Some(PrimaryCandidate {
                    name: name.clone(),
                    kind,
                    up,
                    rx_total: *rx,
                    tx_total: *tx,
                    rx_bps,
                    tx_bps,
                    score,
                });
            }
        }

        self.prev_bytes = raw_devs;
        self.prev_time = Some(now);

        summaries.sort_by(|a, b| b.up.cmp(&a.up).then_with(|| a.name.cmp(&b.name)));
        let (tcp_connections, udp_sockets) = count_sockets();
        let gateway = read_default_gateway();

        let Some(PrimaryCandidate {
            name: iface,
            kind,
            up,
            rx_total,
            tx_total,
            rx_bps,
            tx_bps,
            ..
        }) = primary
        else {
            return NetworkStats {
                interface: String::new(),
                kind: "none".to_string(),
                up: false,
                rx_bytes_per_sec: 0.0,
                tx_bytes_per_sec: 0.0,
                rx_total_bytes: 0,
                tx_total_bytes: 0,
                ipv4: String::new(),
                ipv6: String::new(),
                gateway,
                tcp_connections,
                udp_sockets,
                wifi_ssid: String::new(),
                wifi_signal_dbm: None,
                wifi_link_quality: None,
                wifi_freq_mhz: None,
                wifi_rx_mbps: None,
                wifi_tx_mbps: None,
                interfaces: summaries,
            };
        };

        let (ipv4, ipv6) = addrs.get(&iface).cloned().unwrap_or_default();

        let (mut wifi_signal_dbm, wifi_link_quality) = if kind == "wifi" {
            read_proc_net_wireless(&iface)
        } else {
            (None, None)
        };

        if kind == "wifi" && up {
            let needs_refresh = self
                .wifi_cache
                .last_refresh
                .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(10));
            if needs_refresh {
                self.refresh_iw_link(&iface, now);
            }
            if wifi_signal_dbm.is_none() {
                wifi_signal_dbm = self.wifi_cache.signal_dbm;
            }
        } else {
            self.wifi_cache = WifiLinkCache::default();
        }

        NetworkStats {
            interface: iface,
            kind,
            up,
            rx_bytes_per_sec: round1(rx_bps),
            tx_bytes_per_sec: round1(tx_bps),
            rx_total_bytes: rx_total,
            tx_total_bytes: tx_total,
            ipv4,
            ipv6,
            gateway,
            tcp_connections,
            udp_sockets,
            wifi_ssid: self.wifi_cache.ssid.clone(),
            wifi_signal_dbm,
            wifi_link_quality,
            wifi_freq_mhz: self.wifi_cache.freq_mhz,
            wifi_rx_mbps: self.wifi_cache.rx_mbps,
            wifi_tx_mbps: self.wifi_cache.tx_mbps,
            interfaces: summaries,
        }
    }

    fn refresh_iw_link(&mut self, iface: &str, now: Instant) {
        self.wifi_cache.last_refresh = Some(now);
        let Ok(out) = Command::new("iw").args(["dev", iface, "link"]).output() else {
            return;
        };
        if !out.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut ssid = String::new();
        let mut freq_mhz = None;
        let mut rx_mbps = None;
        let mut tx_mbps = None;
        let mut signal_dbm = None;

        for line in text.lines() {
            let l = line.trim();
            if let Some(v) = l.strip_prefix("SSID:") {
                ssid = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("freq:") {
                freq_mhz = v.trim().parse::<f64>().ok();
            } else if let Some(v) = l.strip_prefix("signal:") {
                signal_dbm = v
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<i32>().ok());
            } else if let Some(v) = l.strip_prefix("rx bitrate:") {
                rx_mbps = v
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<f64>().ok());
            } else if let Some(v) = l.strip_prefix("tx bitrate:") {
                tx_mbps = v
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse::<f64>().ok());
            }
        }

        self.wifi_cache.ssid = ssid;
        self.wifi_cache.freq_mhz = freq_mhz;
        self.wifi_cache.rx_mbps = rx_mbps;
        self.wifi_cache.tx_mbps = tx_mbps;
        self.wifi_cache.signal_dbm = signal_dbm;
    }
}

impl Default for NetworkCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn read_default_gateway() -> String {
    let Ok(content) = fs::read_to_string("/proc/net/route") else {
        return String::new();
    };
    for line in content.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        if fields[1] == "00000000"
            && let Ok(gw_le) = u32::from_str_radix(fields[2], 16)
            && gw_le != 0
        {
            let ip = Ipv4Addr::from(gw_le.to_be());
            return ip.to_string();
        }
    }
    String::new()
}

fn count_sockets() -> (usize, usize) {
    let count_lines = |p: &str| {
        fs::read_to_string(p)
            .map(|s| s.lines().count().saturating_sub(1))
            .unwrap_or(0)
    };
    let tcp = count_lines("/proc/net/tcp") + count_lines("/proc/net/tcp6");
    let udp = count_lines("/proc/net/udp") + count_lines("/proc/net/udp6");
    (tcp, udp)
}

fn is_ignored_interface(name: &str) -> bool {
    name == "lo"
        || name.starts_with("veth")
        || name.starts_with("docker")
        || name.starts_with("br-")
        || name.starts_with("virbr")
        || name.starts_with("waydroid")
        || name.starts_with("tailscale")
        || name.starts_with("wg")
        || name.starts_with("tun")
}

fn classify_interface(name: &str) -> String {
    if Path::new(&format!("/sys/class/net/{name}/wireless")).exists() || name.starts_with("wl") {
        "wifi".to_string()
    } else if name.starts_with("en") || name.starts_with("eth") {
        "ethernet".to_string()
    } else {
        "other".to_string()
    }
}

fn is_interface_up(name: &str) -> bool {
    let state = read_trimmed(&format!("/sys/class/net/{name}/operstate")).unwrap_or_default();
    state == "up" || state == "unknown"
}

fn read_proc_net_dev() -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/proc/net/dev") else {
        return map;
    };
    for line in content.lines().skip(2) {
        let Some((name_part, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name_part.trim().to_string();
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 10 {
            continue;
        }
        let rx = fields[0].parse::<u64>().unwrap_or(0);
        let tx = fields[8].parse::<u64>().unwrap_or(0);
        map.insert(name, (rx, tx));
    }
    map
}

fn read_proc_net_wireless(iface: &str) -> (Option<i32>, Option<u32>) {
    let Ok(content) = fs::read_to_string("/proc/net/wireless") else {
        return (None, None);
    };
    for line in content.lines().skip(2) {
        let Some((name_part, rest)) = line.split_once(':') else {
            continue;
        };
        if name_part.trim() != iface {
            continue;
        }
        let fields: Vec<&str> = rest.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        let link = fields[1]
            .trim_end_matches('.')
            .parse::<f64>()
            .ok()
            .map(|v| ((v / 70.0) * 100.0).clamp(0.0, 100.0).round() as u32);
        let level = fields[2]
            .trim_end_matches('.')
            .parse::<f64>()
            .ok()
            .map(|v| v.round() as i32);
        return (level, link);
    }
    (None, None)
}

fn read_interface_addrs() -> HashMap<String, (String, String)> {
    let mut map: HashMap<String, (String, String)> = HashMap::new();
    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut addrs) } != 0 {
        return map;
    }

    let mut cur = addrs;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        if !ifa.ifa_name.is_null() && !ifa.ifa_addr.is_null() {
            let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
                .to_string_lossy()
                .into_owned();
            let family = unsafe { (*ifa.ifa_addr).sa_family } as i32;
            let entry = map.entry(name).or_default();
            if family == libc::AF_INET && entry.0.is_empty() {
                let sin = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in) };
                let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                entry.0 = ip.to_string();
            } else if family == libc::AF_INET6 && entry.1.is_empty() {
                let sin6 = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
                let ip = Ipv6Addr::from(sin6.sin6_addr.s6_addr);
                if !ip.is_loopback() && !ip.is_unicast_link_local() {
                    entry.1 = ip.to_string();
                }
            }
        }
        cur = ifa.ifa_next;
    }

    unsafe { libc::freeifaddrs(addrs) };
    map
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
