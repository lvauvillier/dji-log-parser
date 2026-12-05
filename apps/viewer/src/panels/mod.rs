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

/// A panel. Saved by its id (`map`, `chart_height`), never by its place in the enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Pane {
    Map,
    Chart(charts::Chart),
    Telemetry,
    Attitude,
    Events,
    /// Saved by a newer version, or no longer there: dropped from the layout
    Unknown,
}

/// The panels the user can add, by group
pub const CATALOG: [(&str, &[Pane]); 4] = [
    ("Map", &[Pane::Map]),
    (
        "Charts",
        &[
            Pane::Chart(charts::Chart::Height),
            Pane::Chart(charts::Chart::Speed),
            Pane::Chart(charts::Chart::Battery),
            Pane::Chart(charts::Chart::DistanceToHome),
            Pane::Chart(charts::Chart::States),
        ],
    ),
    ("Instruments", &[Pane::Attitude, Pane::Telemetry]),
    ("Lists", &[Pane::Events]),
];

impl Pane {
    pub fn title(self) -> &'static str {
        match self {
            Pane::Map => "Map",
            Pane::Chart(chart) => chart.title(),
            Pane::Telemetry => "Telemetry",
            Pane::Attitude => "Attitude",
            Pane::Events => "Events",
            Pane::Unknown => "Unknown",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Pane::Map => Icon::Map,
            Pane::Chart(charts::Chart::States) => Icon::Lanes,
            Pane::Chart(_) => Icon::Chart,
            Pane::Telemetry => Icon::Gauge,
            Pane::Attitude => Icon::Aircraft,
            Pane::Events => Icon::List,
            Pane::Unknown => Icon::Warning,
        }
    }

    /// The id it is saved by
    pub fn id(self) -> &'static str {
        match self {
            Pane::Map => "map",
            Pane::Chart(charts::Chart::Height) => "chart_height",
            Pane::Chart(charts::Chart::Speed) => "chart_speed",
            Pane::Chart(charts::Chart::Battery) => "chart_battery",
            Pane::Chart(charts::Chart::DistanceToHome) => "chart_distance_to_home",
            Pane::Chart(charts::Chart::States) => "chart_states",
            Pane::Telemetry => "telemetry",
            Pane::Attitude => "attitude",
            Pane::Events => "events",
            Pane::Unknown => "unknown",
        }
    }
}

impl From<String> for Pane {
    fn from(id: String) -> Self {
        CATALOG
            .iter()
            .flat_map(|(_, panes)| panes.iter())
            .copied()
            .find(|pane| pane.id() == id)
            .unwrap_or(Pane::Unknown)
    }
}

impl From<Pane> for String {
    fn from(pane: Pane) -> Self {
        pane.id().to_owned()
    }
}

/// A layout the app has ready
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    Flight,
    Charts,
    Map,
}

impl Template {
    pub const ALL: [Template; 3] = [Template::Flight, Template::Charts, Template::Map];

    pub fn title(self) -> &'static str {
        match self {
            Template::Flight => "Flight",
            Template::Charts => "Charts",
            Template::Map => "Map",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Template::Flight => "Map, charts, attitude and telemetry",
            Template::Charts => "Every chart, with the states below",
            Template::Map => "A large map, with telemetry and events",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Template::Flight => Icon::Aircraft,
            Template::Charts => Icon::Chart,
            Template::Map => Icon::Map,
        }
    }

    /// The tree of tiles, under `id`
    pub fn tree(self, id: egui::Id) -> egui_tiles::Tree<Pane> {
        let mut tiles = Tiles::default();
        let root = match self {
            Template::Flight => flight(&mut tiles),
            Template::Charts => {
                let charts = chart_grid(&mut tiles);
                let states = tiles.insert_pane(Pane::Chart(charts::Chart::States));
                let root = tiles.insert_vertical_tile(vec![charts, states]);
                set_shares(&mut tiles, root, &[(charts, 3.0), (states, 1.0)]);
                root
            }
            Template::Map => {
                let map = tiles.insert_pane(Pane::Map);
                let telemetry = tiles.insert_pane(Pane::Telemetry);
                let events = tiles.insert_pane(Pane::Events);
                let right = tiles.insert_vertical_tile(vec![telemetry, events]);
                let top = tiles.insert_horizontal_tile(vec![map, right]);
                set_shares(&mut tiles, top, &[(map, 3.0), (right, 1.0)]);
                let states = tiles.insert_pane(Pane::Chart(charts::Chart::States));
                let root = tiles.insert_vertical_tile(vec![top, states]);
                set_shares(&mut tiles, root, &[(top, 4.0), (states, 1.0)]);
                root
            }
        };
        egui_tiles::Tree::new(id, root, tiles)
    }
}

