use std::collections::HashMap;
use std::process::Command;

use crate::config::NotificationConfig;
use crate::schema::TelemetrySnapshot;

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveAlert {
    pub id: String,
    pub title: String,
    pub body: String,
    pub critical: bool,
}

pub trait NotificationSink: Send {
    fn send(
        &mut self,
        replace_id: Option<u32>,
        title: &str,
        body: &str,
        urgency: &str,
    ) -> Option<u32>;
    fn close(&mut self, notification_id: u32);
}

#[derive(Debug, Default)]
pub struct OmarchyNotificationSink;

impl NotificationSink for OmarchyNotificationSink {
    fn send(
        &mut self,
        replace_id: Option<u32>,
        title: &str,
        body: &str,
        urgency: &str,
    ) -> Option<u32> {
        let mut cmd = Command::new("omarchy-notification-send");
        cmd.args(["--app-name", "omarchy-stats", "-u", urgency, "-p"]);
        if let Some(id) = replace_id
            && id > 0
        {
            cmd.args(["-r", &id.to_string()]);
        }
        cmd.arg(title).arg(body);

        let Ok(out) = cmd.output() else {
            return None;
        };
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<u32>()
            .ok()
    }

    fn close(&mut self, notification_id: u32) {
        if notification_id == 0 {
            return;
        }
        let _ = Command::new("busctl")
            .args([
                "--user",
                "--",
                "call",
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                "CloseNotification",
                "u",
                &notification_id.to_string(),
            ])
            .output();
    }
}

#[derive(Debug, Clone)]
struct TrackedNotification {
    desktop_id: Option<u32>,
    /// True if this notification should be dismissed on recovery / app exit.
    auto_remove: bool,
    alert: ActiveAlert,
}

/// Evaluates threshold alerts and manages desktop notification lifecycle,
/// mirroring upstream exelban/stats's `NotificationsWrapper` including the
/// global `keep_after_recovery` option (#3816).
pub struct NotificationManager<S: NotificationSink = OmarchyNotificationSink> {
    sink: S,
    active: HashMap<String, TrackedNotification>,
    streak: HashMap<String, u32>,
}

impl Default for NotificationManager<OmarchyNotificationSink> {
    fn default() -> Self {
        Self::new(OmarchyNotificationSink)
    }
}

impl<S: NotificationSink> NotificationManager<S> {
    pub fn new(sink: S) -> Self {
        Self {
            sink,
            active: HashMap::new(),
            streak: HashMap::new(),
        }
    }

    pub fn active_alerts(&self) -> Vec<ActiveAlert> {
        let mut list: Vec<ActiveAlert> = self.active.values().map(|t| t.alert.clone()).collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }

    pub fn evaluate(
        &mut self,
        snap: &TelemetrySnapshot,
        cfg: &NotificationConfig,
    ) -> Vec<ActiveAlert> {
        if !cfg.enabled {
            self.clear_auto_removable();
            self.active.clear();
            self.streak.clear();
            return Vec::new();
        }

        let required = cfg.streak_required.max(1);

        if let Some(th) = cfg.cpu_threshold {
            self.check_metric(
                "cpu_high",
                snap.cpu.total_pct,
                th,
                false,
                required,
                cfg.keep_after_recovery,
                "High CPU Usage",
                format!(
                    "CPU utilization reached {:.1}% (threshold {:.0}%)",
                    snap.cpu.total_pct, th
                ),
                true,
            );
        } else {
            self.recover_metric("cpu_high");
        }

        if let Some(th) = cfg.gpu_threshold
            && snap.gpu.available
        {
            self.check_metric(
                "gpu_high",
                snap.gpu.usage_pct,
                th,
                false,
                required,
                cfg.keep_after_recovery,
                "High GPU Usage",
                format!(
                    "Apple AGX GPU utilization reached {:.1}% (threshold {:.0}%)",
                    snap.gpu.usage_pct, th
                ),
                true,
            );
        } else {
            self.recover_metric("gpu_high");
        }

        if let Some(th) = cfg.ram_threshold {
            self.check_metric(
                "ram_high",
                snap.ram.used_pct,
                th,
                false,
                required,
                cfg.keep_after_recovery,
                "High Memory Usage",
                format!(
                    "Unified memory reached {:.1}% (threshold {:.0}%)",
                    snap.ram.used_pct, th
                ),
                true,
            );
        } else {
            self.recover_metric("ram_high");
        }

        if let (Some(th), Some(temp)) = (cfg.temp_threshold, snap.sensors.hottest_temp_c) {
            let sensor = if snap.sensors.hottest_temp_name.is_empty() {
                "Thermal sensor"
            } else {
                &snap.sensors.hottest_temp_name
            };
            self.check_metric(
                "temp_high",
                temp,
                th,
                false,
                required,
                cfg.keep_after_recovery,
                "High Temperature",
                format!("{sensor} reached {:.1}°C (threshold {:.0}°C)", temp, th),
                true,
            );
        } else {
            self.recover_metric("temp_high");
        }

        if let Some(th) = cfg.battery_low_threshold
            && snap.battery.present
            && !snap.battery.ac_online
        {
            self.check_metric(
                "battery_low",
                snap.battery.capacity_pct,
                th,
                true,
                required,
                cfg.keep_after_recovery,
                "Low Battery",
                format!(
                    "Battery dropped to {:.0}% (threshold {:.0}%)",
                    snap.battery.capacity_pct, th
                ),
                true,
            );
        } else {
            self.recover_metric("battery_low");
        }

        self.active_alerts()
    }

