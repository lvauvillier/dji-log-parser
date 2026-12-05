//! Design tokens and the egui style made from them. Every color, size and font of the viewer comes
//! from here: panels and widgets never pick their own.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Stroke, TextStyle, Theme, ThemePreference, Visuals,
};
use flight_model::{BatteryChannel, Channel, Flag, StateCategory, StateValue};
use serde::{Deserialize, Serialize};

/// The theme chosen in the settings, kept between launches
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Choice {
    Light,
    Dark,
    /// The one of the system, followed when it changes
    #[default]
    System,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Choice::Light => "Light",
            Choice::Dark => "Dark",
            Choice::System => "System",
        }
    }

    /// From the name given at launch, for screenshots: light, dark or system
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_name(name: &str) -> Option<Choice> {
        match name {
            "light" => Some(Choice::Light),
            "dark" => Some(Choice::Dark),
            "system" => Some(Choice::System),
            _ => None,
        }
    }
}

impl From<Choice> for ThemePreference {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Light => ThemePreference::Light,
            Choice::Dark => ThemePreference::Dark,
            Choice::System => ThemePreference::System,
        }
    }
}

/// The colors that change with the theme. Everything else (the accent, the colors of the
/// states) reads on both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    /// Window frame, behind the inset content
    pub chrome: Color32,
    /// Content panels
    pub bg: Color32,
    /// What floats: menus, toasts, tooltips
    pub panel: Color32,
    /// Buttons and controls
    pub controls: Color32,
    /// Wells and inputs
    pub sunken: Color32,
    /// Ink: one color, four levels. The first three pass 4.5:1 on the surfaces, the fourth is
    /// for idle icons and disabled controls only.
    pub ink: [Color32; 4],
    /// Lines and washes: the ink laid over any surface, so that states read the same everywhere
    pub line: Color32,
    pub wash: Color32,
    pub wash_selected: Color32,
    pub wash_hover: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub success: Color32,
    /// The one shadow, for what floats
    pub shadow: Shadow,
}

pub const DARK: Palette = Palette {
    dark: true,
    chrome: Color32::from_rgb(0x0b, 0x0c, 0x0e),
    bg: Color32::from_rgb(0x13, 0x14, 0x17),
    panel: Color32::from_rgb(0x18, 0x19, 0x1d),
    controls: Color32::from_rgb(0x1f, 0x21, 0x25),
    sunken: Color32::from_rgb(0x08, 0x09, 0x0b),
    ink: inks([0xec, 0xee, 0xf1], [1.0, 0.72, 0.56, 0.40]),
    line: tint(255, 0.12),
    wash: tint(255, 0.05),
    wash_selected: tint(255, 0.08),
    wash_hover: tint(255, 0.10),
    warning: Color32::from_rgb(0xf0, 0xb4, 0x3c),
    error: Color32::from_rgb(0xf2, 0x5f, 0x5c),
    success: Color32::from_rgb(0x4c, 0xc7, 0x8a),
    shadow: Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(140),
    },
};

pub const LIGHT: Palette = Palette {
    dark: false,
    chrome: Color32::from_rgb(0xec, 0xee, 0xf1),
    bg: Color32::from_rgb(0xfb, 0xfb, 0xfc),
    panel: Color32::from_rgb(0xff, 0xff, 0xff),
    controls: Color32::from_rgb(0xe8, 0xea, 0xee),
    sunken: Color32::from_rgb(0xdf, 0xe2, 0xe7),
    // Dark ink is thinner than light ink at the same alpha: its levels are a little stronger
    ink: inks([0x16, 0x18, 0x1d], [1.0, 0.78, 0.64, 0.50]),
    line: tint(0, 0.12),
    wash: tint(0, 0.04),
    wash_selected: tint(0, 0.06),
    wash_hover: tint(0, 0.08),
    warning: Color32::from_rgb(0xb8, 0x7a, 0x0b),
    error: Color32::from_rgb(0xd6, 0x3a, 0x37),
    success: Color32::from_rgb(0x1f, 0x9d, 0x60),
    shadow: Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(36),
    },
};

const fn inks(rgb: [u8; 3], alphas: [f32; 4]) -> [Color32; 4] {
    [
        ink_at(rgb, alphas[0]),
        ink_at(rgb, alphas[1]),
        ink_at(rgb, alphas[2]),
        ink_at(rgb, alphas[3]),
    ]
}

