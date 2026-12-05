//! What a flight records, named in words that apply to any drone: the log formats map their own
//! fields to these channels.

use serde::Serialize;

/// A value recorded over a flight
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[non_exhaustive]
pub enum Channel {
    // Position
    /// Degrees, NaN without position
    Latitude,
    /// Degrees, NaN without position
    Longitude,
    /// Meters above the takeoff point
    HeightAboveTakeoff,
    /// Meters above sea level
    AltitudeMsl,
    /// Meters above the ground measured by the downward sensors, NaN out of their range
    VisionHeight,

    // Motion
    /// Meters per second along an axis
    Velocity(Axis),
    /// Meters per second over the ground
    HorizontalSpeed,
    /// Meters per second, positive up
    VerticalSpeed,
    /// Degrees clockwise from north, NaN when the aircraft doesn't move
    DirectionOfTravel,

    // Attitude
    /// Degrees, yaw clockwise from north in 0–360
    Attitude(Angle),
    /// Degrees, yaw clockwise from north in 0–360
    Gimbal(Angle),

    // Home
    /// Degrees, NaN until the home point is recorded; it can move during a flight
    HomeLatitude,
    /// Degrees, NaN until the home point is recorded
    HomeLongitude,
    /// Meters, horizontal
    DistanceToHome,
    /// Meters, horizontal, since the start of the log
    DistanceTraveled,

    // Batteries
    Battery(BatteryId, BatteryChannel),

    // Remote
    /// From -1 to 1
    Stick(Stick),
    /// Percent
    Signal(Link),

    // Navigation
    Satellites,
    /// From 0 (no position) to 5
    PositionQuality,
    Rtk(RtkChannel),

    // Environment
    /// Meters per second
    WindSpeed,

    // Obstacles
    /// Meters to the nearest obstacle, NaN out of range
    Obstacle(Direction),

    // States
    FlightMode,
    GoHomeStatus,
    MotorsOn,
    OnGround,
    GimbalMode,
    RemoteModeSwitch,
    PositionSource,
    RtkSolution,
    /// The direction the wind comes from
    WindDirection,
    Flag(Flag),

