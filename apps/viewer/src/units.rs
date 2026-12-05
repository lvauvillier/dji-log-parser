//! The units values are shown in, chosen in the settings: the model keeps SI units, the viewer
//! converts them when it shows them. The choices are those of the DJI apps.

use flight_model::Quantity;
use serde::{Deserialize, Serialize};

const FEET_PER_METER: f64 = 3.280_84;
const MPH_PER_METER_PER_SECOND: f64 = 2.236_94;
const KMH_PER_METER_PER_SECOND: f64 = 3.6;
const METERS_PER_MILE: f64 = 1_609.344;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Units {
    /// Meters, meters per second
    #[default]
    Metric,
    /// Meters, kilometers per hour
    MetricKmh,
    /// Feet, miles per hour, degrees Fahrenheit
    Imperial,
}

impl Units {
    pub const ALL: [Units; 3] = [Units::Metric, Units::MetricKmh, Units::Imperial];

    pub fn label(self) -> &'static str {
        match self {
            Units::Metric => "Metric, m/s",
            Units::MetricKmh => "Metric, km/h",
            Units::Imperial => "Imperial",
        }
    }

    /// A value stored in its SI unit, in the unit shown
    pub fn convert(self, quantity: Quantity, value: f64) -> f64 {
        match (self, quantity) {
            (Units::Imperial, Quantity::Length) => value * FEET_PER_METER,
            (Units::Imperial, Quantity::Speed) => value * MPH_PER_METER_PER_SECOND,
            (Units::Imperial, Quantity::Temperature) => value * 9.0 / 5.0 + 32.0,
            (Units::MetricKmh, Quantity::Speed) => value * KMH_PER_METER_PER_SECOND,
            _ => value,
        }
    }

    /// The unit a quantity is shown in
    pub fn unit(self, quantity: Quantity) -> &'static str {
        match (self, quantity) {
            (Units::Imperial, Quantity::Length) => "ft",
            (Units::Imperial, Quantity::Speed) => "mph",
            (Units::Imperial, Quantity::Temperature) => "°F",
            (Units::MetricKmh, Quantity::Speed) => "km/h",
            _ => quantity.unit(),
        }
    }

    /// A long distance, in kilometers or miles, and its unit
    pub fn distance(self, meters: f64) -> (f64, &'static str) {
        match self {
            Units::Imperial => (meters / METERS_PER_MILE, "mi"),
            Units::Metric | Units::MetricKmh => (meters / 1000.0, "km"),
        }
    }

    /// From the name given at launch, for screenshots: metric, kmh or imperial
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "no launch options on the web")
    )]
    pub fn from_name(name: &str) -> Option<Units> {
        match name {
            "metric" => Some(Units::Metric),
            "kmh" => Some(Units::MetricKmh),
            "imperial" => Some(Units::Imperial),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_converted_from_si() {
        let feet = Units::Imperial.convert(Quantity::Length, 100.0);
        assert!((feet - 328.084).abs() < 1e-6);
        let kmh = Units::MetricKmh.convert(Quantity::Speed, 10.0);
        assert!((kmh - 36.0).abs() < 1e-9);
        assert_eq!(Units::Imperial.convert(Quantity::Temperature, 100.0), 212.0);
        assert_eq!(Units::Imperial.convert(Quantity::Percent, 50.0), 50.0);
        assert_eq!(Units::Metric.unit(Quantity::Speed), "m/s");
        assert_eq!(Units::Imperial.distance(1609.344), (1.0, "mi"));
    }
}
