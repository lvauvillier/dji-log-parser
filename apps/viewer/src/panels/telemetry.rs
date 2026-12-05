//! Values at the playhead and the totals of the flight

use egui::Ui;
use flight_commands::Session;
use flight_model::{BatteryChannel, BatteryId, Channel, FlightLog, Quantity};

use crate::theme;
use crate::ui::widgets;
use crate::units::Units;

pub fn ui(ui: &mut Ui, flight: &FlightLog, session: &Session, units: Units) {
    let t = session.playhead();
    let at = |channel| flight.value_at(channel, t);
    egui::ScrollArea::vertical().show(ui, |ui| {
        widgets::section_label(ui, "At the playhead");
        ui.add_space(8.0);
        let battery = Channel::Battery(BatteryId::Total, BatteryChannel::ChargeLevel);
        let now = [
            (Channel::HeightAboveTakeoff, "Height", 1),
            (Channel::HorizontalSpeed, "Speed", 1),
            (Channel::VerticalSpeed, "Vertical speed", 1),
            (Channel::DistanceToHome, "Distance to home", 0),
            (battery, "Battery", 0),
            (Channel::Satellites, "Satellites", 0),
        ];
        let now: Vec<Readout> = now
            .into_iter()
            .map(|(channel, label, precision)| {
                let quantity = channel.info().quantity;
                Readout {
                    color: Some(theme::channel_color(channel)),
                    label,
                    value: at(channel).map(|v| units.convert(quantity, v)),
                    precision,
                    unit: units.unit(quantity),
                }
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
            (
                "Max height",
                summary
                    .max_height
                    .map(|m| units.convert(Quantity::Length, m)),
                0,
                units.unit(Quantity::Length),
            ),
            (
                "Distance",
                summary.distance_traveled.map(|m| units.distance(m).0),
                2,
                units.distance(0.0).1,
            ),
            (
                "Max speed",
                summary
                    .max_horizontal_speed
                    .map(|v| units.convert(Quantity::Speed, v)),
                1,
                units.unit(Quantity::Speed),
            ),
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
