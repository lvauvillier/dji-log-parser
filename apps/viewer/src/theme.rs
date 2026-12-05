//! Design tokens and the egui style made from them. Every color, size and font of the viewer comes
//! from here: panels and widgets never pick their own.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Margin,
    Stroke, TextStyle, Visuals,
};
use flight_model::{BatteryChannel, Channel, Flag, StateCategory, StateValue};

// Surfaces, in steps of near-black

/// Window frame, behind the inset content
pub const CHROME: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x0e);
/// Content panels
pub const BG: Color32 = Color32::from_rgb(0x13, 0x14, 0x17);
/// What floats: menus, toasts, tooltips
pub const PANEL: Color32 = Color32::from_rgb(0x18, 0x19, 0x1d);
/// Buttons and controls
pub const CONTROLS: Color32 = Color32::from_rgb(0x1f, 0x21, 0x25);
/// Wells and inputs
pub const SUNKEN: Color32 = Color32::from_rgb(0x08, 0x09, 0x0b);

// Ink: one color, four levels. The first three pass 4.5:1 on `BG`, the fourth is for idle icons
// and disabled controls only.

pub const INK: Color32 = Color32::from_rgb(0xec, 0xee, 0xf1);
pub const INK_2: Color32 = ink(0.72);
pub const INK_3: Color32 = ink(0.56);
pub const INK_4: Color32 = ink(0.40);

const fn ink(alpha: f32) -> Color32 {
    let a = (alpha * 255.0) as u8;
    Color32::from_rgba_unmultiplied_const(0xec, 0xee, 0xf1, a)
}

// Lines and washes: white laid over any surface, so states read the same everywhere

pub const LINE: Color32 = white(0.12);
pub const WASH: Color32 = white(0.05);
pub const WASH_SELECTED: Color32 = white(0.08);
pub const WASH_HOVER: Color32 = white(0.10);

const fn white(alpha: f32) -> Color32 {
    let a = (alpha * 255.0) as u8;
    Color32::from_rgba_unmultiplied_const(255, 255, 255, a)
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
pub const WARNING: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x3c);
pub const ERROR: Color32 = Color32::from_rgb(0xf2, 0x5f, 0x5c);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4c, 0xc7, 0x8a);

// Shapes

/// Corners of everything pressable
pub const CONTROL_RADIUS: u8 = 3;
pub const CONTROL_HEIGHT: f32 = 30.0;
/// Corners of the inset content panel
pub const PANEL_RADIUS: u8 = 8;
/// Frame around the inset content
pub const PANEL_GAP: i8 = 8;
pub const ICON_SIZE: f32 = 16.0;
/// The one shadow, for what floats
pub const SHADOW: Shadow = Shadow {
    offset: [0, 8],
    blur: 24,
    spread: 0,
    color: Color32::from_black_alpha(140),
};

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
/// color of their own are drawn in ink.
pub fn channel_color(channel: Channel) -> Color32 {
    match channel {
        Channel::HeightAboveTakeoff | Channel::AltitudeMsl | Channel::VisionHeight => {
            Color32::from_rgb(0x59, 0xc3, 0xe8)
        }
        Channel::HorizontalSpeed => Color32::from_rgb(0x5f, 0xd3, 0x8d),
        Channel::VerticalSpeed => Color32::from_rgb(0xf0, 0x7f, 0xa8),
        Channel::Battery(_, BatteryChannel::ChargeLevel | BatteryChannel::Voltage) => {
            Color32::from_rgb(0xf0, 0xb9, 0x4a)
        }
        Channel::DistanceToHome | Channel::DistanceTraveled => Color32::from_rgb(0xb6, 0x8c, 0xf5),
        Channel::Signal(_) => Color32::from_rgb(0x8f, 0xa3, 0xb8),
        _ => INK_2,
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
        Channel::MotorsOn => on.then_some(SUCCESS),
        Channel::GoHomeStatus => on.then_some(states::AUTOMATIC),
        Channel::Flag(Flag::CriticalBattery | Flag::MotorBlocked) => on.then_some(ERROR),
        Channel::Flag(_) => on.then_some(WARNING),
        _ => match value.category {
            C::Off => None,
            C::Positioning => Some(states::NORMAL),
            C::Sport | C::Attitude | C::Manual => Some(WARNING),
            C::Intelligent => Some(states::ASSISTED),
            C::Takeoff | C::Landing | C::ReturnHome => Some(states::AUTOMATIC),
            C::On | C::Other => Some(states::NEUTRAL),
        },
    }
}

/// Sets the style of the whole app
pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals(visuals());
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

fn visuals() -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.window_shadow = SHADOW;
    visuals.popup_shadow = SHADOW;
    visuals.window_corner_radius = CornerRadius::same(PANEL_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(CONTROL_RADIUS);
    visuals.extreme_bg_color = SUNKEN;
    visuals.faint_bg_color = WASH;
    visuals.weak_text_color = Some(INK_3);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.text_cursor.stroke = Stroke::new(2.0, INK);
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let radius = CornerRadius::same(CONTROL_RADIUS);
    let widgets = &mut visuals.widgets;
    for (state, fill, text) in [
        (&mut widgets.noninteractive, Color32::TRANSPARENT, INK),
        (&mut widgets.inactive, CONTROLS, INK),
        (&mut widgets.hovered, CONTROLS, INK),
        (&mut widgets.active, CONTROLS, INK),
        (&mut widgets.open, CONTROLS, INK),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, LINE);
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = radius;
        // Widgets don't grow on hover
        state.expansion = 0.0;
    }
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.hovered.bg_stroke = Stroke::new(1.0, WASH_HOVER);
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
        for surface in [CHROME, BG, PANEL, CONTROLS] {
            for ink in [INK, INK_2, INK_3] {
                assert!(contrast(ink, surface) >= 4.5, "{ink:?} on {surface:?}");
            }
            // Idle icons and controls: 3:1
            assert!(contrast(INK_4, surface) >= 3.0, "INK_4 on {surface:?}");
        }
    }

    #[test]
    fn over_is_opaque_and_keeps_opaque_colors() {
        assert_eq!(over(INK, BG), INK);
        let blended = over(INK_4, BG);
        assert_eq!(blended.a(), 255);
        assert!(blended.r() > BG.r() && blended.r() < INK.r());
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
        for channel in [
            Channel::HeightAboveTakeoff,
            Channel::HorizontalSpeed,
            Channel::VerticalSpeed,
            Channel::DistanceToHome,
        ] {
            assert!(contrast(channel_color(channel), BG) >= 3.0, "{channel:?}");
        }
    }
}
