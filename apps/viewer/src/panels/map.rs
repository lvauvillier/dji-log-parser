//! The map: a vector basemap in the theme's colors or satellite imagery, the track colored by a channel, the takeoff
//! and landing points, the home point and the aircraft at the playhead. A click on the track moves the playhead.

use std::sync::Arc;

use egui::{
    vec2, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Shape, Stroke, Ui,
    UiBuilder,
};
use flight_commands::{Call, Session};
use flight_model::{Angle, Channel, EventKind, FlightLog, Quantity};
use serde::{Deserialize, Serialize};
use serde_json::json;
use walkers::sources::{Attribution, Mapterhorn, OpenFreeMap, TileUrls};
use walkers::{
    lon_lat, Color, DemEncoding, HttpOptions, HttpSource, HttpTiles, Map, MapMemory, Palette,
    Position, Projector, StyledSources, TileId, Tiles, Waymark,
};

use crate::theme;
use crate::ui::icons::Icon;
use crate::ui::widgets;
use crate::units::Units;

/// Free space around the track when the map fits it, in points
const FIT_PADDING: f32 = 32.0;
/// The closest the map zooms in to fit a short track
const FIT_MAX_ZOOM: f64 = 18.0;
/// How far from the track a click still picks it, in points
const PICK_DISTANCE: f32 = 10.0;
/// Colors of the track gradient: segments of close values share one line
const BUCKETS: usize = 24;

/// What the track is colored by
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorBy {
    Speed,
    Height,
}

impl ColorBy {
    const ALL: [ColorBy; 2] = [ColorBy::Speed, ColorBy::Height];

    fn label(self) -> &'static str {
        match self {
            ColorBy::Speed => "Speed",
            ColorBy::Height => "Height",
        }
    }

    /// The channels to read, the first one the flight has
    fn channels(self) -> &'static [Channel] {
        match self {
            ColorBy::Speed => &[Channel::HorizontalSpeed],
            ColorBy::Height => &[Channel::HeightAboveTakeoff, Channel::AltitudeMsl],
        }
    }
}

/// What the map shows under the track
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Basemap {
    /// Streets and places in the theme's colors
    Map,
    /// The map with the relief: hill shading and contour lines
    #[default]
    Terrain,
    /// Aerial imagery
    Satellite,
}

impl Basemap {
    const ALL: [Basemap; 3] = [Basemap::Map, Basemap::Terrain, Basemap::Satellite];

    fn label(self) -> &'static str {
        match self {
            Basemap::Map => "Map",
            Basemap::Terrain => "Terrain",
            Basemap::Satellite => "Satellite",
        }
    }

    /// From the name given at launch, for screenshots: map, terrain or satellite
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "no launch options on the web")
    )]
    pub fn from_name(name: &str) -> Option<Basemap> {
        match name {
            "map" => Some(Basemap::Map),
            "terrain" => Some(Basemap::Terrain),
            "satellite" => Some(Basemap::Satellite),
            _ => None,
        }
    }
}

/// Esri's World Imagery, free to use with its credit
struct EsriWorldImagery;

impl TileUrls for EsriWorldImagery {
    fn tile_url(&self, tile: TileId) -> String {
        // Rows before columns
        format!(
            "https://services.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{}/{}/{}",
            tile.zoom, tile.y, tile.x
        )
    }

    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Esri, Maxar, Earthstar Geographics, and the GIS User Community",
            url: "https://www.esri.com/en-us/legal/terms/full-master-agreement",
            logo_light: None,
            logo_dark: None,
        }
    }

    fn max_zoom(&self) -> u8 {
        19
    }
}

/// The map's state between frames
pub struct MapView {
    tiles: StyledSources,
    satellite: HttpTiles,
    pub basemap: Basemap,
    memory: MapMemory,
    color_by: ColorBy,
    /// Whether the style of the vector tiles draws the relief, and in dark colors
    relief: bool,
    dark: bool,
    /// Only the part of the track flown up to the playhead
    flown_only: bool,
    /// The sticks of the remote controller over the map
    pub sticks: bool,
    track: Option<Track>,
}

