use chrono::{DateTime, Utc};
use serde::Serialize;
#[cfg(target_arch = "wasm32")]
use tsify_next::Tsify;

#[derive(Serialize, Debug, Default, Clone)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(target_arch = "wasm32", derive(Tsify))]
pub struct FrameCustom {
    /// Date and time of the frame
    #[cfg_attr(target_arch = "wasm32", tsify(type = "string"))]
    pub date_time: DateTime<Utc>,
    /// Time of the frame in seconds since the first frame: its flight time, or its date and time
    /// on logs without flight time. It never goes back, and keeps the gaps of the missing records.
    pub time: f64,
}
