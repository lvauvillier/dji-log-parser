//! The viewer's own widgets: plain functions over `allocate_exact_size` and the painter, styled by
//! the theme only. Each reports its role and label to AccessKit.

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Response, Role, Sense, Stroke, StrokeKind,
    TextFormat, Ui, Vec2, WidgetInfo,
};

use super::icons::{self, Icon};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The strongest action of a view: an inverted block
    Primary,
    /// A plain control
    Secondary,
    /// No fill until hovered
    Quiet,
}

/// A button with an optional icon
pub fn button(ui: &mut Ui, kind: Kind, icon: Option<Icon>, label: &str) -> Response {
    let font = theme::medium(14.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let icon_width = icon.map_or(0.0, |_| theme::ICON_SIZE + 6.0);
    let size = Vec2::new(galley.size().x + icon_width + 24.0, theme::CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    if ui.is_rect_visible(rect) {
        // Disabled, a button is drawn as a secondary one: egui already fades a disabled Ui, and
        // the dark label of a primary button would vanish on its faded fill
        let (fill, ink) = match (kind, enabled) {
            (Kind::Primary, true) => (theme::INK, theme::CHROME),
            (Kind::Primary | Kind::Secondary, _) => (theme::CONTROLS, theme::INK),
            (Kind::Quiet, _) => (Color32::TRANSPARENT, theme::INK_2),
        };
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        painter.rect_filled(rect, radius, fill);
        if response.hovered() || response.has_focus() {
            let wash = if kind == Kind::Primary {
                Color32::from_black_alpha(30)
            } else {
                theme::WASH_HOVER
            };
            painter.rect_filled(rect, radius, wash);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme::ACCENT),
                StrokeKind::Outside,
            );
        }
        let mut x = rect.left() + 12.0;
        if let Some(icon) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(x + theme::ICON_SIZE / 2.0, rect.center().y),
                Vec2::splat(theme::ICON_SIZE),
            );
            icons::paint(painter, icon_rect, icon, ink);
            x += icon_width;
        }
        painter.galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// An icon with a wash on hover, and its tooltip
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    let size = Vec2::splat(theme::CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tooltip));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, radius, theme::WASH_HOVER);
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme::ACCENT),
                StrokeKind::Outside,
            );
        }
        let ink = if response.hovered() {
            theme::INK
        } else {
            theme::INK_2
        };
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon_rect, icon, faded(ink, enabled));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// An icon button that stays lit while on
pub fn toggle_icon(ui: &mut Ui, icon: Icon, tooltip: &str, on: bool) -> Response {
    let size = Vec2::splat(theme::CONTROL_HEIGHT - 4.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, tooltip));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if on {
            painter.rect_filled(rect, radius, theme::CONTROLS);
        } else if response.hovered() {
            painter.rect_filled(rect, radius, theme::WASH_HOVER);
        }
        let ink = if on || response.hovered() {
            theme::INK
        } else {
            theme::INK_3
        };
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, icon_rect, icon, faded(ink, enabled));
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// One choice in a list that opens on a click, for choices too many to show side by side.
/// Returns the newly chosen index.
pub fn dropdown(ui: &mut Ui, id: &str, options: &[&str], selected: usize) -> Option<usize> {
    let font = theme::mono(12.0);
    let text = |label: &str| egui::RichText::new(label).font(font.clone());
    let mut chosen = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(text(options.get(selected).copied().unwrap_or("")).color(theme::INK))
        .width(64.0)
        .height(f32::INFINITY)
        .show_ui(ui, |ui| {
            for (index, label) in options.iter().enumerate() {
                if ui
                    .selectable_label(index == selected, text(label))
                    .clicked()
                    && index != selected
                {
                    chosen = Some(index);
                }
            }
        });
    chosen
}

/// A label turned on or off, drawn as one segment of [`segmented`]
pub fn toggle_text(ui: &mut Ui, label: &str, on: bool) -> Response {
    let font = theme::mono(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let height = theme::CONTROL_HEIGHT - 4.0;
    let size = Vec2::new(galley.size().x + 16.0, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, label));
    let radius = CornerRadius::same(theme::CONTROL_RADIUS);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::SUNKEN);
    if on {
        painter.rect_filled(rect.shrink(2.0), radius, theme::CONTROLS);
    } else if response.hovered() {
        painter.rect_filled(rect.shrink(2.0), radius, theme::WASH);
    }
    let ink = if on { theme::INK } else { theme::INK_3 };
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// One choice among a few, side by side. Returns the newly chosen index.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: usize) -> Option<usize> {
    let font = theme::mono(12.0);
    let galleys: Vec<_> = options
        .iter()
        .map(|text| {
            ui.painter()
                .layout_no_wrap((*text).to_owned(), font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 16.0).collect();
    let height = theme::CONTROL_HEIGHT - 4.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(widths.iter().sum(), height), Sense::hover());
    let radius = CornerRadius::same(theme::CONTROL_RADIUS);
    ui.painter().rect_filled(rect, radius, theme::SUNKEN);

    let mut chosen = None;
    let mut x = rect.left();
    for (index, (galley, width)) in galleys.into_iter().zip(widths).enumerate() {
        let cell = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(width, height));
        x += width;
        let id = ui.scope_id().with(("segment", options[index]));
        let response = ui.interact(cell, id, Sense::click());
        let is_selected = index == selected;
        response.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, true, is_selected, options[index])
        });
        let painter = ui.painter();
        if is_selected {
            painter.rect_filled(cell.shrink(2.0), radius, theme::CONTROLS);
        } else if response.hovered() {
            painter.rect_filled(cell.shrink(2.0), radius, theme::WASH);
        }
        let ink = if is_selected {
            theme::INK
        } else {
            theme::INK_3
        };
        painter.galley(cell.center() - galley.size() / 2.0, galley, ink);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_selected {
            chosen = Some(index);
        }
    }
    chosen
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    #[expect(
        dead_code,
        reason = "part of the design system, used by the panels of v0.1"
    )]
    Accent,
    Warning,
    Error,
}

