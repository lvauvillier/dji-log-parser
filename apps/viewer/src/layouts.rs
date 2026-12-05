//! The layouts: tabs of the top bar, each with its own tree of panels, made empty or from a
//! template, and saved between launches. View state of the shell, not commands of the session.

use egui::{Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, Vec2};
use egui_tiles::{TileId, Tree};
use serde::{Deserialize, Serialize};

use crate::panels::{self, Pane, Template};
use crate::theme;
use crate::ui::icons::Icon;
use crate::ui::widgets;

/// The version of what is saved: another one starts again from the default layouts
const VERSION: u32 = 1;

/// A tab of the top bar and its panels
#[derive(Clone, Serialize, Deserialize)]
pub struct Layout {
    id: u64,
    pub name: String,
    /// The template it was made from, for Reset
    pub template: Option<Template>,
    pub tree: Tree<Pane>,
    /// The group of tabs shown alone
    #[serde(default)]
    pub maximized: Option<TileId>,
}

#[derive(Serialize, Deserialize)]
pub struct Layouts {
    version: u32,
    pub tabs: Vec<Layout>,
    pub active: usize,
    next_id: u64,
    /// The layout being renamed, and its new name
    #[serde(skip)]
    renaming: Option<(usize, String)>,
}

impl Default for Layouts {
    /// The Flight layout only
    fn default() -> Self {
        Layouts::of(&[Some(Template::Flight)])
    }
}

impl Layouts {
    /// Layouts from templates, `None` for an empty one; the last one open
    pub fn of(templates: &[Option<Template>]) -> Self {
        let mut layouts = Layouts {
            version: VERSION,
            tabs: Vec::new(),
            active: 0,
            next_id: 0,
            renaming: None,
        };
        for &template in templates {
            layouts.add(template);
        }
        layouts
    }

    /// What was saved, unless it is of another version or holds nothing
    pub fn loaded(self) -> Self {
        if self.version != VERSION || self.tabs.is_empty() {
            return Layouts::default();
        }
        let active = self.active.min(self.tabs.len() - 1);
        Layouts { active, ..self }
    }

    pub fn active_mut(&mut self) -> &mut Layout {
        &mut self.tabs[self.active]
    }

    /// The names of the layouts other than the open one, with their index
    pub fn others(&self) -> Vec<(usize, String)> {
        self.tabs
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != self.active)
            .map(|(index, layout)| (index, layout.name.clone()))
            .collect()
    }

    fn tree_id(id: u64) -> egui::Id {
        egui::Id::unique(("layout", id))
    }

    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Adds a layout after the others and opens it
    pub fn add(&mut self, template: Option<Template>) {
        let id = self.take_id();
        let tree_id = Layouts::tree_id(id);
        let base = template.map_or("Layout", Template::title);
        let layout = Layout {
            id,
            name: self.unique_name(base),
            template,
            tree: template.map_or_else(|| Tree::empty(tree_id), |t| t.tree(tree_id)),
            maximized: None,
        };
        self.tabs.push(layout);
        self.active = self.tabs.len() - 1;
    }

    /// A copy right after it, opened
    fn duplicate(&mut self, index: usize) {
        let id = self.take_id();
        let source = &self.tabs[index];
        let tree = match source.tree.root {
            Some(root) => Tree::new(Layouts::tree_id(id), root, source.tree.tiles.clone()),
            None => Tree::empty(Layouts::tree_id(id)),
        };
        let layout = Layout {
            id,
            name: self.unique_name(&source.name),
            template: source.template,
            tree,
            maximized: source.maximized,
        };
        self.tabs.insert(index + 1, layout);
        self.active = index + 1;
    }

    /// Back to its template
    fn reset(&mut self, index: usize) {
        let layout = &mut self.tabs[index];
        if let Some(template) = layout.template {
            layout.tree = template.tree(Layouts::tree_id(layout.id));
            layout.maximized = None;
        }
    }

    /// Removes a layout, unless it is the last one. Returns it, to undo.
    fn remove(&mut self, index: usize) -> Option<Removed> {
        if self.tabs.len() < 2 {
            return None;
        }
        let layout = self.tabs.remove(index);
        if self.active > index || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        Some(Removed {
            index,
            layout: Box::new(layout),
        })
    }

    /// Puts back a removed layout, and opens it
    pub fn restore(&mut self, removed: Removed) {
        let index = removed.index.min(self.tabs.len());
        self.tabs.insert(index, *removed.layout);
        self.active = index;
    }

    /// Moves a layout to another place, keeping the open one open
    fn reorder(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        let active = self.tabs[self.active].id;
        let layout = self.tabs.remove(from);
        self.tabs.insert(to.min(self.tabs.len()), layout);
        self.active = self.tabs.iter().position(|l| l.id == active).unwrap_or(0);
    }

    /// Moves a panel of the open layout to another one
    pub fn move_pane(&mut self, tile: TileId, to: usize) {
        if to == self.active || to >= self.tabs.len() {
            return;
        }
        let tree = &mut self.tabs[self.active].tree;
        let Some(&pane) = tree.tiles.get_pane(&tile) else {
            return;
        };
        tree.remove_recursively(tile);
        // A panel added beside a group shown alone would show beside it only
        let target = &mut self.tabs[to];
        if target.maximized.take().is_some() {
            panels::restore(&mut target.tree);
        }
        let target = &mut target.tree;
        if panels::panes(target).contains(&pane) {
            panels::show_pane(target, pane);
        } else {
            panels::add_pane(target, None, pane);
        }
    }

    /// `base`, or `base 2`, `base 3`… if a layout has that name
    fn unique_name(&self, base: &str) -> String {
        let taken = |name: &str| self.tabs.iter().any(|l| l.name == name);
        if !taken(base) {
            return base.to_owned();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|name| !taken(name))
            .unwrap_or_else(|| base.to_owned())
    }

    /// Opens the layout at `index`, if there is one
    pub fn open(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
            self.renaming = None;
        }
    }
}

