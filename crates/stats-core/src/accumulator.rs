use std::collections::VecDeque;

use crate::schema::TelemetrySnapshot;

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

/// Rolling telemetry accumulator tracking time-series history across all modules.
#[derive(Debug, Clone)]
pub struct HistoryAccumulator {
    pub cpu: RingSeries,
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
        Self {
            cpu: RingSeries::new(capacity),
            gpu: RingSeries::new(capacity),
            ram: RingSeries::new(capacity),
            disk_read: RingSeries::new(capacity),
            disk_write: RingSeries::new(capacity),
            net_rx: RingSeries::new(capacity),
            net_tx: RingSeries::new(capacity),
            system_power: RingSeries::new(capacity),
            gpu_power: RingSeries::new(capacity),
            battery_power: RingSeries::new(capacity),
            hottest_temp: RingSeries::new(capacity),
            fan_rpm: RingSeries::new(capacity),
            samples: 0,
        }
    }

    pub fn record(&mut self, snap: &TelemetrySnapshot) {
        self.cpu.push(snap.cpu.total_pct);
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
        self.battery_power.push(snap.battery.power_w);
        self.hottest_temp
            .push(snap.sensors.hottest_temp_c.unwrap_or(0.0));
        self.fan_rpm
            .push(snap.sensors.max_fan_rpm.unwrap_or(0) as f64);
        self.samples += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
