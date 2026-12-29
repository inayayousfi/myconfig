//! When a low battery is worth a warning.
use std::time::Duration;

/// The warnings start below this percentage.
const LOW: u8 = 20;
/// Below this percentage they come more often.
const VERY_LOW: u8 = 10;
const LOW_INTERVAL: Duration = Duration::from_secs(120);
const VERY_LOW_INTERVAL: Duration = Duration::from_secs(60);

/// UPower's states of a battery that gains charge, is full, or waits to be charged.
const CHARGING: u32 = 1;
const FULL: u32 = 4;
const PENDING_CHARGE: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub present: bool,
    /// Whether the battery gains charge or keeps it.
    pub fed: bool,
    pub percentage: u8,
}

impl Reading {
    /// Reads what `busctl get-property` prints for `IsPresent`, `State` and `Percentage`:
    /// one value per line, each after the letter of its type.
    pub fn parse(text: &str) -> Option<Self> {
        let mut values = text
            .lines()
            .filter_map(|line| line.split_once(' ').map(|(_, value)| value.trim()));
        let present = values.next()? == "true";
        let state: u32 = values.next()?.parse().ok()?;
        let percentage: f64 = values.next()?.parse().ok()?;
        Some(Self {
            present,
            fed: [CHARGING, FULL, PENDING_CHARGE].contains(&state),
            percentage: percentage.clamp(0.0, 100.0) as u8,
        })
    }

    pub fn low(&self) -> bool {
        !self.fed && self.percentage < LOW
    }
}

/// Counts the time since the last warning.
#[derive(Debug, Default)]
pub struct Reminder {
    /// `None` while the battery is not low, so the next low reading warns at once.
    since: Option<Duration>,
}

impl Reminder {
    /// Whether to warn now, `elapsed` after the previous reading.
    pub fn due(&mut self, reading: &Reading, elapsed: Duration) -> bool {
        if !reading.low() {
            self.since = None;
            return false;
        }
        let interval = if reading.percentage < VERY_LOW {
            VERY_LOW_INTERVAL
        } else {
            LOW_INTERVAL
        };
        let since = self.since.map(|since| since + elapsed);
        let due = since.is_none_or(|since| since >= interval);
        self.since = if due { Some(Duration::ZERO) } else { since };
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(state: u32, percentage: &str) -> Reading {
        Reading::parse(&format!("b true\nu {state}\nd {percentage}\n")).unwrap()
    }

    /// The minutes at which a warning shows while the battery stays as `reading` says.
    fn warnings(reminder: &mut Reminder, reading: Reading, minutes: u32) -> Vec<f32> {
        (0..minutes * 2)
            .filter_map(|half| {
                reminder
                    .due(&reading, Duration::from_secs(30))
                    .then_some(half as f32 / 2.0)
            })
            .collect()
    }

    const DISCHARGING: u32 = 2;

    #[test]
    fn warnings_repeat_below_20_percent_and_faster_below_10() {
        let mut reminder = Reminder::default();
        assert_eq!(warnings(&mut reminder, reading(DISCHARGING, "20"), 5), []);
        assert_eq!(
            warnings(&mut reminder, reading(DISCHARGING, "19.8"), 5),
            [0.0, 2.0, 4.0]
        );
        let mut reminder = Reminder::default();
        assert_eq!(
            warnings(&mut reminder, reading(DISCHARGING, "9"), 3),
            [0.0, 1.0, 2.0]
        );
    }

    #[test]
    fn a_charger_stops_the_warnings_and_unplugging_warns_at_once() {
        let mut reminder = Reminder::default();
        assert!(reminder.due(&reading(DISCHARGING, "15"), Duration::ZERO));
        for state in [CHARGING, PENDING_CHARGE] {
            assert_eq!(warnings(&mut reminder, reading(state, "15"), 10), []);
        }
        assert!(reminder.due(&reading(DISCHARGING, "15"), Duration::from_secs(30)));
    }

    #[test]
    fn a_desktop_has_no_battery() {
        assert!(!Reading::parse("b false\nu 0\nd 0\n").unwrap().present);
        assert_eq!(Reading::parse(""), None);
    }
}