/// A layout removed, kept to undo
pub struct Removed {
    index: usize,
    layout: Box<Layout>,
}

impl Removed {
    pub fn name(&self) -> &str {
        &self.layout.name
    }
}

/// What the user asked for in the bar, applied once it is drawn
enum Action {
    Open(usize),
    Rename(usize),
    Duplicate(usize),
    Reset(usize),
    Remove(usize),
    Reorder(usize, usize),
    Add(Option<Template>),
}

/// The height of a tab
const TAB_HEIGHT: f32 = theme::CONTROL_HEIGHT - 4.0;
/// Padding on each side of a tab's name
const TAB_PAD: f32 = 10.0;

/// The tabs of the layouts and the `+` that adds one. Returns a layout the user removed.
pub fn bar(ui: &mut Ui, layouts: &mut Layouts) -> Option<Removed> {
    let mut action = None;
    let font = theme::medium(13.0);
    let galleys: Vec<_> = layouts
        .tabs
        .iter()
        .map(|layout| {
            ui.painter()
                .layout_no_wrap(layout.name.clone(), font.clone(), Color32::PLACEHOLDER)
        })
        .collect();
    let widths: Vec<f32> = galleys
        .iter()
        .enumerate()
        .map(|(index, galley)| {
            let width = galley.size().x + 2.0 * TAB_PAD;
            match &layouts.renaming {
                Some((renaming, _)) if *renaming == index => width.max(120.0),
                _ => width,
            }
        })
        .collect();
    let track_width = widths.iter().sum::<f32>() + 4.0;
    let (track, _) =
        ui.allocate_exact_size(Vec2::new(track_width, TAB_HEIGHT + 4.0), Sense::hover());
    let radius = CornerRadius::same(theme::CONTROL_RADIUS);
    ui.painter().rect_filled(track, radius, theme::sunken());

    let mut cells = Vec::with_capacity(widths.len());
    let mut x = track.left() + 2.0;
    for width in &widths {
        cells.push(Rect::from_min_size(
            egui::pos2(x, track.top() + 2.0),
            Vec2::new(*width, TAB_HEIGHT),
        ));
        x += width;
    }

    let mut dragged = None;
    let count = layouts.tabs.len();
    for (index, (galley, cell)) in galleys.into_iter().zip(cells.iter().copied()).enumerate() {
        let layout = &layouts.tabs[index];
        let is_active = index == layouts.active;
        if let Some((renaming, name)) = &mut layouts.renaming {
            if *renaming == index {
                ui.painter().rect_filled(cell.shrink(1.0), radius, theme::controls());
                // In a child that leaves the bar's cursor alone: the tabs after it and the add
                // button keep their places
                // One row of text, centered in the tab as its name
                let row = ui.fonts_mut(|fonts| fonts.row_height(&font));
                let field = Rect::from_center_size(
                    cell.center(),
                    Vec2::new(cell.width() - 2.0 * (TAB_PAD - 4.0), row),
                );
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
                let edit = child.add(
                    egui::TextEdit::singleline(name)
                        .font(font.clone())
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::symmetric(4, 0))
                        .desired_width(field.width() - 8.0),
                );
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    layouts.renaming = None;
                } else if edit.lost_focus() {
                    let name = name.trim().to_owned();
                    if !name.is_empty() {
                        layouts.tabs[index].name = name;
                    }
                    layouts.renaming = None;
                }
                continue;
            }
        }
        let response = ui.interact(
            cell,
            ui.scope_id().with(("layout", layout.id)),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Tab, true, is_active, &layout.name)
        });
        let painter = ui.painter();
        if is_active {
            painter.rect_filled(cell.shrink(1.0), radius, theme::controls());
        } else if response.hovered() || response.dragged() {
            painter.rect_filled(cell.shrink(1.0), radius, theme::wash());
        }
        let ink = if is_active {
            theme::ink()
        } else if response.hovered() {
            theme::ink_2()
        } else {
            theme::ink_3()
        };
        painter.galley(cell.center() - galley.size() / 2.0, galley, ink);

        if response.double_clicked() {
            action = Some(Action::Rename(index));
        } else if response.clicked() {
            action = Some(Action::Open(index));
        }
        if response.dragged() {
            dragged = Some(index);
        }
        if response.drag_stopped() {
            if let Some(to) = drop_index(ui, &cells, index) {
                action = Some(Action::Reorder(index, to));
            }
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        response.context_menu(|ui| {
            ui.set_width(180.0);
            let row = |ui: &mut Ui, label: &str| widgets::menu_row(ui, None, label, None, false);
            if row(ui, "Rename").clicked() {
                action = Some(Action::Rename(index));
            }
            if row(ui, "Duplicate").clicked() {
                action = Some(Action::Duplicate(index));
            }
            if let Some(template) = layout.template {
                if row(ui, &format!("Reset to {}", template.title())).clicked() {
                    action = Some(Action::Reset(index));
                }
            }
            ui.separator();
            if ui
                .add_enabled_ui(count > 1, |ui| row(ui, "Delete"))
                .inner
                .clicked()
            {
                action = Some(Action::Remove(index));
            }
            if action.is_some() {
                ui.close();
            }
        });
    }

    // Where a dragged tab would go
    if let Some(from) = dragged {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let Some(to) = drop_index(ui, &cells, from) {
            if to != from {
                let x = if to > from {
                    cells[to].right()
                } else {
                    cells[to].left()
                };
                ui.painter().vline(
                    x,
                    track.y_range().shrink(3.0),
                    Stroke::new(2.0, theme::ACCENT),
                );
            }
        }
    }

    ui.add_space(2.0);
    let add = widgets::compact_icon_button(ui, Icon::Add, "Add a layout (⌘T)");
    egui::Popup::menu(&add)
        .gap(2.0)
        .width(260.0)
        .align(egui::RectAlign::BOTTOM_START)
        .frame(widgets::popup_frame())
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            if widgets::menu_row(
                ui,
                Some(Icon::Add),
                "Empty layout",
                Some("Add the panels yourself"),
                false,
            )
            .clicked()
            {
                action = Some(Action::Add(None));
            }
            ui.add_space(4.0);
            widgets::menu_heading(ui, "Templates");
            for template in Template::ALL {
                if widgets::menu_row(
                    ui,
                    Some(template.icon()),
                    template.title(),
                    Some(template.detail()),
                    false,
                )
                .clicked()
                {
                    action = Some(Action::Add(Some(template)));
                }
            }
            if action.is_some() {
                ui.close();
            }
        });

    match action? {
        Action::Open(index) => layouts.open(index),
        Action::Rename(index) => {
            layouts.renaming = Some((index, layouts.tabs[index].name.clone()));
        }
        Action::Duplicate(index) => layouts.duplicate(index),
        Action::Reset(index) => layouts.reset(index),
        Action::Remove(index) => return layouts.remove(index),
        Action::Reorder(from, to) => layouts.reorder(from, to),
        Action::Add(template) => layouts.add(template),
    }
    None
}

