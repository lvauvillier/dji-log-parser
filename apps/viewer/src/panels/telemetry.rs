//! Values at the playhead and the totals of the flight

use egui::Ui;
use flight_commands::Session;
use flight_model::{BatteryChannel, BatteryId, Channel, FlightLog};

use crate::theme;
use crate::ui::widgets;

pub fn ui(ui: &mut Ui, flight: &FlightLog, session: &Session) {
    let t = session.playhead();
    let at = |channel| flight.value_at(channel, t);
    egui::ScrollArea::vertical().show(ui, |ui| {
        widgets::section_label(ui, "At the playhead");
        ui.add_space(8.0);
        let battery = Channel::Battery(BatteryId::Total, BatteryChannel::ChargeLevel);
        let now = [
            (Channel::HeightAboveTakeoff, "Height", 1, "m"),
            (Channel::HorizontalSpeed, "Speed", 1, "m/s"),
            (Channel::VerticalSpeed, "Vertical speed", 1, "m/s"),
            (Channel::DistanceToHome, "Distance to home", 0, "m"),
            (battery, "Battery", 0, "%"),
            (Channel::Satellites, "Satellites", 0, ""),
        ];
        let now: Vec<Readout> = now
            .into_iter()
            .map(|(channel, label, precision, unit)| Readout {
                color: Some(theme::channel_color(channel)),
                label,
                value: at(channel),
                precision,
                unit,
            })
            .collect();
        let mode = flight.state_at(Channel::FlightMode, t);
        if let Some(mode) = mode {
            let color = theme::state_color(Channel::FlightMode, mode);
            widgets::text_readout(ui, color, "Flight mode", &mode.label, "");
            ui.add_space(14.0);
        }
        grid(ui, "now", &now);

        ui.add_space(20.0);
        widgets::section_label(ui, "Flight");
        ui.add_space(8.0);
        let summary = &flight.summary;
        let totals = [
            ("Duration", Some(summary.duration / 60.0), 1, "min"),
            ("Air time", summary.air_time.map(|s| s / 60.0), 1, "min"),
            ("Max height", summary.max_height, 0, "m"),
            (
                "Distance",
                summary.distance_traveled.map(|m| m / 1000.0),
                2,
                "km",
            ),
            ("Max speed", summary.max_horizontal_speed, 1, "m/s"),
            ("Charge used", summary.charge_used, 0, "%"),
        ];
        let totals: Vec<Readout> = totals
            .into_iter()
            .map(|(label, value, precision, unit)| Readout {
                color: None,
                label,
                value,
                precision,
                unit,
            })
            .collect();
        grid(ui, "flight", &totals);
    });
}

struct Readout {
    color: Option<egui::Color32>,
    label: &'static str,
    value: Option<f64>,
    precision: usize,
    unit: &'static str,
}

/// Values two by two
fn grid(ui: &mut Ui, id: &str, values: &[Readout]) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([24.0, 14.0])
        .show(ui, |ui| {
            for row in values.chunks(2) {
                for r in row {
                    widgets::value_readout(ui, r.color, r.label, r.value, r.precision, r.unit);
                }
                ui.end_row();
            }
        });
}