impl MapView {
    pub fn new(ctx: &egui::Context) -> Self {
        let relief = true;
        let dark = theme::palette().dark;
        let basemap = HttpSource::new(OpenFreeMap, HttpOptions::default(), ctx.clone());
        let terrain = HttpSource::new(Mapterhorn, HttpOptions::default(), ctx.clone())
            .with_elevation(DemEncoding::Terrarium);
        MapView {
            tiles: StyledSources::new(style(relief, dark), ctx.clone())
                .with_tiled_source("openmaptiles", basemap)
                .with_tiled_source("terrain", terrain),
            satellite: HttpTiles::new(EsriWorldImagery, ctx.clone()),
            basemap: Basemap::default(),
            memory: MapMemory::default(),
            color_by: ColorBy::Speed,
            relief,
            dark,
            flown_only: false,
            sticks: true,
            track: None,
        }
    }

    /// Whether tiles are being fetched or drawn
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "screenshots are native only")
    )]
    pub fn is_loading(&self) -> bool {
        match self.basemap {
            Basemap::Map | Basemap::Terrain => self.tiles.stats().in_progress > 0,
            Basemap::Satellite => self.satellite.stats().in_progress > 0,
        }
    }

    fn restyle(&mut self, relief: bool, dark: bool) {
        self.relief = relief;
        self.dark = dark;
        self.tiles.set_style(style(relief, dark));
    }
}

/// Waymark in the theme's colors, quiet so that the track and the aircraft carry the color: on
/// dark, near-black land with dim roads; on light, pale land with white roads
fn palette(dark: bool) -> Palette {
    let p = if dark { &theme::DARK } else { &theme::LIGHT };
    let c = |color: Color32| -> Color { css(color).as_str().into() };
    let rgb = |r, g, b| c(Color32::from_rgb(r, g, b));
    if dark {
        Palette {
            background: c(p.sunken),
            rail: rgb(0x2c, 0x2f, 0x35),
            rail_tie: c(p.sunken),
            tram: rgb(0x2c, 0x2f, 0x35),
            forest: rgb(0x11, 0x14, 0x12),
            urban_green: rgb(0x10, 0x13, 0x11),
            pier: rgb(0x1a, 0x1c, 0x20),
            tunnel_casing: c(p.bg),
            casing: c(p.sunken),
            landuse_dark: c(p.bg),
            bridge: rgb(0x19, 0x18, 0x14),
            structure: c(p.controls),
            path: rgb(0x33, 0x30, 0x2a),
            cycleway: rgb(0x2a, 0x33, 0x2d),
            muted: rgb(0x24, 0x26, 0x2b),
            highway: rgb(0x3b, 0x3e, 0x45),
            road: rgb(0x2a, 0x2d, 0x33),
            label: c(p.ink[3]),
            locality_text: c(p.ink[2]),
            water: rgb(0x0d, 0x13, 0x1c),
            water_label: rgb(0x3d, 0x5a, 0x7a),
            water_label_halo: rgb(0x0d, 0x13, 0x1c),
            station: rgb(0x6f, 0x8a, 0x6a),
            peak: rgb(0x8a, 0x7d, 0x66),
            hillshade_shadow: "#000000".into(),
            hillshade_highlight: "#9aa4b2".into(),
            hillshade_accent: "#000000".into(),
            contour: rgb(0x3a, 0x40, 0x48),
            contour_label: "rgba(160, 166, 176, 0.7)".into(),
            contour_halo: c(p.sunken),
        }
    } else {
        Palette {
            background: rgb(0xee, 0xf0, 0xf2),
            rail: rgb(0xc3, 0xc7, 0xcd),
            rail_tie: rgb(0xee, 0xf0, 0xf2),
            tram: rgb(0xc3, 0xc7, 0xcd),
            forest: rgb(0xdc, 0xe7, 0xd8),
            urban_green: rgb(0xdf, 0xe9, 0xdb),
            pier: rgb(0xe6, 0xe8, 0xeb),
            tunnel_casing: rgb(0xf6, 0xf7, 0xf8),
            casing: rgb(0xd2, 0xd6, 0xdb),
            landuse_dark: rgb(0xe6, 0xe8, 0xeb),
            bridge: rgb(0xe3, 0xe1, 0xdb),
            structure: rgb(0xdd, 0xe0, 0xe4),
            path: rgb(0xcc, 0xc5, 0xb8),
            cycleway: rgb(0xbf, 0xd3, 0xc4),
            muted: rgb(0xe3, 0xe5, 0xe9),
            highway: rgb(0xff, 0xff, 0xff),
            road: rgb(0xff, 0xff, 0xff),
            label: c(p.ink[3]),
            locality_text: c(p.ink[2]),
            water: rgb(0xc6, 0xd7, 0xe9),
            water_label: rgb(0x4a, 0x74, 0xa0),
            water_label_halo: rgb(0xc6, 0xd7, 0xe9),
            station: rgb(0x55, 0x75, 0x50),
            peak: rgb(0x75, 0x66, 0x4c),
            hillshade_shadow: "#2a3240".into(),
            hillshade_highlight: "#ffffff".into(),
            hillshade_accent: "#2a3240".into(),
            contour: rgb(0xc4, 0xbb, 0xaa),
            contour_label: "rgba(110, 100, 85, 0.8)".into(),
            contour_halo: rgb(0xee, 0xf0, 0xf2),
        }
    }
}