const fn ink_at(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(rgb[0], rgb[1], rgb[2], (alpha * 255.0) as u8)
}

const fn tint(level: u8, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied_const(level, level, level, (alpha * 255.0) as u8)
}

/// Whether the light palette is the one in use: set once per frame from egui's theme
static LIGHT_IN_USE: AtomicBool = AtomicBool::new(false);

/// The palette in use
pub fn palette() -> &'static Palette {
    if LIGHT_IN_USE.load(Ordering::Relaxed) {
        &LIGHT
    } else {
        &DARK
    }
}

/// Follows egui's theme, which follows the choice and the system: once per frame, before drawing
pub fn follow(ctx: &egui::Context) {
    let light = ctx.theme() == Theme::Light;
    LIGHT_IN_USE.store(light, Ordering::Relaxed);
}

pub fn chrome() -> Color32 {
    palette().chrome
}
pub fn bg() -> Color32 {
    palette().bg
}
pub fn panel() -> Color32 {
    palette().panel
}
pub fn controls() -> Color32 {
    palette().controls
}
pub fn sunken() -> Color32 {
    palette().sunken
}
pub fn ink() -> Color32 {
    palette().ink[0]
}
pub fn ink_2() -> Color32 {
    palette().ink[1]
}
pub fn ink_3() -> Color32 {
    palette().ink[2]
}
pub fn ink_4() -> Color32 {
    palette().ink[3]
}
pub fn line() -> Color32 {
    palette().line
}
pub fn wash() -> Color32 {
    palette().wash
}
pub fn wash_selected() -> Color32 {
    palette().wash_selected
}
pub fn wash_hover() -> Color32 {
    palette().wash_hover
}
pub fn warning() -> Color32 {
    palette().warning
}
pub fn error() -> Color32 {
    palette().error
}
pub fn success() -> Color32 {
    palette().success
}
pub fn shadow() -> Shadow {
    palette().shadow
}

/// `color` laid over `surface`, as one opaque color: for drawings made of several shapes, whose
/// overlaps would show if each were translucent
pub fn over(color: Color32, surface: Color32) -> Color32 {
    // Color32 is premultiplied
    let a = color.a() as u16;
    let mix = |c: u8, s: u8| (c as u16 + s as u16 * (255 - a) / 255).min(255) as u8;
    Color32::from_rgb(
        mix(color.r(), surface.r()),
        mix(color.g(), surface.g()),
        mix(color.b(), surface.b()),
    )
}

/// The one accent: primary action, selection, focus and the playhead
pub const ACCENT: Color32 = Color32::from_rgb(0x2f, 0x8c, 0xff);

// Shapes

/// Corners of everything pressable
pub const CONTROL_RADIUS: u8 = 3;
pub const CONTROL_HEIGHT: f32 = 30.0;
/// Corners of the inset content panel
pub const PANEL_RADIUS: u8 = 8;
/// Frame around the inset content
pub const PANEL_GAP: i8 = 8;
pub const ICON_SIZE: f32 = 16.0;

// Type

pub const MONO: FontFamily = FontFamily::Monospace;

pub fn mono(size: f32) -> FontId {
    FontId::new(size, MONO)
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Inter at weight 500: buttons and tabs
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

/// Inter at weight 600: titles
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

const MEDIUM: &str = "medium";
const SEMIBOLD: &str = "semibold";

/// Variable fonts cut down for the web build: see `assets/fonts/README.md`
const INTER: &[u8] = include_bytes!("../assets/fonts/Inter-Variable.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../assets/fonts/GeistMono-Variable.ttf");

/// Inter for text and Geist Mono for numbers and labels, each at the weights we use. egui's
/// own fonts stay behind them, for the characters they don't have.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let at_weight = |bytes: &'static [u8], weight: f32| {
        Arc::new(FontData::from_static(bytes).tweak(FontTweak {
            coords: VariationCoords::new([("wght", weight)]),
            ..FontTweak::default()
        }))
    };
    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    for (family, name, bytes, weight, fallback) in [
        (
            FontFamily::Proportional,
            "inter",
            INTER,
            400.0,
            &proportional,
        ),
        (
            FontFamily::Name(MEDIUM.into()),
            "inter-medium",
            INTER,
            500.0,
            &proportional,
        ),
        (
            FontFamily::Name(SEMIBOLD.into()),
            "inter-semibold",
            INTER,
            600.0,
            &proportional,
        ),
        (
            FontFamily::Monospace,
            "geist-mono",
            GEIST_MONO,
            400.0,
            &monospace,
        ),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), at_weight(bytes, weight));
        let mut names = vec![name.to_owned()];
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    }
    ctx.set_fonts(fonts);
}

