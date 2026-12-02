use serde::Serialize;

use crate::record::smart_battery::BatteryGoHomeStatus;

use crate::record::smart_battery_group::{SmartBatteryDynamic, SmartBatteryStatic};
#[cfg(target_arch = "wasm32")]
use tsify_next::Tsify;

#[derive(Serialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
pub struct FrameBattery {
    /// Battery charge level in percentage
    pub charge_level: u8,
    /// Battery voltage
    pub voltage: f32,
    /// Battery current
    pub current: f32,
    /// Current battery capacity
    pub current_capacity: u32,
    /// Full battery capacity
    pub full_capacity: u32,
    /// Number of battery cells
    pub cell_num: u8,
    /// Indicates if cell voltage is derived from global voltage
    pub is_cell_voltage_estimated: bool,
    /// Cell voltages
    pub cell_voltages: Vec<f32>,
    /// Deviation in cell voltages
    pub cell_voltage_deviation: f32,
    /// Maximum deviation in cell voltages
    pub max_cell_voltage_deviation: f32,
    /// Battery temperature
    pub temperature: f32,
    /// Minimum battery temperature
    pub min_temperature: f32,
    /// Maximum battery temperature
    pub max_temperature: f32,
    /// Flight time left, in seconds
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub useful_time: Option<u16>,
    /// Time needed to return home, in seconds
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub go_home_time: Option<u16>,
    /// Time needed to land, in seconds
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub land_time: Option<u16>,
    /// Battery needed to return home, in percentage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub go_home_battery: Option<u16>,
    /// Battery needed to land, in percentage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub land_battery: Option<u16>,
    /// Low battery warning threshold, in percentage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub low_warning: Option<u8>,
    /// Critical battery warning threshold, in percentage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub serious_low_warning: Option<u8>,
    /// Status bits of the battery: bit 0 is the low warning, bit 1 the critical warning, bit 2 is
    /// set when the charge reached `go_home_battery` and bit 3 when it reached `land_battery`. See
    /// [`SmartBattery::status`](crate::record::smart_battery::SmartBattery::status) for the others
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub status: Option<u32>,
    /// Indicates if the charge reached `low_warning` (bit 0 of the status)
    pub is_low_warning: bool,
    /// Indicates if the charge reached `serious_low_warning` (bit 1 of the status)
    pub is_serious_low_warning: bool,
    /// Indicates if the charge reached `go_home_battery`, needed to return home (bit 2 of the
    /// status)
    pub is_go_home_battery_reached: bool,
    /// Indicates if the charge reached `land_battery`, needed to land (bit 3 of the status)
    pub is_land_battery_reached: bool,
    /// Return home status of the battery
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub go_home_status: Option<BatteryGoHomeStatus>,
    /// Countdown before the return home, in seconds, none when there is no countdown
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub go_home_countdown: Option<u8>,
    /// Indicates if the aircraft returns home at the low battery warning
    pub low_warning_go_home: bool,
    /// Indicates if the aircraft lands at the critical battery warning
    pub serious_low_warning_landing: bool,
    /// Number of charge cycles of the battery
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub cycle_count: Option<u16>,
    /// Remaining life of the battery, in percentage, none when the log doesn't record it
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub life: Option<u8>,
}

/// One battery of a drone with several batteries, the others values of the frame being the total
/// of all batteries.
#[derive(Serialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
pub struct FrameBatteryPack {
    /// Battery charge level in percentage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub charge_level: Option<u8>,
    /// Battery voltage
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub voltage: Option<f32>,
    /// Battery current
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub current: Option<f32>,
    /// Current battery capacity
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub current_capacity: Option<u32>,
    /// Full battery capacity
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub full_capacity: Option<u32>,
    /// Battery temperature
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub temperature: Option<f32>,
    /// Cell voltages, in the logs with the cells of this battery
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub cell_voltages: Option<Vec<f32>>,
    /// Number of charge cycles of the battery
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub cycle_count: Option<u16>,
    /// Remaining life of the battery, in percentage, none when the log doesn't record it
    #[cfg_attr(target_arch = "wasm32", tsify(optional))]
    pub life: Option<u8>,
}

impl FrameBatteryPack {
    pub(crate) fn update(&mut self, battery: &SmartBatteryDynamic) {
        self.charge_level = Some(battery.capacity_percent);
        self.voltage = Some(battery.current_voltage);
        self.current = Some(battery.current_current);
        self.current_capacity = Some(battery.remained_capacity);
        self.full_capacity = Some(battery.full_capacity);
        self.temperature = Some(battery.temperature);
    }

    pub(crate) fn update_static(&mut self, battery: &SmartBatteryStatic) {
        self.cycle_count = Some(battery.loop_times);
        self.life = valid_life(battery.battery_life);
    }
}

/// Remaining life of a battery, in percentage: 0 when the log doesn't record it (Phantom 4 Pro,
/// Mini 4 Pro…), and values above 100 aren't percentages
pub(crate) fn valid_life(life: u8) -> Option<u8> {
    (1..=100).contains(&life).then_some(life)
}