fn css(color: Color32) -> String {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r}, {g}, {b}, {:.3})", f32::from(a) / 255.0)
    }
}

fn style(relief: bool, dark: bool) -> walkers::Style {
    let waymark = Waymark::new(palette(dark));
    if relief {
        waymark.hillshade("terrain").contours("terrain").build()
    } else {
        waymark.build()
    }
}

/// The track of a flight, ready to draw
struct Track {
    flight: Arc<FlightLog>,
    color_by: ColorBy,
    points: Vec<TrackPoint>,
    /// The lowest and highest values, for the gradient
    range: Option<(f32, f32)>,
    /// What the values are, for their unit
    quantity: Option<Quantity>,
    /// South-west and north-east corners
    bounds: Option<(Position, Position)>,
}

struct TrackPoint {
    t: f64,
    position: Position,
    /// NaN when unknown
    value: f32,
    /// The line breaks before this point: a gap in the log or frames without position
    breaks: bool,
}

impl Track {
    fn new(flight: &Arc<FlightLog>, color_by: ColorBy) -> Self {
        let channel = color_by
            .channels()
            .iter()
            .copied()
            .find(|&c| flight.series(c).is_some_and(|s| s.has_values()));
        let series = channel.and_then(|c| flight.series(c));
        let mut previous: Option<usize> = None;
        let points: Vec<TrackPoint> = flight
            .track()
            .into_iter()
            .map(|p| {
                let breaks = previous.is_none_or(|f| f + 1 != p.frame || flight.timeline.is_gap(f));
                previous = Some(p.frame);
                TrackPoint {
                    t: p.t,
                    position: lon_lat(p.longitude, p.latitude),
                    value: series.map_or(f32::NAN, |s| s.get(p.frame) as f32),
                    breaks,
                }
            })
            .collect();
        let range = points.iter().map(|p| p.value).filter(|v| !v.is_nan()).fold(
            None,
            |range: Option<(f32, f32)>, v| {
                Some(range.map_or((v, v), |(lo, hi)| (lo.min(v), hi.max(v))))
            },
        );
        let bounds = points
            .iter()
            .fold(None, |b: Option<(Position, Position)>, p| {
                let (x, y) = (p.position.x(), p.position.y());
                Some(match b {
                    None => (p.position, p.position),
                    Some((sw, ne)) => (
                        lon_lat(sw.x().min(x), sw.y().min(y)),
                        lon_lat(ne.x().max(x), ne.y().max(y)),
                    ),
                })
            });
        Track {
            flight: flight.clone(),
            color_by,
            points,
            range,
            quantity: channel.map(|c| c.info().quantity),
            bounds,
        }
    }

