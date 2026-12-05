//! The panels, as tiles the user can split, move and tab. A panel reads the session and asks for
//! commands; it never changes the session itself nor talks to another panel.

use egui::{Stroke, Ui, WidgetText};
use egui_tiles::{Behavior, SimplificationOptions, TabState, TileId, Tiles, UiResponse};
use flight_commands::{Call, Session};

use crate::theme;
use crate::ui::icons::Icon;
use crate::ui::widgets;
use crate::units::Units;

mod attitude;
pub mod charts;
mod events;
pub use events::kind_label as event_label;
pub mod map;
mod pyramid;
mod states;
mod sticks;
mod telemetry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Map,
    Chart(charts::Chart),
    Telemetry,
    Attitude,
    Events,
}

impl Pane {
    fn title(self) -> &'static str {
        match self {
            Pane::Map => "Map",
            Pane::Chart(chart) => chart.title(),
            Pane::Telemetry => "Telemetry",
            Pane::Attitude => "Attitude",
            Pane::Events => "Events",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Pane::Map => Icon::Map,
            Pane::Chart(charts::Chart::States) => Icon::Lanes,
            Pane::Chart(_) => Icon::Chart,
            Pane::Telemetry => Icon::Gauge,
            Pane::Attitude => Icon::Aircraft,
            Pane::Events => Icon::List,
        }
    }
}

/// The first layout: the map above the charts, in a grid of two columns, and the states on the
/// left; the attitude above telemetry and events on the right
pub fn default_layout() -> egui_tiles::Tree<Pane> {
    let mut tiles = Tiles::default();
    let map = tiles.insert_pane(Pane::Map);
    let charts = charts::Chart::ALL
        .map(|chart| tiles.insert_pane(Pane::Chart(chart)))
        .to_vec();
    let charts = tiles.insert_grid_tile(charts);
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Grid(grid))) =
        tiles.get_mut(charts)
    {
        grid.layout = egui_tiles::GridLayout::Columns(2);
    }
    let telemetry = tiles.insert_pane(Pane::Telemetry);
    let events = tiles.insert_pane(Pane::Events);
    let states = tiles.insert_pane(Pane::Chart(charts::Chart::States));
    let left = tiles.insert_vertical_tile(vec![map, charts, states]);
    let attitude = tiles.insert_pane(Pane::Attitude);
    let tabs = tiles.insert_tab_tile(vec![telemetry, events]);
    let right = tiles.insert_vertical_tile(vec![attitude, tabs]);
    let root = tiles.insert_horizontal_tile(vec![left, right]);
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(linear))) =
        tiles.get_mut(left)
    {
        linear.shares.set_share(map, 1.4);
        linear.shares.set_share(charts, 1.0);
        linear.shares.set_share(states, 0.5);
    }
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(linear))) =
        tiles.get_mut(root)
    {
        linear.shares.set_share(left, 3.0);
        linear.shares.set_share(right, 1.0);
    }
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(linear))) =
        tiles.get_mut(right)
    {
        linear.shares.set_share(attitude, 1.0);
        linear.shares.set_share(tabs, 2.2);
    }
    egui_tiles::Tree::new(egui::Id::unique("panels"), root, tiles)
}

/// What panels see while they draw
pub struct Panels<'a> {
    pub session: &'a Session,
    pub map: &'a mut map::MapView,
    pub charts: &'a mut charts::ChartsView,
    pub units: Units,
    /// Commands the panels ask for, run once the frame is drawn
    pub calls: &'a mut Vec<Call>,
}

impl Behavior<Pane> for Panels<'_> {
    fn pane_ui(&mut self, ui: &mut Ui, _tile_id: TileId, pane: &mut Pane) -> UiResponse {
        if *pane == Pane::Map && self.session.flight().is_some() {
            map::ui(ui, self.map, self.session, self.units, self.calls);
            return UiResponse::None;
        }
        // A chart runs closer to its panel's edges: its axes have room of their own
        let margin = match pane {
            Pane::Chart(_) => egui::Margin {
                left: 6,
                right: 10,
                top: 4,
                bottom: 4,
            },
            _ => egui::Margin::same(12),
        };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            match (pane, self.session.flight()) {
                (Pane::Chart(chart), Some(_)) => charts::ui(
                    ui,
                    self.charts,
                    self.session,
                    self.units,
                    self.calls,
                    *chart,
                ),
                (Pane::Attitude, Some(flight)) => attitude::ui(ui, flight, self.session.playhead()),
                (Pane::Telemetry, Some(flight)) => {
                    telemetry::ui(ui, flight, self.session, self.units)
                }
                (Pane::Events, Some(flight)) => {
                    events::ui(ui, flight, self.session.playhead(), self.calls)
                }
                (pane, Some(_)) => {
                    widgets::placeholder(ui, pane.icon(), pane.title(), "Coming in the viewer v0.1")
                }
                (pane, None) => {
                    widgets::placeholder(ui, pane.icon(), pane.title(), "No flight open")
                }
            }
        });
        UiResponse::None
    }

    fn tab_title_for_pane(&mut self, pane: &Pane) -> WidgetText {
        pane.title().into()
    }

    fn simplification_options(&self) -> SimplificationOptions {
        SimplificationOptions {
            all_panes_must_have_tabs: true,
            ..SimplificationOptions::default()
        }
    }

    fn gap_width(&self, _style: &egui::Style) -> f32 {
        1.0
    }

    fn tab_bar_height(&self, _style: &egui::Style) -> f32 {
        30.0
    }

    fn tab_bar_color(&self, _visuals: &egui::Visuals) -> egui::Color32 {
        theme::bg()
    }

    fn tab_bg_color(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &TabState,
    ) -> egui::Color32 {
        if state.active {
            theme::wash_selected()
        } else {
            egui::Color32::TRANSPARENT
        }
    }

    fn tab_outline_stroke(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        _state: &TabState,
    ) -> Stroke {
        Stroke::NONE
    }

    fn tab_bar_hline_stroke(&self, _visuals: &egui::Visuals) -> Stroke {
        Stroke::new(1.0, theme::line())
    }

    fn tab_text_color(
        &self,
        _visuals: &egui::Visuals,
        _tiles: &Tiles<Pane>,
        _tile_id: TileId,
        state: &TabState,
    ) -> egui::Color32 {
        if state.active {
            theme::ink()
        } else {
            theme::ink_3()
        }
    }

    fn resize_stroke(&self, ui: &Ui, resize_id: egui::Id, state: egui::HighlightState) -> Stroke {
        ui.resize_line_stroke(resize_id, state, Stroke::new(1.0, theme::line()))
    }

    fn drag_preview_color(&self, _visuals: &egui::Visuals) -> egui::Color32 {
        theme::ACCENT.gamma_multiply(0.15)
    }
}