    #[allow(clippy::too_many_arguments)]
    fn check_metric(
        &mut self,
        id: &str,
        value: f64,
        threshold: f64,
        less: bool,
        streak_required: u32,
        keep_after_recovery: bool,
        title: &str,
        body: String,
        critical: bool,
    ) {
        let breached = if less {
            value <= threshold
        } else {
            value >= threshold
        };

        if !breached {
            self.recover_metric(id);
            return;
        }

        let count = {
            let entry = self.streak.entry(id.to_string()).or_insert(0);
            *entry = entry.saturating_add(1);
            *entry
        };

        if count < streak_required {
            return;
        }

        let alert = ActiveAlert {
            id: id.to_string(),
            title: title.to_string(),
            body: body.clone(),
            critical,
        };

        if let Some(existing) = self.active.get_mut(id) {
            // Update current alert body and auto_remove policy if user toggled it live.
            existing.auto_remove = !keep_after_recovery;
            existing.alert = alert;
            return;
        }

        let urgency = if critical { "critical" } else { "normal" };
        let desktop_id = self.sink.send(None, title, &body, urgency);
        self.active.insert(
            id.to_string(),
            TrackedNotification {
                desktop_id,
                auto_remove: !keep_after_recovery,
                alert,
            },
        );
    }

    fn recover_metric(&mut self, id: &str) {
        self.streak.insert(id.to_string(), 0);
        if let Some(tracked) = self.active.remove(id)
            && tracked.auto_remove
            && let Some(desktop_id) = tracked.desktop_id
        {
            self.sink.close(desktop_id);
        }
    }

    fn clear_auto_removable(&mut self) {
        for tracked in self.active.values() {
            if tracked.auto_remove
                && let Some(desktop_id) = tracked.desktop_id
            {
                self.sink.close(desktop_id);
            }
        }
    }

    /// Mirrors upstream `NotificationsWrapper.willTerminate()`:
    /// only removes notifications whose `auto_remove` flag is true (respecting
    /// `keep_after_recovery`).
    pub fn will_terminate(&mut self) {
        self.clear_auto_removable();
        self.active.clear();
        self.streak.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CollectorEngine;

    #[derive(Default)]
    struct MockSink {
        next_id: u32,
        sent: Vec<(u32, String, String)>,
        closed: Vec<u32>,
    }

    impl NotificationSink for MockSink {
        fn send(
            &mut self,
            _replace_id: Option<u32>,
            title: &str,
            body: &str,
            _urgency: &str,
        ) -> Option<u32> {
            self.next_id += 1;
            let id = self.next_id;
            self.sent.push((id, title.to_string(), body.to_string()));
            Some(id)
        }

        fn close(&mut self, notification_id: u32) {
            self.closed.push(notification_id);
        }
    }

    fn base_snapshot() -> TelemetrySnapshot {
        let mut engine = CollectorEngine::new();
        let mut snap = engine.sample();
        snap.cpu.total_pct = 10.0;
        snap.gpu.available = true;
        snap.gpu.usage_pct = 5.0;
        snap.ram.used_pct = 40.0;
        snap.sensors.hottest_temp_c = Some(45.0);
        snap.battery.present = true;
        snap.battery.ac_online = true;
        snap.battery.capacity_pct = 80.0;
        snap
    }

    #[test]
    fn auto_removes_on_recovery_when_keep_is_false() {
        let mut mgr = NotificationManager::new(MockSink::default());
        let cfg = NotificationConfig {
            enabled: true,
            keep_after_recovery: false,
            cpu_threshold: Some(85.0),
            gpu_threshold: None,
            ram_threshold: None,
            temp_threshold: None,
            battery_low_threshold: None,
            streak_required: 2,
        };

        let mut snap = base_snapshot();
        snap.cpu.total_pct = 92.0;

        // First sample doesn't fire yet (streak=1 < 2)
        assert!(mgr.evaluate(&snap, &cfg).is_empty());
        assert_eq!(mgr.sink.sent.len(), 0);

        // Second sample fires notification #1
        assert_eq!(mgr.evaluate(&snap, &cfg).len(), 1);
        assert_eq!(mgr.sink.sent.len(), 1);
        assert!(mgr.sink.closed.is_empty());

        // Recovery dismisses notification #1
        snap.cpu.total_pct = 40.0;
        assert!(mgr.evaluate(&snap, &cfg).is_empty());
        assert_eq!(mgr.sink.closed, vec![1]);
    }

    #[test]
    fn keeps_notification_on_recovery_and_terminate_when_enabled() {
        let mut mgr = NotificationManager::new(MockSink::default());
        let cfg = NotificationConfig {
            enabled: true,
            keep_after_recovery: true,
            cpu_threshold: Some(80.0),
            gpu_threshold: None,
            ram_threshold: None,
            temp_threshold: None,
            battery_low_threshold: None,
            streak_required: 1,
        };

        let mut snap = base_snapshot();
        snap.cpu.total_pct = 95.0;
        assert_eq!(mgr.evaluate(&snap, &cfg).len(), 1);
        assert_eq!(mgr.sink.sent.len(), 1);

        // Recovering does NOT close notification #1
        snap.cpu.total_pct = 20.0;
        assert!(mgr.evaluate(&snap, &cfg).is_empty());
        assert!(mgr.sink.closed.is_empty());

        // Trigger again and terminate while active: still NOT closed when keep_after_recovery=true
        snap.cpu.total_pct = 96.0;
        assert_eq!(mgr.evaluate(&snap, &cfg).len(), 1);
        mgr.will_terminate();
        assert!(mgr.sink.closed.is_empty());
    }
}