/// A small label in a pill
pub fn badge(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let color = match tone {
        Tone::Neutral => theme::INK_2,
        Tone::Accent => theme::ACCENT,
        Tone::Warning => theme::WARNING,
        Tone::Error => theme::ERROR,
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::mono(11.0), color);
    let size = galley.size() + Vec2::new(12.0, 6.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.14));
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// A heading for a group of controls or values: mono, upper case, spaced letters
pub fn section_label(ui: &mut Ui, text: &str) -> Response {
    let job = caps(text, theme::mono(11.0), theme::INK_3);
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    ui.painter().galley(rect.min, galley, theme::INK_3);
    response
}

/// Upper case text with letters 0.15 em apart
pub fn caps(text: &str, font: FontId, color: Color32) -> LayoutJob {
    let spacing = font.size * 0.15;
    let mut job = LayoutJob::default();
    job.append(
        &text.to_uppercase(),
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

/// A value with its label and unit, in digits of equal width so that it doesn't jitter while it
/// updates. `None` shows a dash. `color` marks the channel, as in the charts.
pub fn value_readout(
    ui: &mut Ui,
    color: Option<Color32>,
    label: &str,
    value: Option<f64>,
    precision: usize,
    unit: &str,
) -> Response {
    // A missing value (NaN, a battery not read yet) shows as a dash
    let text = value
        .filter(|v| v.is_finite())
        .map_or_else(|| "—".to_owned(), |v| number(v, precision));
    let unit = if value.is_some() { unit } else { "" };
    text_readout(ui, color, label, &text, unit)
}

/// A label above a value in text, with its unit when it has one
pub fn text_readout(
    ui: &mut Ui,
    color: Option<Color32>,
    label: &str,
    text: &str,
    unit: &str,
) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(color) = color {
                let (swatch, _) = ui.allocate_exact_size(Vec2::new(3.0, 10.0), Sense::hover());
                ui.painter().rect_filled(swatch, 1.0, color);
            }
            section_label(ui, label);
        });
        let mut job = LayoutJob::default();
        job.append(text, 0.0, TextFormat::simple(theme::mono(20.0), theme::INK));
        if !unit.is_empty() {
            job.append(
                unit,
                4.0,
                TextFormat::simple(theme::mono(12.0), theme::INK_3),
            );
        }
        let galley = ui.painter().layout_job(job);
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        let spoken = format!("{label}: {text} {unit}");
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        ui.painter().galley(rect.min, galley, theme::INK);
    })
    .response
}

/// A centered message with an icon, for empty panels
pub fn placeholder(ui: &mut Ui, icon: Icon, title: &str, detail: &str) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let center = rect.center();
    let icon_rect = egui::Rect::from_center_size(center - Vec2::new(0.0, 28.0), Vec2::splat(28.0));
    icons::paint(painter, icon_rect, icon, theme::INK_4);
    painter.text(
        center + Vec2::new(0.0, 2.0),
        Align2::CENTER_CENTER,
        title,
        theme::body(14.0),
        theme::INK_2,
    );
    painter.text(
        center + Vec2::new(0.0, 22.0),
        Align2::CENTER_CENTER,
        detail,
        theme::body(12.0),
        theme::INK_3,
    );
    ui.allocate_rect(rect, Sense::hover());
}

/// `v` with `precision` decimals, never "-0.0"
pub fn number(v: f64, precision: usize) -> String {
    let text = format!("{v:.precision$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_owned(),
        _ => text,
    }
}

fn faded(color: Color32, enabled: bool) -> Color32 {
    if enabled {
        color
    } else {
        color.gamma_multiply(0.4)
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers_have_no_negative_zero() {
        assert_eq!(number(-0.04, 1), "0.0");
        assert_eq!(number(-0.0, 0), "0");
        assert_eq!(number(-0.06, 1), "-0.1");
        assert_eq!(number(12.345, 2), "12.35");
    }
}