/// The charts in a grid, of two columns while two of them show (`grid_auto_column_count`)
fn chart_grid(tiles: &mut Tiles<Pane>) -> TileId {
    let charts = charts::Chart::ALL
        .map(|chart| tiles.insert_pane(Pane::Chart(chart)))
        .to_vec();
    tiles.insert_grid_tile(charts)
}

/// The columns of a grid: two, or one when a single tile shows (the others hidden by full
/// screen)
const GRID_COLUMNS: usize = 2;

/// The map above the charts, in a grid of two columns, and the states on the left; the attitude
/// above telemetry and events on the right
fn flight(tiles: &mut Tiles<Pane>) -> TileId {
    let map = tiles.insert_pane(Pane::Map);
    let charts = chart_grid(tiles);
    let telemetry = tiles.insert_pane(Pane::Telemetry);
    let events = tiles.insert_pane(Pane::Events);
    let states = tiles.insert_pane(Pane::Chart(charts::Chart::States));
    let left = tiles.insert_vertical_tile(vec![map, charts, states]);
    let attitude = tiles.insert_pane(Pane::Attitude);
    let tabs = tiles.insert_tab_tile(vec![telemetry, events]);
    let right = tiles.insert_vertical_tile(vec![attitude, tabs]);
    let root = tiles.insert_horizontal_tile(vec![left, right]);
    set_shares(tiles, left, &[(map, 1.4), (charts, 1.0), (states, 0.5)]);
    set_shares(tiles, root, &[(left, 3.0), (right, 1.0)]);
    set_shares(tiles, right, &[(attitude, 1.0), (tabs, 2.2)]);
    root
}

fn set_shares(tiles: &mut Tiles<Pane>, linear: TileId, shares: &[(TileId, f32)]) {
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(linear))) =
        tiles.get_mut(linear)
    {
        for &(child, share) in shares {
            linear.shares.set_share(child, share);
        }
    }
}

/// The panels of a tree
pub fn panes(tree: &egui_tiles::Tree<Pane>) -> Vec<Pane> {
    tree.tiles
        .tiles()
        .filter_map(|tile| match tile {
            egui_tiles::Tile::Pane(pane) if *pane != Pane::Unknown => Some(*pane),
            _ => None,
        })
        .collect()
}

/// Adds `pane` as a tab of the group `to`, else beside everything on the right
pub fn add_pane(tree: &mut egui_tiles::Tree<Pane>, to: Option<TileId>, pane: Pane) {
    if panes(tree).is_empty() {
        *tree = egui_tiles::Tree::new_tabs(tree.id(), vec![pane]);
        return;
    }
    let id = tree.tiles.insert_pane(pane);
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs))) =
        to.and_then(|to| tree.tiles.get_mut(to))
    {
        tabs.add_child(id);
        tabs.set_active(id);
        return;
    }
    let tabs = tree.tiles.insert_tab_tile(vec![id]);
    match tree.root {
        Some(root)
            if matches!(
                tree.tiles.get(root),
                Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(linear)))
                    if linear.dir == egui_tiles::LinearDir::Horizontal
            ) =>
        {
            if let Some(egui_tiles::Tile::Container(container)) = tree.tiles.get_mut(root) {
                container.add_child(tabs);
            }
        }
        Some(root) => tree.root = Some(tree.tiles.insert_horizontal_tile(vec![root, tabs])),
        None => tree.root = Some(tabs),
    }
}

/// Shows the tab of `pane`
pub fn show_pane(tree: &mut egui_tiles::Tree<Pane>, pane: Pane) {
    tree.make_active(|_, tile| matches!(tile, egui_tiles::Tile::Pane(p) if *p == pane));
}

/// The color of the panels' tab bar, lighter than a wash: the open tab, of the content's color,
/// stands out just enough. The open layout tab has it too, to flow into the bar
pub fn bar_color() -> egui::Color32 {
    theme::over(theme::wash().gamma_multiply(0.6), theme::bg())
}