    /// The color bucket of a value in the gradient
    fn bucket(&self, value: f32) -> Option<usize> {
        self.level(value)
            .map(|l| ((l * BUCKETS as f32) as usize).min(BUCKETS - 1))
    }

    /// Where the value falls between the lowest and the highest, from 0 to 1
    fn level(&self, value: f32) -> Option<f32> {
        let (lo, hi) = self.range?;
        if value.is_nan() {
            return None;
        }
        Some(if hi > lo {
            (value - lo) / (hi - lo)
        } else {
            0.5
        })
    }
}

/// Stops of the track gradient: the bright part of matplotlib's plasma, from violet to yellow.
/// Warm and saturated, it stands out from the basemap, whose greens and blues are muted.
const RAMP: [Color32; 6] = [
    Color32::from_rgb(0x8b, 0x0a, 0xa5),
    Color32::from_rgb(0xb8, 0x32, 0x89),
    Color32::from_rgb(0xdb, 0x5c, 0x68),
    Color32::from_rgb(0xf4, 0x88, 0x49),
    Color32::from_rgb(0xfe, 0xbd, 0x2a),
    Color32::from_rgb(0xf0, 0xf9, 0x21),
];

/// The color of a level of the gradient, from 0 to 1
fn ramp(level: f32) -> Color32 {
    let x = level.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32;
    let i = (x as usize).min(RAMP.len() - 2);
    lerp(RAMP[i], RAMP[i + 1], x - i as f32)
}

fn lerp(a: Color32, b: Color32, f: f32) -> Color32 {
    let f = f.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// The map pane, edge to edge
pub fn ui(ui: &mut Ui, view: &mut MapView, session: &Session, units: Units, calls: &mut Vec<Call>) {
    let Some(flight) = session.flight() else {
        return;
    };
    let new_flight = !view
        .track
        .as_ref()
        .is_some_and(|track| Arc::ptr_eq(&track.flight, flight));
    if new_flight
        || view
            .track
            .as_ref()
            .is_some_and(|t| t.color_by != view.color_by)
    {
        view.track = Some(Track::new(flight, view.color_by));
    }
    let relief = view.basemap == Basemap::Terrain;
    let dark = theme::palette().dark;
    if relief != view.relief || dark != view.dark {
        view.restyle(relief, dark);
    }
    let size = ui.available_size();
    if new_flight {
        fit(view, size);
    }
    let playhead = session.playhead();
    let aircraft = aircraft_at(flight, playhead);
    let MapView {
        tiles,
        satellite,
        basemap,
        memory,
        track,
        flown_only,
        sticks,
        ..
    } = view;
    let sticks = *sticks;
    let until = flown_only.then_some(playhead);
    let Some(track) = track.as_ref() else {
        return;
    };
    let attributions = match basemap {
        Basemap::Map | Basemap::Terrain => tiles.attributions(),
        Basemap::Satellite => vec![satellite.attribution()],
    };
    let mut seek = None;
    let mut follow = None;

    let center = memory.detached().unwrap_or_else(|| {
        track
            .bounds
            .map_or(lon_lat(0.0, 0.0), |(sw, ne)| middle(sw, ne))
    });
    let map = Map::new(None, memory, center);
    let map = match basemap {
        Basemap::Map | Basemap::Terrain => map.with_layer(tiles, 1.0),
        Basemap::Satellite => map.with_layer(satellite, 1.0),
    };
    let map = map
        .show(ui, |ui, response, projector, _memory| {
            let painter = ui.painter().with_clip_rect(response.rect);
            // Photos are dark and busy: the line keeps a dark edge on them in both themes
            let casing = match basemap {
                Basemap::Satellite => theme::DARK.sunken,
                Basemap::Map | Basemap::Terrain => theme::sunken(),
            };
            draw_track(&painter, projector, track, until, casing);
            draw_events(&painter, projector, flight, track);
            if let Some(home) = home_at(flight, playhead) {
                draw_home(&painter, projector.project(home).to_pos2());
            }
            if let Some((position, heading)) = aircraft {
                let at = projector.project(position).to_pos2();
                draw_aircraft(&painter, at, heading);
                // While playing, the map follows the aircraft once it nears the edge
                if session.is_playing() && !response.rect.shrink(48.0).contains(at) {
                    follow = Some(position);
                }
            }
            if response.clicked() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    seek = pick(projector, track, pointer);
                }
            } else if let Some(pointer) = response.hover_pos() {
                if pick(projector, track, pointer).is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            legend(ui, response.rect, track, units);
            if sticks {
                super::sticks::overlay(ui, response.rect, flight, playhead);
            }
            attribution(ui, response.rect, &attributions);
        })
        .response
        .rect;
    if let Some(position) = follow {
        view.memory.center_at(position);
    }
    if let Some(t) = seek {
        calls.push(Call::new("playback_seek", json!({ "t": t })));
    }
    controls(ui, view, map);
}

