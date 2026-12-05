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
            (Kind::Primary, true) => (theme::ink(), theme::chrome()),
            (Kind::Primary | Kind::Secondary, _) => (theme::controls(), theme::ink()),
            (Kind::Quiet, _) => (Color32::TRANSPARENT, theme::ink_2()),
        };
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        painter.rect_filled(rect, radius, fill);
        if response.hovered() || response.has_focus() {
            let wash = if kind == Kind::Primary {
                Color32::from_black_alpha(30)
            } else {
                theme::wash_hover()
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

/// The height of the compact controls that sit side by side in a bar: dropdowns and small icon
/// buttons
pub const COMPACT_HEIGHT: f32 = theme::CONTROL_HEIGHT - 6.0;

/// An icon with a wash on hover, and its tooltip
pub fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    icon_button_sized(ui, icon, tooltip, theme::CONTROL_HEIGHT)
}

/// An icon button as high as the dropdowns beside it
pub fn compact_icon_button(ui: &mut Ui, icon: Icon, tooltip: &str) -> Response {
    icon_button_sized(ui, icon, tooltip, COMPACT_HEIGHT)
}

fn icon_button_sized(ui: &mut Ui, icon: Icon, tooltip: &str, side: f32) -> Response {
    let size = Vec2::splat(side);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tooltip));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, radius, theme::wash_hover());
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
            theme::ink()
        } else {
            theme::ink_2()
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
    const HEIGHT: f32 = COMPACT_HEIGHT;
    const PAD: f32 = 8.0;
    const CHEVRON: f32 = 7.0;
    const CHECK: f32 = 9.0;
    let font = theme::mono(12.0);
    let layout = |ui: &Ui, label: &str| {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER)
    };
    let current = options.get(selected).copied().unwrap_or("");
    // The button fits the current choice; the list, the longest one
    let widest = options
        .iter()
        .map(|label| layout(ui, label).size().x)
        .fold(0.0, f32::max);
    let width = PAD + layout(ui, current).size().x + 6.0 + CHEVRON + PAD;
    let list_width = (PAD + widest + 10.0 + CHECK + PAD).max(width);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::click());
    let response = response.with_new_rect(rect);
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, enabled, current));
    let popup_id = ui.make_persistent_id(id);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(theme::CONTROL_RADIUS);
        if open {
            painter.rect_filled(rect, radius, theme::wash_hover());
        } else if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, radius, theme::wash());
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme::ACCENT),
                StrokeKind::Outside,
            );
        }
        let lit = open || response.hovered();
        let ink = faded(if lit { theme::ink() } else { theme::ink_2() }, enabled);
        let galley = layout(ui, current);
        let painter = ui.painter();
        painter.galley(
            egui::pos2(rect.left() + PAD, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
        chevron(
            painter,
            egui::pos2(rect.right() - PAD - CHEVRON / 2.0, rect.center().y),
            faded(if lit { theme::ink_2() } else { theme::ink_3() }, enabled),
        );
    }

    let mut chosen = None;
    egui::Popup::menu(&response)
        .id(popup_id)
        .gap(2.0)
        .width(list_width)
        // Opens toward the middle of the window, so that a list wider than its button stays in
        .align(if rect.center().x > ui.ctx().content_rect().center().x {
            egui::RectAlign::BOTTOM_END
        } else {
            egui::RectAlign::BOTTOM_START
        })
        .frame(popup_frame())
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 3.0);
            let row_width = ui.available_width().max(list_width - 6.0);
            for (index, label) in options.iter().enumerate() {
                let is_selected = index == selected;
                let (row, response) =
                    ui.allocate_exact_size(Vec2::new(row_width, HEIGHT), Sense::click());
                response.widget_info(|| {
                    WidgetInfo::selected(Role::ListBoxOption, true, is_selected, *label)
                });
                let painter = ui.painter();
                let radius = CornerRadius::same(theme::CONTROL_RADIUS);
                if response.hovered() {
                    painter.rect_filled(row, radius, theme::wash_hover());
                }
                if is_selected {
                    // A check on the right marks the current choice
                    check(
                        painter,
                        egui::pos2(row.right() - PAD - CHECK / 2.0, row.center().y),
                        theme::ink_2(),
                    );
                }
                let ink = if is_selected || response.hovered() {
                    theme::ink()
                } else {
                    theme::ink_2()
                };
                let galley = layout(ui, label);
                ui.painter().galley(
                    egui::pos2(row.left() + PAD, row.center().y - galley.size().y / 2.0),
                    galley,
                    ink,
                );
                if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !is_selected {
                    chosen = Some(index);
                }
            }
        });
    response.on_hover_cursor(CursorIcon::PointingHand);
    chosen
}

/// The frame of the lists that open over the content: dropdowns and menus
pub fn popup_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::line()))
        // The same margin as between the rows, and corners that follow theirs
        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS + 3))
        .inner_margin(egui::Margin::same(3))
        .shadow(theme::shadow())
}

/// A heading over a group of rows of a menu
pub fn menu_heading(ui: &mut Ui, text: &str) {
    let job = caps(text, theme::mono(10.0), theme::ink_3());
    let galley = ui.painter().layout_job(job);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.bottom() - galley.size().y - 4.0),
        galley,
        theme::ink_3(),
    );
}