/// A button of a tab bar: an icon with a rounded wash on hover, or while its menu is `open`
fn bar_button(ui: &mut Ui, icon: Icon, tooltip: &str, open: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(BAR_BUTTON, ui.available_height()),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    let painter = ui.painter();
    let lit = open || response.hovered();
    if lit {
        painter.rect_filled(
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(BAR_BUTTON - 2.0)),
            egui::CornerRadius::same(theme::CONTROL_RADIUS),
            theme::wash_hover(),
        );
    }
    crate::ui::icons::paint(
        painter,
        egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(14.0)),
        icon,
        if lit { theme::ink() } else { theme::ink_3() },
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Shows the group `tile` alone: every other branch on the way to the root is hidden
pub fn maximize(tree: &mut egui_tiles::Tree<Pane>, tile: TileId) {
    restore(tree);
    let mut child = tile;
    while let Some(parent) = tree.tiles.parent_of(child) {
        let siblings: Vec<TileId> = match tree.tiles.get(parent) {
            Some(egui_tiles::Tile::Container(container)) => container
                .children()
                .copied()
                .filter(|&c| c != child)
                .collect(),
            _ => Vec::new(),
        };
        for sibling in siblings {
            tree.tiles.set_visible(sibling, false);
        }
        // A grid of fixed columns (saved before they followed what shows) would keep the
        // empty ones
        if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Grid(grid))) =
            tree.tiles.get_mut(parent)
        {
            grid.layout = egui_tiles::GridLayout::Auto;
        }
        child = parent;
    }
}

/// Shows every tile again
pub fn restore(tree: &mut egui_tiles::Tree<Pane>) {
    let ids: Vec<TileId> = tree.tiles.tile_ids().collect();
    for id in ids {
        tree.tiles.set_visible(id, true);
    }
}

/// What the user did to the tiles of a layout, applied once it is drawn
pub enum Edit {
    /// Shows a group of tabs alone
    Maximize(TileId),
    /// Shows every group again
    Restore,
    /// Adds a panel to a group of tabs
    Add { to: TileId, pane: Pane },
    /// Shows a panel already in the layout
    Show(Pane),
    /// Moves a panel to another layout, by its index
    Move { tile: TileId, to: usize },
}

/// What panels see while they draw
pub struct Panels<'a> {
    pub session: &'a Session,
    pub map: &'a mut map::MapView,
    pub charts: &'a mut charts::ChartsView,
    pub units: Units,
    /// Commands the panels ask for, run once the frame is drawn
    pub calls: &'a mut Vec<Call>,
    /// The panels in this layout, checked in the catalog
    pub present: Vec<Pane>,
    /// The names of the other layouts, with their index, for Move to
    pub others: Vec<(usize, String)>,
    pub edits: &'a mut Vec<Edit>,
    /// The group of tabs shown alone, over the whole layout
    pub maximized: Option<TileId>,
    /// The open tabs drawn this frame, where the layout's tab must not merge with them
    pub open_tabs: Vec<egui::Rect>,
}