    /// Computed from other channels when the model is built
    Derived(Derived),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Axis {
    North,
    East,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Angle {
    Pitch,
    Roll,
    Yaw,
}

/// The whole battery, or one of the packs of a drone with two
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum BatteryId {
    Total,
    Pack(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum BatteryChannel {
    /// Percent
    ChargeLevel,
    /// Volts
    Voltage,
    /// Amperes, positive when discharging
    Current,
    /// Degrees Celsius
    Temperature,
    /// Milliampere-hours left
    RemainingCapacity,
    /// Volts of a cell, from 1
    CellVoltage(u8),
    /// Volts between the highest and the lowest cell
    CellDeviation,
}

/// The sticks, named after what they do in the usual mode 2
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Stick {
    /// Right stick, horizontal
    Roll,
    /// Right stick, vertical
    Pitch,
    /// Left stick, vertical
    Throttle,
    /// Left stick, horizontal
    Yaw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Link {
    /// From the remote to the aircraft
    Uplink,
    /// From the aircraft to the remote
    Downlink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum RtkChannel {
    /// Meters, standard deviation
    LatitudeDeviation,
    /// Meters, standard deviation
    LongitudeDeviation,
    /// Meters, standard deviation
    AltitudeDeviation,
    Satellites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Direction {
    Front,
    Back,
    Left,
    Right,
    Up,
    Down,
}

/// Conditions the aircraft reports as on or off
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Flag {
    CompassError,
    Vibrating,
    OutOfLimit,
    MotorBlocked,
    NotEnoughForce,
    LowBattery,
    CriticalBattery,
    AvoidingObstacle,
    Braking,
    NearDistanceLimit,
    NearHeightLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub enum Derived {
    /// Meters per second, horizontal and vertical
    Speed3d,
    /// Watts drawn from the battery
    BatteryPower,
    /// Watt-hours drawn since the start of the log
    EnergyUsed,
}

/// What a channel measures, to show it in the user's units
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Quantity {
    /// Degrees of latitude or longitude
    Coordinate,
    /// Meters
    Length,
    /// Meters per second
    Speed,
    /// Degrees
    Angle,
    /// Volts
    Voltage,
    /// Amperes
    Current,
    /// Degrees Celsius
    Temperature,
    /// Milliampere-hours
    Charge,
    /// Watts
    Power,
    /// Watt-hours
    Energy,
    Percent,
    Count,
    /// A value from a list: flight mode, status
    State,
}

impl Quantity {
    /// The unit values are stored in
    pub fn unit(self) -> &'static str {
        match self {
            Quantity::Coordinate | Quantity::Angle => "°",
            Quantity::Length => "m",
            Quantity::Speed => "m/s",
            Quantity::Voltage => "V",
            Quantity::Current => "A",
            Quantity::Temperature => "°C",
            Quantity::Charge => "mAh",
            Quantity::Power => "W",
            Quantity::Energy => "Wh",
            Quantity::Percent => "%",
            Quantity::Count | Quantity::State => "",
        }
    }
}

/// How a channel is stored and read
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ChannelKind {
    /// One value per frame, interpolated between frames
    Sampled,
    /// A value that holds until the next change
    State,
}

/// How to show and read a channel
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelInfo {
    pub quantity: Quantity,
    pub kind: ChannelKind,
    /// Decimals shown
    pub precision: u8,
    /// An angle that wraps at 360°: interpolated the short way round
    pub wraps: bool,
}

impl Channel {
    pub fn info(&self) -> ChannelInfo {
        use Channel::*;
        let (quantity, precision) = match self {
            Latitude | Longitude | HomeLatitude | HomeLongitude => (Quantity::Coordinate, 7),
            HeightAboveTakeoff | AltitudeMsl | VisionHeight | DistanceToHome | DistanceTraveled => {
                (Quantity::Length, 1)
            }
            Velocity(_) | HorizontalSpeed | VerticalSpeed | WindSpeed => (Quantity::Speed, 1),
            DirectionOfTravel | Attitude(_) | Gimbal(_) => (Quantity::Angle, 1),
            Battery(_, channel) => match channel {
                BatteryChannel::ChargeLevel => (Quantity::Percent, 0),
                BatteryChannel::Voltage => (Quantity::Voltage, 2),
                BatteryChannel::CellVoltage(_) | BatteryChannel::CellDeviation => {
                    (Quantity::Voltage, 3)
                }
                BatteryChannel::Current => (Quantity::Current, 1),
                BatteryChannel::Temperature => (Quantity::Temperature, 1),
                BatteryChannel::RemainingCapacity => (Quantity::Charge, 0),
            },
            Stick(_) => (Quantity::Percent, 2),
            Signal(_) => (Quantity::Percent, 0),
            Satellites | PositionQuality => (Quantity::Count, 0),
            Rtk(RtkChannel::Satellites) => (Quantity::Count, 0),
            Rtk(_) => (Quantity::Length, 3),
            Obstacle(_) => (Quantity::Length, 1),
            Derived(self::Derived::Speed3d) => (Quantity::Speed, 1),
            Derived(self::Derived::BatteryPower) => (Quantity::Power, 0),
            Derived(self::Derived::EnergyUsed) => (Quantity::Energy, 2),
            FlightMode | GoHomeStatus | MotorsOn | OnGround | GimbalMode | RemoteModeSwitch
            | PositionSource | RtkSolution | WindDirection | Flag(_) => (Quantity::State, 0),
        };
        let kind = if quantity == Quantity::State {
            ChannelKind::State
        } else {
            ChannelKind::Sampled
        };
        let wraps = matches!(
            self,
            DirectionOfTravel | Attitude(self::Angle::Yaw) | Gimbal(self::Angle::Yaw)
        );
        ChannelInfo {
            quantity,
            kind,
            precision,
            wraps,
        }
    }

    /// Stable id for commands and exports, in snake case: `height_above_takeoff`,
    /// `battery_1_cell_3_voltage`, `flag_compass_error`
    pub fn id(&self) -> String {
        let label = match self {
            Channel::Flag(_) => format!("flag {}", self.label()),
            Channel::Attitude(_) => format!("attitude {}", self.label()),
            Channel::Derived(_) => self.label().replace("3D", "3d"),
            _ => self.label(),
        };
        let mut id = String::new();
        let mut previous: Option<char> = None;
        for c in label.chars() {
            if c.is_alphanumeric() {
                // Words of the flags are in camel case: CompassError
                if c.is_uppercase() && previous.is_some_and(|p| p.is_lowercase()) {
                    id.push('_');
                }
                id.extend(c.to_lowercase());
            } else if !id.is_empty() && !id.ends_with('_') {
                id.push('_');
            }
            previous = Some(c);
        }
        id.trim_end_matches('_').to_owned()
    }

    /// Name shown to people, without the unit
    pub fn label(&self) -> String {
        use Channel::*;
        match self {
            Latitude => "Latitude".into(),
            Longitude => "Longitude".into(),
            HeightAboveTakeoff => "Height above takeoff".into(),
            AltitudeMsl => "Altitude".into(),
            VisionHeight => "Vision height".into(),
            Velocity(Axis::North) => "Velocity north".into(),
            Velocity(Axis::East) => "Velocity east".into(),
            HorizontalSpeed => "Horizontal speed".into(),
            VerticalSpeed => "Vertical speed".into(),
            DirectionOfTravel => "Direction of travel".into(),
            Attitude(angle) => format!("{angle:?}"),
            Gimbal(angle) => format!("Gimbal {}", format!("{angle:?}").to_lowercase()),
            HomeLatitude => "Home latitude".into(),
            HomeLongitude => "Home longitude".into(),
            DistanceToHome => "Distance to home".into(),
            DistanceTraveled => "Distance traveled".into(),
            Battery(id, channel) => {
                let channel = match channel {
                    BatteryChannel::ChargeLevel => "charge level".into(),
                    BatteryChannel::Voltage => "voltage".into(),
                    BatteryChannel::Current => "current".into(),
                    BatteryChannel::Temperature => "temperature".into(),
                    BatteryChannel::RemainingCapacity => "remaining capacity".into(),
                    BatteryChannel::CellVoltage(cell) => format!("cell {cell} voltage"),
                    BatteryChannel::CellDeviation => "cell deviation".into(),
                };
                match id {
                    BatteryId::Total => format!("Battery {channel}"),
                    BatteryId::Pack(pack) => format!("Battery {pack} {channel}"),
                }
            }
            Stick(stick) => format!("{stick:?} stick"),
            Signal(Link::Uplink) => "Uplink signal".into(),
            Signal(Link::Downlink) => "Downlink signal".into(),
            Satellites => "Satellites".into(),
            PositionQuality => "Position quality".into(),
            Rtk(RtkChannel::LatitudeDeviation) => "RTK latitude deviation".into(),
            Rtk(RtkChannel::LongitudeDeviation) => "RTK longitude deviation".into(),
            Rtk(RtkChannel::AltitudeDeviation) => "RTK altitude deviation".into(),
            Rtk(RtkChannel::Satellites) => "RTK satellites".into(),
            WindSpeed => "Wind speed".into(),
            Obstacle(direction) => format!("Obstacle {}", format!("{direction:?}").to_lowercase()),
            FlightMode => "Flight mode".into(),
            GoHomeStatus => "Go home status".into(),
            MotorsOn => "Motors on".into(),
            OnGround => "On ground".into(),
            GimbalMode => "Gimbal mode".into(),
            RemoteModeSwitch => "Mode switch".into(),
            PositionSource => "Position source".into(),
            RtkSolution => "RTK solution".into(),
            WindDirection => "Wind direction".into(),
            Flag(flag) => format!("{flag:?}"),
            Derived(self::Derived::Speed3d) => "3D speed".into(),
            Derived(self::Derived::BatteryPower) => "Battery power".into(),
            Derived(self::Derived::EnergyUsed) => "Energy used".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_snake_case() {
        assert_eq!(Channel::HeightAboveTakeoff.id(), "height_above_takeoff");
        assert_eq!(
            Channel::Battery(BatteryId::Pack(1), BatteryChannel::CellVoltage(3)).id(),
            "battery_1_cell_3_voltage"
        );
        assert_eq!(Channel::Flag(Flag::CompassError).id(), "flag_compass_error");
        assert_eq!(Channel::Attitude(Angle::Yaw).id(), "attitude_yaw");
        assert_eq!(Channel::Derived(Derived::Speed3d).id(), "3d_speed");
    }
}