/// The choices over the map's top-right corner
fn controls(ui: &mut Ui, view: &mut MapView, map: Rect) {
    let area = map.shrink(10.0);
    let mut fit_clicked = false;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::right_to_left(Align::Min)),
        |ui| {
            overlay_frame().show(ui, |ui| {
                // A row as high as its controls, so that the margin is the same on all four sides
                ui.spacing_mut().interact_size.y = widgets::COMPACT_HEIGHT;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // From the right
                    if let Some(index) = widgets::dropdown(
                        ui,
                        "map_sticks",
                        &["Sticks", "No sticks"],
                        usize::from(!view.sticks),
                    ) {
                        view.sticks = index == 0;
                    }
                    // The whole track, or only the part flown up to the playhead
                    if let Some(index) = widgets::dropdown(
                        ui,
                        "map_track",
                        &["Full track", "Flown track"],
                        usize::from(view.flown_only),
                    ) {
                        view.flown_only = index == 1;
                    }
                    let labels = ColorBy::ALL.map(ColorBy::label);
                    let selected = ColorBy::ALL
                        .iter()
                        .position(|&c| c == view.color_by)
                        .unwrap_or(0);
                    if let Some(index) = widgets::dropdown(ui, "map_color", &labels, selected) {
                        view.color_by = ColorBy::ALL[index];
                    }
                    let labels = Basemap::ALL.map(Basemap::label);
                    let selected = Basemap::ALL
                        .iter()
                        .position(|&b| b == view.basemap)
                        .unwrap_or(0);
                    if let Some(index) = widgets::dropdown(ui, "map_basemap", &labels, selected) {
                        view.basemap = Basemap::ALL[index];
                    }
                    if widgets::compact_icon_button(ui, Icon::Fit, "Fit the track").clicked() {
                        fit_clicked = true;
                    }
                });
            });
        },
    );
    if fit_clicked {
        fit(view, map.size());
    }
}

fn overlay_frame() -> Frame {
    Frame::new()
        .fill(theme::panel().gamma_multiply(0.92))
        .stroke(Stroke::new(1.0, theme::line()))
        // The radius of the controls inside, plus the margin, so that their washes follow it
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS + 3))
        .inner_margin(Margin::same(3))
}

/// Centers the map on the track, zoomed so that the whole track shows
fn fit(view: &mut MapView, size: egui::Vec2) {
    let Some((sw, ne)) = view.track.as_ref().and_then(|t| t.bounds) else {
        return;
    };
    // Web Mercator at zoom 0: the world is 256 points wide
    let (x0, y0) = mercator(sw);
    let (x1, y1) = mercator(ne);
    let width = ((x1 - x0).abs() * 256.0).max(1e-9);
    let height = ((y1 - y0).abs() * 256.0).max(1e-9);
    let room_x = f64::from((size.x - 2.0 * FIT_PADDING).max(32.0));
    let room_y = f64::from((size.y - 2.0 * FIT_PADDING).max(32.0));
    let zoom = (room_x / width).min(room_y / height).log2();
    let zoom = zoom.clamp(2.0, FIT_MAX_ZOOM);
    // An invalid zoom only happens out of 0–26, which the clamp prevents
    let _ = view.memory.set_zoom(zoom);
    view.memory.center_at(middle(sw, ne));
}