/// The height of the tab bars of the panels
const TAB_BAR_HEIGHT: f32 = 32.0;
/// The side of a tab's close button
const CLOSE_SIZE: f32 = 14.0;
/// Between the close button and the tab's right edge
const CLOSE_MARGIN: f32 = 4.0;
/// Room on each side of a tab's centered title: the close button fits in it on the right,
/// shown on hover without moving the title
const TAB_PAD: f32 = CLOSE_SIZE + CLOSE_MARGIN + 4.0;
/// The buttons at the right of a tab bar, side by side
const BAR_BUTTON: f32 = 22.0;
/// Room between the buttons and the bar's right edge
const BAR_BUTTONS_PAD: f32 = 5.0;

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
                (Pane::Unknown, _) => {}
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

    fn retain_pane(&mut self, pane: &Pane) -> bool {
        *pane != Pane::Unknown
    }

    fn is_tab_closable(&self, _tiles: &Tiles<Pane>, _tile_id: TileId) -> bool {
        true
    }

    fn tab_ui(
        &mut self,
        tiles: &mut Tiles<Pane>,
        ui: &mut Ui,
        id: egui::Id,
        tile_id: TileId,
        state: &TabState,
    ) -> egui::Response {
        let title = match tiles.get(tile_id) {
            Some(egui_tiles::Tile::Pane(pane)) => pane.title(),
            _ => "",
        };
        let font = theme::body(13.0);
        let galley =
            ui.painter()
                .layout_no_wrap(title.to_owned(), font, egui::Color32::PLACEHOLDER);
        let width = galley.size().x + 2.0 * TAB_PAD;
        let (_, rect) = ui.allocate_space(egui::vec2(width, ui.available_height()));
        let draggable = self.is_tile_draggable(tiles, tile_id);
        let sense = if draggable {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let response = ui.interact(rect, id, sense);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), state.active, title)
        });
        let hovered = ui.rect_contains_pointer(rect);
        if ui.is_rect_visible(rect) && !state.is_being_dragged {
            let painter = ui.painter();
            let line = Stroke::new(1.0, theme::line());
            // The lines are translucent: none is drawn over another. A tab draws the line on
            // its right only, the one on its left is the previous tab's.
            if state.active {
                self.open_tabs.push(rect);
                // Cut out of the strip: the color of the content, over the line below
                painter.rect_filled(rect, 0.0, theme::bg());
                painter.vline(rect.right() - 0.5, rect.y_range(), line);
            } else {
                // Above the line below
                let above = rect.top()..=rect.bottom() - 1.0;
                if hovered {
                    let wash = egui::Rect::from_x_y_ranges(
                        rect.left()..=rect.right() - 1.0,
                        above.clone(),
                    );
                    painter.rect_filled(wash, 0.0, theme::wash());
                }
                painter.vline(rect.right() - 0.5, above, line);
            }
            let ink = if state.active {
                theme::ink()
            } else if hovered {
                theme::ink_2()
            } else {
                theme::ink_3()
            };
            painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
        }
        // The close button shows while the pointer is over the tab
        let mut over_close = false;
        if state.closable && hovered && !state.is_being_dragged {
            let close = egui::Rect::from_center_size(
                egui::pos2(
                    rect.right() - CLOSE_MARGIN - CLOSE_SIZE / 2.0,
                    rect.center().y,
                ),
                egui::Vec2::splat(CLOSE_SIZE),
            );
            let button = ui
                .interact(close, id.with("close"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Close");
            over_close = button.hovered();
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close"));
            let painter = ui.painter();
            let color = if button.hovered() {
                painter.rect_filled(
                    close,
                    egui::CornerRadius::same(theme::CONTROL_RADIUS),
                    theme::wash_hover(),
                );
                theme::ink()
            } else {
                theme::ink_3()
            };
            // The icon's cross is half its square: 6 points
            crate::ui::icons::paint(painter, close.shrink(1.0), Icon::Close, color);
            if button.clicked() && self.on_tab_close(tiles, tile_id) {
                tiles.remove(tile_id);
            }
        }
        if response.clicked_by(egui::PointerButton::Middle) && state.closable {
            tiles.remove(tile_id);
        }
        // The hand of a button over the close button, not the grab of the tab
        let response = if draggable && !over_close {
            response.on_hover_cursor(egui::CursorIcon::Grab)
        } else {
            response
        };
        self.on_tab_button(tiles, tile_id, response)
    }

    fn on_tab_button(
        &mut self,
        tiles: &mut Tiles<Pane>,
        tile_id: TileId,
        response: egui::Response,
    ) -> egui::Response {
        if !matches!(tiles.get(tile_id), Some(egui_tiles::Tile::Pane(_))) {
            return response;
        }
        response.context_menu(|ui| {
            ui.set_width(160.0);
            if widgets::menu_row(ui, Some(Icon::Close), "Close", None, false).clicked() {
                tiles.remove(tile_id);
                ui.close();
            }
            if !self.others.is_empty() {
                ui.menu_button("Move to", |ui| {
                    ui.set_width(180.0);
                    for (index, name) in &self.others {
                        if widgets::menu_row(ui, None, name, None, false).clicked() {
                            self.edits.push(Edit::Move {
                                tile: tile_id,
                                to: *index,
                            });
                            ui.close();
                        }
                    }
                });
            }
        });
        response
    }

    fn top_bar_right_ui(
        &mut self,
        _tiles: &Tiles<Pane>,
        ui: &mut Ui,
        tile_id: TileId,
        _tabs: &egui_tiles::Tabs,
        _scroll_offset: &mut f32,
    ) {
        // Called before the tabs: the line below the strip, that the open tab cuts through
        let bar = ui.max_rect();
        let painter = ui.painter();
        painter.hline(
            bar.x_range(),
            bar.bottom() - 0.5,
            Stroke::new(1.0, theme::line()),
        );
        // The buttons, right to left, side by side: full screen, then add
        let add_id = ui.make_persistent_id(("add_panel", tile_id));
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(BAR_BUTTONS_PAD);
        let maximized = self.maximized == Some(tile_id);
        let (icon, tip) = if maximized {
            (Icon::Restore, "Restore the layout")
        } else {
            (Icon::Maximize, "Show this alone")
        };
        if bar_button(ui, icon, tip, false).clicked() {
            self.edits.push(if maximized {
                Edit::Restore
            } else {
                Edit::Maximize(tile_id)
            });
        }
        let open = egui::Popup::is_id_open(ui.ctx(), add_id);
        let response = bar_button(ui, Icon::Add, "Add a panel here", open);
        ui.add_space(BAR_BUTTONS_PAD);
        egui::Popup::menu(&response)
            .id(add_id)
            .gap(2.0)
            .align(egui::RectAlign::BOTTOM_END)
            .frame(widgets::popup_frame())
            .show(|ui| {
                if let Some(pane) = catalog_menu(ui, &self.present) {
                    self.edits.push(if self.present.contains(&pane) {
                        Edit::Show(pane)
                    } else {
                        Edit::Add { to: tile_id, pane }
                    });
                }
            });
    }

    fn simplification_options(&self) -> SimplificationOptions {
        SimplificationOptions {
            all_panes_must_have_tabs: true,
            ..SimplificationOptions::default()
        }
    }

    fn grid_auto_column_count(&self, visible: usize, _rect: egui::Rect, _gap: f32) -> usize {
        visible.clamp(1, GRID_COLUMNS)
    }

    fn gap_width(&self, _style: &egui::Style) -> f32 {
        1.0
    }

    fn tab_bar_height(&self, _style: &egui::Style) -> f32 {
        TAB_BAR_HEIGHT
    }

    fn tab_bar_color(&self, _visuals: &egui::Visuals) -> egui::Color32 {
        bar_color()
    }

    fn resize_stroke(&self, ui: &Ui, resize_id: egui::Id, state: egui::HighlightState) -> Stroke {
        ui.resize_line_stroke(resize_id, state, Stroke::new(1.0, theme::line()))
    }

    fn drag_preview_color(&self, _visuals: &egui::Visuals) -> egui::Color32 {
        theme::ACCENT.gamma_multiply(0.15)
    }
}