/// The index a tab dragged from `from` would take, from the pointer
fn drop_index(ui: &Ui, cells: &[Rect], from: usize) -> Option<usize> {
    let x = ui.input(|i| i.pointer.interact_pos())?.x;
    let before = cells
        .iter()
        .enumerate()
        .filter(|(index, cell)| *index != from && cell.center().x < x)
        .count();
    Some(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(layouts: &Layouts) -> Vec<&str> {
        layouts.tabs.iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn names_are_unique() {
        let layouts = Layouts::of(&[Some(Template::Flight), Some(Template::Flight), None, None]);
        assert_eq!(
            names(&layouts),
            ["Flight", "Flight 2", "Layout", "Layout 2"]
        );
        assert_eq!(layouts.active, 3);
    }

    #[test]
    fn the_last_layout_stays() {
        let mut layouts = Layouts::default();
        assert!(layouts.remove(0).is_none());
        assert_eq!(layouts.tabs.len(), 1);
    }

    #[test]
    fn removing_then_undoing_puts_it_back() {
        let mut layouts = Layouts::of(&[Some(Template::Flight), Some(Template::Charts), None]);
        layouts.open(1);
        let removed = layouts.remove(1).unwrap();
        assert_eq!(names(&layouts), ["Flight", "Layout"]);
        // The next one opens
        assert_eq!(layouts.active, 1);
        layouts.restore(removed);
        assert_eq!(names(&layouts), ["Flight", "Charts", "Layout"]);
        assert_eq!(layouts.active, 1);
    }

    #[test]
    fn reordering_keeps_the_open_layout() {
        let mut layouts = Layouts::of(&[Some(Template::Flight), Some(Template::Charts), None]);
        layouts.open(0);
        layouts.reorder(0, 2);
        assert_eq!(names(&layouts), ["Charts", "Layout", "Flight"]);
        assert_eq!(layouts.active, 2);
    }

    #[test]
    fn a_panel_moves_to_another_layout() {
        let mut layouts = Layouts::of(&[Some(Template::Flight), None]);
        layouts.open(0);
        let tile = layouts.tabs[0].tree.tiles.find_pane(&Pane::Map).unwrap();
        layouts.move_pane(tile, 1);
        assert!(!panels::panes(&layouts.tabs[0].tree).contains(&Pane::Map));
        assert_eq!(panels::panes(&layouts.tabs[1].tree), [Pane::Map]);
    }

    #[test]
    fn layouts_survive_a_round_trip_and_unknown_panels_are_dropped() {
        let layouts = Layouts::of(&[Some(Template::Map), Some(Template::Charts)]);
        let json = serde_json::to_string(&layouts).unwrap();
        assert!(json.contains("\"chart_states\""));
        let back: Layouts = serde_json::from_str(&json).unwrap();
        let back = back.loaded();
        assert_eq!(names(&back), ["Map", "Charts"]);
        assert_eq!(back.active, 1);

        let json = json.replace("\"events\"", "\"from_the_future\"");
        let back: Layouts = serde_json::from_str(&json).unwrap();
        assert!(panels::panes(&back.tabs[0].tree)
            .iter()
            .all(|p| *p != Pane::Events));
    }

    #[test]
    fn a_group_shows_alone_then_among_the_others() {
        let mut layouts = Layouts::of(&[Some(Template::Flight)]);
        let tree = &mut layouts.tabs[0].tree;
        let map = tree.tiles.find_pane(&Pane::Map).unwrap();
        let group = tree.tiles.parent_of(map).unwrap();
        let attitude = tree.tiles.find_pane(&Pane::Attitude).unwrap();
        panels::maximize(tree, group);
        assert!(tree.tiles.is_visible(group) && tree.tiles.is_visible(map));
        let hidden = |tree: &Tree<Pane>, tile| {
            std::iter::successors(Some(tile), |&t| tree.tiles.parent_of(t))
                .any(|t| !tree.tiles.is_visible(t))
        };
        assert!(hidden(tree, attitude));
        assert!(!hidden(tree, map));
        panels::restore(tree);
        assert!(!hidden(tree, attitude));
    }

    #[test]
    fn another_version_starts_again() {
        let mut layouts = Layouts::of(&[None, None]);
        layouts.version = VERSION + 1;
        assert_eq!(names(&layouts.loaded()), ["Flight"]);
    }
}