/// One color per channel, the same in the charts, the telemetry and the track. Channels with no
/// color of their own are drawn in ink. The light theme takes deeper ones, readable on white.
pub fn channel_color(channel: Channel) -> Color32 {
    let dark = palette().dark;
    let pick = |on_dark: [u8; 3], on_light: [u8; 3]| {
        let [r, g, b] = if dark { on_dark } else { on_light };
        Color32::from_rgb(r, g, b)
    };
    match channel {
        Channel::HeightAboveTakeoff | Channel::AltitudeMsl | Channel::VisionHeight => {
            pick([0x59, 0xc3, 0xe8], [0x15, 0x86, 0xb8])
        }
        Channel::HorizontalSpeed => pick([0x5f, 0xd3, 0x8d], [0x1e, 0x95, 0x55]),
        Channel::VerticalSpeed => pick([0xf0, 0x7f, 0xa8], [0xd0, 0x3f, 0x76]),
        Channel::Battery(_, BatteryChannel::ChargeLevel | BatteryChannel::Voltage) => {
            pick([0xf0, 0xb9, 0x4a], [0xb3, 0x78, 0x05])
        }
        Channel::DistanceToHome | Channel::DistanceTraveled => {
            pick([0xb6, 0x8c, 0xf5], [0x85, 0x55, 0xd8])
        }
        Channel::Signal(_) => pick([0x8f, 0xa3, 0xb8], [0x5a, 0x6e, 0x84]),
        _ => ink_2(),
    }
}

/// The colors of the states, each with one meaning, as in the Rerun export: blue the normal
/// flight, orange what the aircraft does by itself, aqua the assisted modes, yellow the modes
/// with less protection, gray the rest
pub mod states {
    use egui::Color32;

    pub const NORMAL: Color32 = Color32::from_rgb(57, 135, 229);
    pub const AUTOMATIC: Color32 = Color32::from_rgb(217, 89, 38);
    pub const ASSISTED: Color32 = Color32::from_rgb(25, 158, 112);
    pub const NEUTRAL: Color32 = Color32::from_rgb(137, 135, 129);
}

/// The color of a state's value, None for a value that isn't drawn (off, standby)
pub fn state_color(channel: Channel, value: &StateValue) -> Option<Color32> {
    use StateCategory as C;
    let on = value.category == C::On;
    match channel {
        Channel::OnGround => Some(if on { states::NEUTRAL } else { states::NORMAL }),
        Channel::MotorsOn => on.then_some(success()),
        Channel::GoHomeStatus => on.then_some(states::AUTOMATIC),
        Channel::Flag(Flag::CriticalBattery | Flag::MotorBlocked) => on.then_some(error()),
        Channel::Flag(_) => on.then_some(warning()),
        _ => match value.category {
            C::Off => None,
            C::Positioning => Some(states::NORMAL),
            C::Sport | C::Attitude | C::Manual => Some(warning()),
            C::Intelligent => Some(states::ASSISTED),
            C::Takeoff | C::Landing | C::ReturnHome => Some(states::AUTOMATIC),
            C::On | C::Other => Some(states::NEUTRAL),
        },
    }
}

/// Sets the style of the whole app, for both themes, and the theme chosen
pub fn apply(ctx: &egui::Context, choice: Choice) {
    install_fonts(ctx);
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK));
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT));
    ctx.set_theme(choice);
    follow(ctx);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, semibold(20.0)),
            (TextStyle::Body, body(14.0)),
            (TextStyle::Button, medium(14.0)),
            (TextStyle::Small, body(12.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = egui::vec2(8.0, 6.0);
        spacing.button_padding = egui::vec2(12.0, 6.0);
        spacing.interact_size.y = CONTROL_HEIGHT;
        spacing.menu_margin = Margin::same(6);
        spacing.scroll = egui::style::ScrollStyle::floating();
        spacing.scroll.bar_width = 6.0;
    });
}