/// A row of a menu: an icon, a label, a detail below it, and a check when `checked`
pub fn menu_row(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    detail: Option<&str>,
    checked: bool,
) -> Response {
    const PAD: f32 = 8.0;
    let height = if detail.is_some() {
        40.0
    } else {
        COMPACT_HEIGHT
    };
    let width = ui.available_width();
    let (row, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::MenuItem, enabled, checked, label));
    if ui.is_rect_visible(row) {
        let painter = ui.painter();
        if response.hovered() && enabled {
            painter.rect_filled(
                row,
                CornerRadius::same(theme::CONTROL_RADIUS),
                theme::wash_hover(),
            );
        }
        let lit = response.hovered() || checked;
        let ink = faded(if lit { theme::ink() } else { theme::ink_2() }, enabled);
        let mut x = row.left() + PAD;
        if let Some(icon) = icon {
            let size = if detail.is_some() { 18.0 } else { 14.0 };
            let rect = egui::Rect::from_center_size(
                egui::pos2(x + size / 2.0, row.center().y),
                Vec2::splat(size),
            );
            icons::paint(painter, rect, icon, faded(theme::ink_2(), enabled));
            x += size + 8.0;
        }
        let galley = painter.layout_no_wrap(label.to_owned(), theme::body(13.0), ink);
        match detail {
            Some(detail) => {
                let small =
                    painter.layout_no_wrap(detail.to_owned(), theme::body(11.5), theme::ink_3());
                let top = row.center().y - (galley.size().y + small.size().y) / 2.0;
                let below = top + galley.size().y;
                painter.galley(egui::pos2(x, top), galley, ink);
                painter.galley(egui::pos2(x, below), small, theme::ink_3());
            }
            None => {
                painter.galley(
                    egui::pos2(x, row.center().y - galley.size().y / 2.0),
                    galley,
                    ink,
                );
            }
        }
        if checked {
            check(
                painter,
                egui::pos2(row.right() - PAD - 4.5, row.center().y),
                theme::ink_2(),
            );
        }
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A card with a large icon above its label, at `rect`
pub fn card(ui: &mut Ui, rect: egui::Rect, icon: Icon, label: &str) -> Response {
    let id = ui.scope_id().with(("card", label));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let painter = ui.painter();
    let radius = CornerRadius::same(theme::CONTROL_RADIUS + 2);
    painter.rect_filled(rect, radius, theme::panel());
    if response.hovered() {
        painter.rect_filled(rect, radius, theme::wash_hover());
    }
    let stroke = if response.hovered() {
        theme::ink_4()
    } else {
        theme::line()
    };
    painter.rect_stroke(rect, radius, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let ink = if response.hovered() {
        theme::ink()
    } else {
        theme::ink_2()
    };
    icons::paint(
        painter,
        egui::Rect::from_center_size(rect.center() - Vec2::new(0.0, 12.0), Vec2::splat(26.0)),
        icon,
        ink,
    );
    painter.text(
        rect.center() + Vec2::new(0.0, 22.0),
        Align2::CENTER_CENTER,
        label,
        theme::body(13.0),
        ink,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A small check mark centered on a point, drawn like the chevron
fn check(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    painter.line(
        vec![
            center + Vec2::new(-4.5, 0.0),
            center + Vec2::new(-1.5, 3.0),
            center + Vec2::new(4.5, -3.0),
        ],
        Stroke::new(1.5, color),
    );
}

/// A small downward chevron centered on a point
fn chevron(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let half = Vec2::new(3.5, 2.0);
    painter.line(
        vec![
            center + Vec2::new(-half.x, -half.y),
            center + Vec2::new(0.0, half.y),
            center + Vec2::new(half.x, -half.y),
        ],
        Stroke::new(1.5, color),
    );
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
    ui.painter().rect_filled(rect, radius, theme::sunken());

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
            painter.rect_filled(cell.shrink(2.0), radius, theme::controls());
        } else if response.hovered() {
            painter.rect_filled(cell.shrink(2.0), radius, theme::wash());
        }
        let ink = if is_selected {
            theme::ink()
        } else {
            theme::ink_3()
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
        Tone::Neutral => theme::ink_2(),
        Tone::Accent => theme::ACCENT,
        Tone::Warning => theme::warning(),
        Tone::Error => theme::error(),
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
    let job = caps(text, theme::mono(11.0), theme::ink_3());
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
    ui.painter().galley(rect.min, galley, theme::ink_3());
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
        job.append(
            text,
            0.0,
            TextFormat::simple(theme::mono(20.0), theme::ink()),
        );
        if !unit.is_empty() {
            job.append(
                unit,
                4.0,
                TextFormat::simple(theme::mono(12.0), theme::ink_3()),
            );
        }
        let galley = ui.painter().layout_job(job);
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        let spoken = format!("{label}: {text} {unit}");
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &spoken));
        ui.painter().galley(rect.min, galley, theme::ink());
    })
    .response
}

/// A centered message with an icon, for empty panels
pub fn placeholder(ui: &mut Ui, icon: Icon, title: &str, detail: &str) {
    let rect = ui.available_rect_before_wrap();
    let painter = ui.painter();
    let center = rect.center();
    let icon_rect = egui::Rect::from_center_size(center - Vec2::new(0.0, 28.0), Vec2::splat(28.0));
    icons::paint(painter, icon_rect, icon, theme::ink_4());
    painter.text(
        center + Vec2::new(0.0, 2.0),
        Align2::CENTER_CENTER,
        title,
        theme::body(14.0),
        theme::ink_2(),
    );
    painter.text(
        center + Vec2::new(0.0, 22.0),
        Align2::CENTER_CENTER,
        detail,
        theme::body(12.0),
        theme::ink_3(),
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
