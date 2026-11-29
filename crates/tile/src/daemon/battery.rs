//! Warning with a popup when the battery runs low, as `general.low_battery` says.

use std::time::Duration;

use tile_sys::{devices::Battery, notifications::Notification};
use tokio::time::Instant;

use super::Daemon;

/// How often the battery is read.
const CHECK_EVERY: Duration = Duration::from_secs(30);

/// Which warnings have been shown since the battery last charged.
#[derive(Debug, Default)]
pub(super) struct BatteryWatch {
    /// When to read the battery next.
    pub(super) check_at: Option<Instant>,
    low: bool,
    critical: bool,
}

/// A warning to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Warning {
    /// At or below `general.low_battery`.
    Low,
    /// At or below half of it.
    Critical,
}

impl BatteryWatch {
    /// The warning `battery` calls for with `threshold` as the low level, if it hasn't been
    /// shown since the battery last charged. Plugging in clears what was shown.
    fn warning(&mut self, battery: Option<Battery>, threshold: u8) -> Option<Warning> {
        let draining = battery.filter(|b| threshold > 0 && !b.plugged_in && !b.charging);
        let Some(battery) = draining else {
            self.low = false;
            self.critical = false;
            return None;
        };
        if battery.percent <= threshold / 2 && !self.critical {
            self.low = true;
            self.critical = true;
            Some(Warning::Critical)
        } else if battery.percent <= threshold && !self.low {
            self.low = true;
            Some(Warning::Low)
        } else {
            None
        }
    }
}

/// The popup for `warning` about `battery`.
fn notification(warning: Warning, battery: Battery) -> Notification {
    let left = battery.minutes_left.map_or_else(String::new, |m| {
        format!(", about {}h {:02}m", m / 60, m % 60)
    });
    let (title, advice) = match warning {
        Warning::Low => ("Battery low", "Plug in soon."),
        Warning::Critical => ("Battery critically low", "Plug in now."),
    };
    Notification {
        app: "Tile".to_owned(),
        aumid: None,
        title: title.to_owned(),
        body: format!("{}% left{left}. {advice}", battery.percent),
    }
}

impl Daemon {
    /// Reads the battery and shows a warning if it has run low.
    pub(super) fn check_battery(&mut self) {
        self.battery.check_at = Some(Instant::now() + CHECK_EVERY);
        let battery = tile_sys::devices::battery();
        let threshold = self.loaded.config.general.low_battery.min(100);
        let (Some(warning), Some(battery)) = (self.battery.warning(battery, threshold), battery)
        else {
            return;
        };
        tracing::info!("battery at {}%", battery.percent);
        if self.dnd {
            return;
        }
        if let Some(area) = self.notification_area() {
            self.toast.show_own(notification(warning, battery), area);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draining(percent: u8) -> Option<Battery> {
        Some(Battery {
            percent,
            charging: false,
            plugged_in: false,
            minutes_left: Some(75),
        })
    }

    #[test]
    fn warns_once_at_each_level() {
        let mut watch = BatteryWatch::default();
        assert_eq!(watch.warning(draining(50), 20), None);
        assert_eq!(watch.warning(draining(20), 20), Some(Warning::Low));
        assert_eq!(watch.warning(draining(15), 20), None);
        assert_eq!(watch.warning(draining(10), 20), Some(Warning::Critical));
        assert_eq!(watch.warning(draining(5), 20), None);
    }

    #[test]
    fn warns_critical_first_when_already_that_low() {
        let mut watch = BatteryWatch::default();
        assert_eq!(watch.warning(draining(4), 20), Some(Warning::Critical));
        assert_eq!(watch.warning(draining(3), 20), None);
    }

    #[test]
    fn plugging_in_rearms_the_warnings() {
        let mut watch = BatteryWatch::default();
        assert_eq!(watch.warning(draining(18), 20), Some(Warning::Low));
        let charging = Some(Battery {
            plugged_in: true,
            charging: true,
            ..draining(18).unwrap()
        });
        assert_eq!(watch.warning(charging, 20), None);
        assert_eq!(watch.warning(draining(18), 20), Some(Warning::Low));
    }

    #[test]
    fn never_warns_when_off_or_without_a_battery() {
        let mut watch = BatteryWatch::default();
        assert_eq!(watch.warning(draining(1), 0), None);
        assert_eq!(watch.warning(None, 20), None);
    }

    #[test]
    fn says_how_long_is_left() {
        let n = notification(Warning::Low, draining(18).unwrap());
        assert_eq!(n.title, "Battery low");
        assert_eq!(n.body, "18% left, about 1h 15m. Plug in soon.");
    }
}