/// The catalog as a menu, the panels already there checked. Returns the one chosen.
pub fn catalog_menu(ui: &mut Ui, present: &[Pane]) -> Option<Pane> {
    let mut chosen = None;
    ui.set_width(220.0);
    ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 2.0);
    for (index, (group, panes)) in CATALOG.iter().enumerate() {
        if index > 0 {
            ui.add_space(4.0);
        }
        widgets::menu_heading(ui, group);
        for &pane in *panes {
            let checked = present.contains(&pane);
            if widgets::menu_row(ui, Some(pane.icon()), pane.title(), None, checked).clicked() {
                chosen = Some(pane);
            }
        }
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// The catalog as a grid of cards, for an empty layout. Returns the panel chosen.
pub fn catalog_grid(ui: &mut Ui) -> Option<Pane> {
    let mut chosen = None;
    let rect = ui.available_rect_before_wrap();
    let card = egui::Vec2::new(132.0, 92.0);
    let gap = 10.0;
    let all: Vec<Pane> = CATALOG
        .iter()
        .flat_map(|(_, p)| p.iter().copied())
        .collect();
    let columns = (((rect.width() - 48.0 + gap) / (card.x + gap)).floor() as usize)
        .clamp(1, 5)
        .min(all.len());
    let rows = all.len().div_ceil(columns);
    let width = columns as f32 * (card.x + gap) - gap;
    let height = 56.0 + rows as f32 * (card.y + gap) - gap;
    let top = (rect.center().y - height / 2.0).max(rect.top() + 24.0);
    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.center().x, top + 10.0),
        egui::Align2::CENTER_CENTER,
        "This layout is empty",
        theme::semibold(16.0),
        theme::ink(),
    );
    painter.text(
        egui::pos2(rect.center().x, top + 32.0),
        egui::Align2::CENTER_CENTER,
        "Choose a panel to add.",
        theme::body(13.0),
        theme::ink_3(),
    );
    let left = rect.center().x - width / 2.0;
    for (index, pane) in all.into_iter().enumerate() {
        let (row, column) = (index / columns, index % columns);
        let min = egui::pos2(
            left + column as f32 * (card.x + gap),
            top + 56.0 + row as f32 * (card.y + gap),
        );
        let cell = egui::Rect::from_min_size(min, card);
        if widgets::card(ui, cell, pane.icon(), pane.title()).clicked() {
            chosen = Some(pane);
        }
    }
    ui.allocate_rect(rect, egui::Sense::hover());
    chosen
}
