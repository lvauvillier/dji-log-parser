use binrw::binread;
use serde::Serialize;
#[cfg(target_arch = "wasm32")]
use tsify_next::Tsify;

use crate::utils::sub_byte_field;
use num_enum::FromPrimitive;

#[binread]
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
#[br(little)]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
pub struct SmartBattery {
    pub useful_time: u16,
    pub go_home_time: u16,
    pub land_time: u16,
    pub go_home_battery: u16,
    pub land_battery: u16,
    /// Radius in which the aircraft can fly and still return home, in meters: the flight time
    /// left multiplied by a fixed speed (3.5 to 4.25 m/s) on the aircraft up to the Phantom 4 Pro,
    /// Inspire 2 and Mavic Pro. On more recent aircraft (Mavic 2 and Air, Mini 2, Air 2S,
    /// Matrice 350…), it follows the current instead and its meaning isn't known
    pub safe_fly_radius: f32,
    /// Current drawn from the battery: in milliamperes in most logs, in milliampere-hours per
    /// second (milliamperes / 3600) in the oldest ones (Phantom 3, Inspire 1, Phantom 4)
    pub current: f32,
    /// Bits of the battery warnings. Bits 0 to 3 are checked on the logs, the others are named
    /// after the DJI SDK, without logs that confirm them:
    /// - 0: the charge reached `low_warning`
    /// - 1: the charge reached `serious_low_warning`
    /// - 2: the charge reached `go_home_battery`, needed to return home
    /// - 3: the charge reached `land_battery`, needed to land
    /// - 4 and 5: voltage too low, return home or land
    /// - 6: cell error
    /// - 7: communication error
    /// - 8: voltage too low, landing needed
    /// - 9: voltage too low because of the temperature
    /// - 10: battery not ready
    /// - 11: first charge not full
    /// - 12: output power limited
    /// - 13 and 14: dangerous battery
    pub status: u32,
    /// Indicates if the low battery warning is on: the charge reached `low_warning`
    #[br(calc(status & 0x01 != 0))]
    pub is_low_warning: bool,
    /// Indicates if the critical battery warning is on: the charge reached `serious_low_warning`
    #[br(calc(status & 0x02 != 0))]
    pub is_serious_low_warning: bool,
    /// Indicates if the charge reached `go_home_battery`, the battery needed to return home
    #[br(calc(status & 0x04 != 0))]
    pub is_go_home_battery_reached: bool,
    /// Indicates if the charge reached `land_battery`, the battery needed to land
    #[br(calc(status & 0x08 != 0))]
    pub is_land_battery_reached: bool,
    #[br(map = |x: u8| BatteryGoHomeStatus::from(x))]
    pub go_home_status: BatteryGoHomeStatus,
    pub go_home_countdown: u8,
    /// volts
    #[br(map = |x: u16| x as f32 / 1000.0)]
    pub voltage: f32,
    pub percent: u8,

    #[br(temp)]
    _bitpack1: u8,
    #[br(calc(sub_byte_field(_bitpack1, 0x7F)))]
    pub low_warning: u8,
    #[br(calc(sub_byte_field(_bitpack1, 0x80)))]
    pub low_warning_go_home: u8,

    #[br(temp)]
    _bitpack2: u8,
    #[br(calc(sub_byte_field(_bitpack2, 0x7F)))]
    pub serious_low_warning: u8,
    #[br(calc(sub_byte_field(_bitpack2, 0x80)))]
    pub serious_low_warning_landing: u8,

    pub reserve: u8,
}

#[derive(FromPrimitive, Serialize, Debug, Clone, Copy)]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
#[repr(u8)]
pub enum BatteryGoHomeStatus {
    NonGoHome = 0,
    GoHome = 1,
    GoHomeAlready = 2,
    #[serde(untagged)]
    #[num_enum(catch_all)]
    Unknown(u8),
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::io::Cursor;
    use binrw::BinRead;

    #[test]
    fn values_and_warning_bits() {
        let mut data = [0u8; 30];
        // Status 0x1005: bit 12 is set too, its meaning isn't confirmed
        data[18..22].copy_from_slice(&0x1005u32.to_le_bytes());

        data[10..14].copy_from_slice(&3900f32.to_le_bytes());
        data[14..18].copy_from_slice(&9500f32.to_le_bytes());

        let battery = SmartBattery::read_le(&mut Cursor::new(data)).unwrap();

        assert_eq!(battery.safe_fly_radius, 3900.0);
        assert_eq!(battery.current, 9500.0);
        assert!(battery.is_low_warning);
        assert!(!battery.is_serious_low_warning);
        assert!(battery.is_go_home_battery_reached);
        assert!(!battery.is_land_battery_reached);
    }
}