/// Position on the Web Mercator square of side 1
fn mercator(position: Position) -> (f64, f64) {
    let x = (position.x() + 180.0) / 360.0;
    let lat = position.y().to_radians();
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0;
    (x, y)
}

/// The point halfway on the map between two positions
fn middle(a: Position, b: Position) -> Position {
    let (_, ya) = mercator(a);
    let (_, yb) = mercator(b);
    let y = (ya + yb) / 2.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * y))
        .sinh()
        .atan()
        .to_degrees();
    lon_lat((a.x() + b.x()) / 2.0, lat)
}

/// The home point at a time: it can move during a flight
fn home_at(flight: &FlightLog, t: f64) -> Option<Position> {
    let lat = flight.value_at(Channel::HomeLatitude, t)?;
    let lon = flight.value_at(Channel::HomeLongitude, t)?;
    (!lat.is_nan() && !lon.is_nan()).then(|| lon_lat(lon, lat))
}

/// An H in a circle of the size and style of the takeoff and landing points, in the yellow of
/// the DJI apps' home point
fn draw_home(painter: &egui::Painter, at: Pos2) {
    painter.circle(at, 7.0, theme::warning(), Stroke::new(1.5, theme::sunken()));
    let ink = Stroke::new(1.5, theme::sunken());
    let (x0, x1) = (at.x - 2.5, at.x + 2.5);
    let (y0, y1) = (at.y - 3.0, at.y + 3.0);
    painter.line_segment([egui::pos2(x0, y0), egui::pos2(x0, y1)], ink);
    painter.line_segment([egui::pos2(x1, y0), egui::pos2(x1, y1)], ink);
    painter.line_segment([egui::pos2(x0, at.y), egui::pos2(x1, at.y)], ink);
}

/// The position and heading of the aircraft at a time
fn aircraft_at(flight: &FlightLog, t: f64) -> Option<(Position, Option<f32>)> {
    let lat = flight.value_at(Channel::Latitude, t)?;
    let lon = flight.value_at(Channel::Longitude, t)?;
    if lat.is_nan() || lon.is_nan() {
        return None;
    }
    let heading = flight
        .value_at(Channel::Attitude(Angle::Yaw), t)
        .filter(|h| !h.is_nan())
        .map(|h| h as f32);
    Some((lon_lat(lon, lat), heading))
}

/// The track, all of it or up to a time
fn draw_track(
    painter: &egui::Painter,
    projector: &Projector,
    track: &Track,
    until: Option<f64>,
    edge: Color32,
) {
    let width = 3.5;
    let mut shapes = Vec::new();
    let mut casing = Vec::new();
    // Where the log has no position for a while: dashes, under the track
    let mut missing = Vec::new();
    // The line being built, with its color bucket
    let mut line: Vec<Pos2> = Vec::new();
    let mut key: Option<Option<usize>> = None;
    let mut last: Option<Pos2> = None;

    let finish = |line: &mut Vec<Pos2>,
                  key: Option<Option<usize>>,
                  shapes: &mut Vec<Shape>,
                  casing: &mut Vec<Shape>| {
        if line.len() >= 2 {
            if let Some(bucket) = key {
                let color = line_color(bucket);
                // Round ends and round sharp turns, which a polyline leaves notched
                for &at in round_points(line).iter() {
                    casing.push(Shape::circle_filled(at, (width + 3.0) / 2.0, edge));
                    shapes.push(Shape::circle_filled(at, width / 2.0, color));
                }
                casing.push(Shape::line(line.clone(), Stroke::new(width + 3.0, edge)));
                shapes.push(Shape::line(std::mem::take(line), Stroke::new(width, color)));
                return;
            }
        }
        line.clear();
    };

    for (i, point) in track.points.iter().enumerate() {
        if until.is_some_and(|until| point.t > until) {
            break;
        }
        let at = projector.project(point.position).to_pos2();
        if point.breaks {
            finish(&mut line, key, &mut shapes, &mut casing);
            key = None;
            last = None;
            if let Some(before) = i.checked_sub(1).and_then(|i| track.points.get(i)) {
                let from = projector.project(before.position).to_pos2();
                // In the color of the side it leaves
                let color = line_color(track.bucket(before.value));
                missing.extend(dashes(from, at, color, width, edge));
            }
        }
        // Points closer than a point apart add nothing, except the last one
        let is_last = track
            .points
            .get(i + 1)
            .is_none_or(|next| next.breaks || until.is_some_and(|until| next.t > until));
        if let Some(previous) = last {
            if previous.distance_sq(at) < 1.0 && !is_last {
                continue;
            }
        }
        let bucket = track.bucket(point.value);
        if key.is_some_and(|k| k != bucket) {
            // The new line starts where the last one ended, so that they join
            let joint = *line.last().unwrap_or(&at);
            finish(&mut line, key, &mut shapes, &mut casing);
            line.push(joint);
        }
        key = Some(bucket);
        line.push(at);
        last = Some(at);
    }
    finish(&mut line, key, &mut shapes, &mut casing);
    painter.extend(missing);
    painter.extend(casing);
    painter.extend(shapes);
}

