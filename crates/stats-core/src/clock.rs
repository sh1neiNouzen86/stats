use std::fs;
use std::path::PathBuf;

use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

/// Formats a Unix timestamp in milliseconds as local wall-clock time (`HH:MM` or `HH:MM:SS`).
pub fn format_timestamp_local(ts_ms: u64, with_seconds: bool) -> String {
    let Ok(ts) = Timestamp::from_millisecond(ts_ms as i64) else {
        return "--:--".to_string();
    };
    let z = ts.to_zoned(TimeZone::system());
    if with_seconds {
        z.strftime("%H:%M:%S").to_string()
    } else {
        z.strftime("%H:%M").to_string()
    }
}

use crate::schema::{ClockStats, WorldClockEntry};

#[derive(Debug, Clone)]
struct CitySpec {
    name: String,
    zone: String,
}

pub struct ClockCollector {
    cities: Vec<CitySpec>,
}

impl ClockCollector {
    pub fn new() -> Self {
        let cities = load_omarchy_cities().unwrap_or_else(default_cities);
        Self { cities }
    }

    pub fn sample(&self) -> ClockStats {
        let now = Zoned::now();
        let local_date_obj = now.date();
        let local_time = now.strftime("%H:%M:%S").to_string();
        let local_date = now.strftime("%a, %d %b %Y").to_string();
        let local_zone = now.time_zone().iana_name().unwrap_or("Local").to_string();
        let iso_week = local_date_obj.iso_week_date().week();

        let mut zones = Vec::with_capacity(self.cities.len());
        for city in &self.cities {
            let Ok(tz) = TimeZone::get(&city.zone) else {
                continue;
            };
            let z = now.with_time_zone(tz);
            let day_delta = match z.date().cmp(&local_date_obj) {
                std::cmp::Ordering::Less => -1,
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => 1,
            };
            let offset_secs = z.offset().seconds();
            let sign = if offset_secs >= 0 { "+" } else { "-" };
            let abs = offset_secs.abs();
            let oh = abs / 3600;
            let om = (abs % 3600) / 60;
            let offset = if om == 0 {
                format!("UTC{sign}{oh}")
            } else {
                format!("UTC{sign}{oh}:{om:02}")
            };

            zones.push(WorldClockEntry {
                name: city.name.clone(),
                zone: city.zone.clone(),
                time: z.strftime("%H:%M").to_string(),
                date: z.strftime("%a %d %b").to_string(),
                offset,
                day_delta,
            });
        }

        ClockStats {
            local_time,
            local_date,
            local_zone,
            iso_week,
            zones,
        }
    }
}

impl Default for ClockCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn default_cities() -> Vec<CitySpec> {
    vec![
        CitySpec {
            name: "UTC".into(),
            zone: "UTC".into(),
        },
        CitySpec {
            name: "Los Angeles".into(),
            zone: "America/Los_Angeles".into(),
        },
        CitySpec {
            name: "New York".into(),
            zone: "America/New_York".into(),
        },
        CitySpec {
            name: "London".into(),
            zone: "Europe/London".into(),
        },
        CitySpec {
            name: "Tokyo".into(),
            zone: "Asia/Tokyo".into(),
        },
    ]
}

/// Automatically inherits cities configured in Omarchy's `omarchy.elsewhen` bar widget if present.
fn load_omarchy_cities() -> Option<Vec<CitySpec>> {
    let home = std::env::var_os("HOME")?;
    let path = PathBuf::from(home).join(".config/omarchy/shell.json");
    let raw = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let layout = val.get("bar")?.get("layout")?.as_object()?;

    for section in layout.values() {
        let Some(items) = section.as_array() else {
            continue;
        };
        for item in items {
            if item.get("id").and_then(|v| v.as_str()) == Some("omarchy.elsewhen")
                && let Some(cities) = item.get("cities").and_then(|v| v.as_array())
            {
                let mut out = vec![CitySpec {
                    name: "UTC".into(),
                    zone: "UTC".into(),
                }];
                for c in cities {
                    if let (Some(name), Some(zone)) = (
                        c.get("name").and_then(|v| v.as_str()),
                        c.get("zone").and_then(|v| v.as_str()),
                    ) {
                        out.push(CitySpec {
                            name: name.to_string(),
                            zone: zone.to_string(),
                        });
                    }
                }
                if out.len() > 1 {
                    return Some(out);
                }
            }
        }
    }
    None
}