fn visuals(p: &Palette) -> Visuals {
    let mut visuals = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let ink = p.ink[0];
    visuals.override_text_color = None;
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.panel;
    visuals.window_stroke = Stroke::new(1.0, p.line);
    visuals.window_shadow = p.shadow;
    visuals.popup_shadow = p.shadow;
    visuals.window_corner_radius = CornerRadius::same(PANEL_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
    visuals.extreme_bg_color = p.sunken;
    visuals.faint_bg_color = p.wash;
    visuals.weak_text_color = Some(p.ink[2]);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.text_cursor.stroke = Stroke::new(2.0, ink);
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let radius = CornerRadius::same(CONTROL_RADIUS);
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.noninteractive, Color32::TRANSPARENT),
        (&mut widgets.inactive, p.controls),
        (&mut widgets.hovered, p.controls),
        (&mut widgets.active, p.controls),
        (&mut widgets.open, p.controls),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, p.line);
        state.fg_stroke = Stroke::new(1.0, ink);
        state.corner_radius = radius;
        // Widgets don't grow on hover
        state.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.wash_hover);
    widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast ratio of the WCAG, of `ink` laid over `surface`
    fn contrast(ink: Color32, surface: Color32) -> f32 {
        let over = |c: u8, s: u8, a: u8| {
            let a = a as f32 / 255.0;
            // Unmultiplied: ink colors are made with from_rgba_unmultiplied
            c as f32 * a + s as f32 * (1.0 - a)
        };
        let [r, g, b, a] = ink.to_srgba_unmultiplied();
        let blended = [
            over(r, surface.r(), a),
            over(g, surface.g(), a),
            over(b, surface.b(), a),
        ];
        let luminance = |rgb: [f32; 3]| {
            let lin = |c: f32| {
                let c = c / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
        };
        let l1 = luminance(blended);
        let l2 = luminance([surface.r() as f32, surface.g() as f32, surface.b() as f32]);
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    #[test]
    fn text_levels_are_readable_on_every_surface() {
        for p in [DARK, LIGHT] {
            for surface in [p.chrome, p.bg, p.panel, p.controls] {
                for ink in &p.ink[..3] {
                    assert!(contrast(*ink, surface) >= 4.5, "{ink:?} on {surface:?}");
                }
                // Idle icons and controls: 3:1
                assert!(
                    contrast(p.ink[3], surface) >= 3.0,
                    "{:?} on {surface:?}",
                    p.ink[3]
                );
            }
        }
    }

    #[test]
    fn over_is_opaque_and_keeps_opaque_colors() {
        let [ink, .., ink_4] = DARK.ink;
        assert_eq!(over(ink, DARK.bg), ink);
        let blended = over(ink_4, DARK.bg);
        assert_eq!(blended.a(), 255);
        assert!(blended.r() > DARK.bg.r() && blended.r() < ink.r());
    }

    #[test]
    fn fonts_have_the_weights_we_use() {
        for bytes in [INTER, GEIST_MONO] {
            let axes = FontData::from_static(bytes).variation_axes();
            let weight = axes
                .iter()
                .find(|axis| axis.tag == "wght")
                .expect("a weight axis");
            assert!(
                weight.range.min <= 400.0 && weight.range.max >= 600.0,
                "{weight:?}"
            );
        }
    }

    #[test]
    fn channel_colors_are_readable_on_the_panels() {
        for (light, p) in [(false, DARK), (true, LIGHT)] {
            LIGHT_IN_USE.store(light, Ordering::Relaxed);
            for channel in [
                Channel::HeightAboveTakeoff,
                Channel::HorizontalSpeed,
                Channel::VerticalSpeed,
                Channel::Battery(flight_model::BatteryId::Total, BatteryChannel::ChargeLevel),
                Channel::DistanceToHome,
                Channel::Signal(flight_model::Link::Uplink),
            ] {
                assert!(
                    contrast(channel_color(channel), p.bg) >= 3.0,
                    "{channel:?} {light}"
                );
            }
        }
        LIGHT_IN_USE.store(false, Ordering::Relaxed);
    }
}