/// The points of a line drawn round: both ends, and the turns sharper than a right angle
fn round_points(line: &[Pos2]) -> Vec<Pos2> {
    let mut points = Vec::new();
    points.extend(line.first());
    for w in line.windows(3) {
        let (a, b) = (w[1] - w[0], w[2] - w[1]);
        if a.dot(b) < 0.0 {
            points.push(w[1]);
        }
    }
    if line.len() > 1 {
        points.extend(line.last());
    }
    points
}

/// The color of a line of the track, by its bucket of the gradient
fn line_color(bucket: Option<usize>) -> Color32 {
    let level = bucket.map(|b| (b as f32 + 0.5) / BUCKETS as f32);
    level.map_or(theme::ink_3(), ramp)
}

/// A dashed line between the positions on both sides of a break in the track: the aircraft went
/// from one to the other, by a way the log doesn't tell
fn dashes(from: Pos2, to: Pos2, color: Color32, width: f32, edge: Color32) -> Vec<Shape> {
    let (dash, gap) = (6.0, 4.0);
    let mut shapes = Shape::dashed_line(&[from, to], Stroke::new(width + 3.0, edge), dash, gap);
    shapes.extend(Shape::dashed_line(
        &[from, to],
        Stroke::new(width, color),
        dash,
        gap,
    ));
    shapes
}

/// Takeoff and landing points. A takeoff before the GNSS fix has no position yet: it is drawn at
/// the first position after it, and a landing without position at the last one before it.
fn draw_events(painter: &egui::Painter, projector: &Projector, flight: &FlightLog, track: &Track) {
    for event in &flight.events {
        let up = match event.kind {
            EventKind::Takeoff => true,
            EventKind::Landing => false,
            _ => continue,
        };
        let nearest = if up {
            track.points.iter().find(|p| p.t >= event.t)
        } else {
            track.points.iter().rev().find(|p| p.t <= event.t)
        };
        let Some(position) = aircraft_at(flight, event.t)
            .map(|(position, _)| position)
            .or(nearest.map(|p| p.position))
        else {
            continue;
        };
        let at = projector.project(position).to_pos2();
        painter.circle(at, 7.0, theme::sunken(), Stroke::new(1.5, theme::ink()));
        let d = if up { -1.0 } else { 1.0 };
        let chevron = vec![
            at + vec2(-3.0, 1.5 * -d),
            at + vec2(0.0, 1.5 * d),
            at + vec2(3.0, 1.5 * -d),
        ];
        painter.add(Shape::line(chevron, Stroke::new(1.5, theme::ink())));
    }
}

