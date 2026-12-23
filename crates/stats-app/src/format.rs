#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartUnit {
    Percent,
    BytesPerSec,
    Watts,
    Celsius,
}

pub fn chart_val(val: f64, unit: ChartUnit, fahrenheit: bool) -> String {
    match unit {
        ChartUnit::Percent => format!("{:.1}%", val),
        ChartUnit::BytesPerSec => speed(val),
        ChartUnit::Watts => format!("{:.1} W", val),
        ChartUnit::Celsius => temp_val(val, fahrenheit),
    }
}

pub fn chart_axis_val(val: f64, unit: ChartUnit, fahrenheit: bool) -> String {
    match unit {
        ChartUnit::Percent => format!("{:.0}%", val),
        ChartUnit::BytesPerSec => compact_speed(val),
        ChartUnit::Watts => format!("{:.0}W", val),
        ChartUnit::Celsius => {
            if fahrenheit {
                format!("{:.0}°F", val * 9.0 / 5.0 + 32.0)
            } else {
                format!("{:.0}°C", val)
            }
        }
    }
}

pub fn bytes(v: u64) -> String {
    let f = v as f64;
    if f >= 1_099_511_627_776.0 {
        format!("{:.2} TiB", f / 1_099_511_627_776.0)
    } else if f >= 1_073_741_824.0 {
        format!("{:.1} GiB", f / 1_073_741_824.0)
    } else if f >= 1_048_576.0 {
        format!("{:.0} MiB", f / 1_048_576.0)
    } else if f >= 1024.0 {
        format!("{:.0} KiB", f / 1024.0)
    } else {
        format!("{v} B")
    }
}

pub fn speed(bps: f64) -> String {
    if bps <= 0.5 {
        "0 B/s".to_string()
    } else if bps >= 1_073_741_824.0 {
        format!("{:.2} GB/s", bps / 1_073_741_824.0)
    } else if bps >= 1_048_576.0 {
        format!("{:.1} MB/s", bps / 1_048_576.0)
    } else if bps >= 1024.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else {
        format!("{:.0} B/s", bps)
    }
}

pub fn compact_speed(bps: f64) -> String {
    if bps <= 0.5 {
        "0".to_string()
    } else if bps >= 1_073_741_824.0 {
        format!("{:.1}G", bps / 1_073_741_824.0)
    } else if bps >= 1_048_576.0 {
        format!("{:.1}M", bps / 1_048_576.0)
    } else if bps >= 1024.0 {
        format!("{:.0}K", bps / 1024.0)
    } else {
        format!("{:.0}B", bps)
    }
}

pub fn freq(mhz: f64) -> String {
    if mhz >= 1000.0 {
        format!("{:.2} GHz", mhz / 1000.0)
    } else if mhz > 0.0 {
        format!("{:.0} MHz", mhz)
    } else {
        "—".to_string()
    }
}

pub fn temp(celsius: Option<f64>, fahrenheit: bool) -> String {
    match celsius {
        Some(c) if fahrenheit => format!("{:.1} °F", c * 9.0 / 5.0 + 32.0),
        Some(c) => format!("{:.1} °C", c),
        None => "—".to_string(),
    }
}

pub fn temp_val(celsius: f64, fahrenheit: bool) -> String {
    if fahrenheit {
        format!("{:.1} °F", celsius * 9.0 / 5.0 + 32.0)
    } else {
        format!("{:.1} °C", celsius)
    }
}

pub fn uptime(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m")
    }
}

pub fn minutes(mins: Option<u32>) -> String {
    match mins {
        Some(m) if m >= 60 => format!("{}h {}m", m / 60, m % 60),
        Some(m) if m > 0 => format!("{m}m"),
        _ => "—".to_string(),
    }
}