/// An arrow pointing to the heading, a dot without heading
fn draw_aircraft(painter: &egui::Painter, at: Pos2, heading: Option<f32>) {
    painter.circle_filled(at, 16.0, theme::ACCENT.gamma_multiply(0.18));
    let Some(heading) = heading else {
        painter.circle(at, 5.0, theme::ink(), Stroke::new(2.0, theme::sunken()));
        return;
    };
    let (sin, cos) = heading.to_radians().sin_cos();
    // Clockwise from north, screen y down
    let turn = |x: f32, y: f32| at + vec2(x * cos - y * sin, x * sin + y * cos);
    let (tip, right, notch, left) = (
        turn(0.0, -11.0),
        turn(7.0, 8.0),
        turn(0.0, 4.0),
        turn(-7.0, 8.0),
    );
    painter.add(Shape::closed_line(
        vec![tip, right, notch, left],
        Stroke::new(3.0, theme::sunken()),
    ));
    painter.add(Shape::convex_polygon(
        vec![tip, right, notch],
        theme::ink(),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![tip, notch, left],
        theme::ink(),
        Stroke::NONE,
    ));
}

/// The time of the track point nearest to the pointer, when close enough
fn pick(projector: &Projector, track: &Track, pointer: Pos2) -> Option<f64> {
    track
        .points
        .iter()
        .map(|p| {
            (
                p.t,
                projector.project(p.position).to_pos2().distance(pointer),
            )
        })
        .filter(|&(_, d)| d <= PICK_DISTANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}

/// The gradient and its range, bottom left
fn legend(ui: &mut Ui, map: Rect, track: &Track, units: Units) {
    let Some((lo, hi)) = track.range else {
        return;
    };
    let area = map.shrink(10.0);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::bottom_up(Align::Min)),
        |ui| {
            // As high as the controls at the top, and in their type
            overlay_frame()
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = widgets::COMPACT_HEIGHT;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let font = theme::mono(12.0);
                        ui.label(
                            egui::RichText::new(track.color_by.label())
                                .font(font.clone())
                                .color(theme::ink_3()),
                        );
                        let label = |v: f32| match track.quantity {
                            Some(q) => format!(
                                "{} {}",
                                widgets::number(units.convert(q, f64::from(v)), 1),
                                units.unit(q)
                            ),
                            None => widgets::number(f64::from(v), 1),
                        };
                        ui.label(
                            egui::RichText::new(label(lo))
                                .font(font.clone())
                                .color(theme::ink_2()),
                        );
                        let (bar, _) =
                            ui.allocate_exact_size(vec2(96.0, 6.0), egui::Sense::hover());
                        let steps = 32;
                        for i in 0..steps {
                            let f0 = i as f32 / steps as f32;
                            let f1 = (i + 1) as f32 / steps as f32;
                            let cell = Rect::from_x_y_ranges(
                                bar.left() + bar.width() * f0..=bar.left() + bar.width() * f1,
                                bar.y_range(),
                            );
                            ui.painter().rect_filled(cell, 0.0, ramp((f0 + f1) / 2.0));
                        }
                        ui.label(
                            egui::RichText::new(label(hi))
                                .font(font)
                                .color(theme::ink_2()),
                        );
                    });
                });
        },
    );
}

/// Credits of the tiles, bottom right, as their licenses ask
fn attribution(ui: &mut Ui, map: Rect, attributions: &[walkers::sources::Attribution]) {
    let area = map.shrink(4.0);
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(area)
            .layout(Layout::bottom_up(Align::Max)),
        |ui| {
            Frame::new()
                .fill(theme::sunken().gamma_multiply(0.75))
                .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS))
                .inner_margin(Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    // A row as tall as the text, not as a button
                    let font = theme::body(10.0);
                    ui.spacing_mut().interact_size.y = ui.fonts_mut(|f| f.row_height(&font));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for credit in attributions {
                            credit_link(ui, credit);
                        }
                    });
                });
        },
    );
}

/// A credit that opens its page: lighter under the pointer, without the underline of a link
fn credit_link(ui: &mut Ui, credit: &walkers::sources::Attribution) {
    let galley =
        ui.painter()
            .layout_no_wrap(credit.text.to_owned(), theme::body(10.0), theme::ink_3());
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::click());
    let color = if response.hovered() {
        theme::ink()
    } else {
        theme::ink_3()
    };
    ui.painter().galley(rect.min, galley, color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, credit.text));
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(credit.url));
    }
}
