//! Icons view: a grid of icons with their names, always in the sort, filling the width as
//! Finder's does (`p1/surfaces/files.md` § Icons view).

use std::rc::Rc;

use freya::prelude::*;
use isle_ui::{colour, text, use_theme};

use crate::{
    list_view::{self, Held, Pick},
    tab::Tab,
    view::{self, Line},
};

#[derive(Clone, Copy, PartialEq)]
struct CellClick;

#[derive(PartialEq)]
pub struct IconsView {
    pub tab: State<Tab>,
    pub rev: u64,
    pub focused: bool,
    pub on_pick: EventHandler<Pick>,
    pub controller: ScrollController,
    pub interact: crate::interact::Interact,
}

/// One line of the grid: a group's heading or a row of cells, by the folder's indexes.
#[derive(Clone, Debug, PartialEq)]
enum GridLine {
    Heading(String),
    Cells(Vec<usize>),
}

#[derive(Clone, PartialEq)]
struct Grid {
    rev: u64,
    lines: Rc<Vec<GridLine>>,
    tab: State<Tab>,
    focused: bool,
    on_pick: EventHandler<Pick>,
    dark: bool,
    icon: f32,
    cell: f32,
    gap: f32,
    info: bool,
    interact: crate::interact::Interact,
}

/// Cuts the folder's lines into rows of `columns` cells, a group starting its own row.
fn grid(lines: Vec<Line>, columns: usize) -> Vec<GridLine> {
    let mut out = Vec::new();
    let mut row = Vec::with_capacity(columns);
    for line in lines {
        match line {
            Line::Heading(name) => {
                if !row.is_empty() {
                    out.push(GridLine::Cells(std::mem::take(&mut row)));
                }
                out.push(GridLine::Heading(name));
            }
            Line::Item { index, .. } => {
                row.push(index);
                if row.len() == columns {
                    out.push(GridLine::Cells(std::mem::take(&mut row)));
                }
            }
        }
    }
    if !row.is_empty() {
        out.push(GridLine::Cells(row));
    }
    out
}

impl Component for IconsView {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let mut width = use_state(|| 0f32);
        let mut height = use_state(|| 0f32);
        let (shown, lines) = {
            let tab = self.tab.peek();
            let now = jiff::Timestamp::now().as_second();
            (tab.shown, view::lines(tab.folder.entries(), tab.shown.group, now))
        };
        let icon = shown.icon_size as f32;
        let cell = icon + t.size_icon_cell_pad;
        let inner = (*width.read() - 2. * t.space_l).max(cell);
        let columns = ((inner / cell).floor() as usize).max(1);
        // What is left over is shared between the gaps, so the grid fills the width.
        let gap = if columns > 1 { (inner - columns as f32 * cell) / (columns - 1) as f32 } else { 0. };
        let lines = Rc::new(grid(lines, columns));
        let (_, line_height, _) = text::metrics(&theme, text::Style::Body);
        let (_, info_height, _) = text::metrics(&theme, text::Style::Subheadline);
        let row_height = t.space_s + icon + t.space_xs + 2. * line_height + if shown.item_info { info_height } else { 0. } + t.space_s;
        let heading = t.size_row + t.space_s;
        let sizes = lines.clone();
        let data = Grid {
            rev: self.rev,
            lines: lines.clone(),
            tab: self.tab,
            focused: self.focused,
            on_pick: self.on_pick.clone(),
            dark: theme.appearance.mode == isle_tokens::Mode::Dark,
            icon,
            cell,
            gap,
            info: shown.item_info,
            interact: self.interact.clone(),
        };
        let bander = crate::band::use_band(self.controller);
        let tab = self.tab;
        let mut layout = self.interact.layout;
        let rows = (*height.read() / row_height).floor().max(1.) as usize;
        use_side_effect_with_deps(&(columns, rows), move |&(columns, rows)| {
            layout.set_if_modified(crate::keys::Layout { columns, page: rows * columns });
        });
        // The cursor moved by a key stays in view.
        let cursor = tab.read().cursor.clone();
        use_side_effect_with_deps(&cursor, {
            let (lines, mut controller) = (lines.clone(), self.controller);
            move |cursor: &Option<std::path::PathBuf>| {
                let t = tab.peek();
                let Some(at) = cursor.as_deref().and_then(|c| t.folder.position(c)) else { return };
                let mut top = 0.;
                for line in lines.iter() {
                    match line {
                        GridLine::Heading(_) => top += heading,
                        GridLine::Cells(cells) if cells.contains(&at) => {
                            controller.scroll_to_offset(f64::from(top), f64::from(row_height), Direction::Vertical);
                            return;
                        }
                        GridLine::Cells(_) => top += row_height,
                    }
                }
            }
        });
        // Each cell's span in the grid, as the lines lay them out.
        let hits = {
            let (lines, pad) = (lines.clone(), t.space_l);
            move |band: (f32, f32, f32, f32)| -> Vec<std::path::PathBuf> {
                let t = tab.peek();
                let mut top = 0.;
                let mut covered = Vec::new();
                for line in lines.iter() {
                    match line {
                        GridLine::Heading(_) => top += heading,
                        GridLine::Cells(cells) => {
                            for (k, &i) in cells.iter().enumerate() {
                                let left = pad + k as f32 * (cell + gap);
                                if crate::band::meets(band, (left, top, left + cell, top + row_height))
                                    && let Some(e) = t.folder.entries().get(i)
                                {
                                    covered.push(e.path.clone());
                                }
                            }
                            top += row_height;
                        }
                    }
                }
                covered
            }
        };
        rect()
            .expanded()
            .background(colour(t.colour_view))
            .a11y_role(AccessibilityRole::Grid)
            .on_sized(move |e: Event<SizedEventData>| {
                width.set_if_modified(e.area.width());
                height.set_if_modified(e.area.height());
                bander.sized(e.area);
            })
            .on_mouse_down({
                let on_pick = self.on_pick.clone();
                move |e: Event<MouseEventData>| {
                    if let Some(menu) = Pick::menu_of(&e, None) {
                        on_pick.call(menu);
                    } else if e.button == Some(MouseButton::Left) {
                        bander.begin(tab, &e);
                    }
                }
            })
            .on_global_pointer_move(move |e: Event<PointerEventData>| {
                if bander.dragging() {
                    let at = e.global_location();
                    bander.drag(tab, (at.x, at.y), &hits);
                }
            })
            .on_global_pointer_up(move |_| bander.end())
            .maybe_child(bander.overlay(&theme))
            .child(
                VirtualScrollView::new_with_data_controlled(data, grid_line, self.controller)
                    .length(lines.len())
                    .item_size(move |i: usize| match sizes.get(i) {
                        Some(GridLine::Heading(_)) => heading,
                        _ => row_height,
                    })
                    .expanded(),
            )
    }
}

fn grid_line(item: VirtualItem, grid: &Grid) -> Element {
    let theme = isle_ui::theme();
    let t = &theme.tokens;
    match grid.lines.get(item.index) {
        Some(GridLine::Heading(name)) => rect()
            .width(Size::fill())
            .padding((t.space_s, 0., 0., 0.))
            .child(list_view::heading(&theme, name))
            .into_element(),
        Some(GridLine::Cells(cells)) => rect()
            .width(Size::fill())
            .padding((0., t.space_l))
            .horizontal()
            .spacing(grid.gap)
            .children(cells.iter().map(|&i| cell(&theme, grid, i)))
            .into_element(),
        None => rect().into_element(),
    }
}

fn cell(theme: &isle_tokens::Theme, grid: &Grid, index: usize) -> Element {
    let t = &theme.tokens;
    let tab = grid.tab.peek();
    let Some(entry) = tab.folder.entries().get(index) else {
        return rect().into_element();
    };
    let selected = tab.is_selected(&entry.path);
    let among_selected = selected && tab.selection.len() > 1;
    let capsule = if grid.focused { t.colour_accent } else { t.colour_selection_unfocused };
    let ink = if selected && grid.focused { t.colour_on_accent } else { t.colour_text };
    let path = entry.path.clone();
    let interact = grid.interact.clone();
    let target = grid.interact.is_target(&entry.path) || grid.interact.ringed.contains(&entry.path);
    let body = text::metrics(theme, text::Style::Body);
    let on_pick = grid.on_pick.clone();
    let dir = entry.is_dir();
    let info = if !grid.info {
        None
    } else if entry.is_dir() {
        Some("Folder".to_owned())
    } else {
        Some(crate::format::size(entry.size))
    };
    rect()
        .key(entry.path.to_string_lossy().into_owned())
        .width(Size::px(grid.cell))
        .padding((t.space_s, 0.))
        .cross_align(Alignment::Center)
        .spacing(t.space_xs)
        .opacity(if grid.interact.is_dimmed(entry) { 0.5 } else { 1. })
        .a11y_role(AccessibilityRole::GridCell)
        .maybe(tab.cursor.as_deref() == Some(entry.path.as_path()), |el| el.on_sized(grid.interact.cursor_sized()))
        .a11y_alt(entry.name.clone())
        .a11y_builder(move |node| node.set_selected(selected))
        .on_pointer_enter(grid.interact.target_on_enter(&entry.path, entry.is_dir()))
        .on_pointer_leave(grid.interact.target_on_leave(&entry.path))
        .on_mouse_down(move |e: Event<MouseEventData>| {
            if let Some(menu) = Pick::menu_of(&e, Some(path.clone())) {
                e.stop_propagation();
                on_pick.call(menu);
                return;
            }
            // A middle click opens a folder in a new tab.
            if e.button == Some(MouseButton::Middle) && dir {
                e.stop_propagation();
                on_pick.call(Pick::Open(path.clone(), Held::NEW_TAB));
                return;
            }
            if e.button != Some(MouseButton::Left) {
                return;
            }
            e.stop_propagation();
            interact.press(&path, e.global_location.x, e.global_location.y);
            let held = Held::of(e.modifiers);
            let double = EventsCombos::<CellClick>::pressed(e.global_location).is_double();
            let pick = if double { Pick::Open(path.clone(), held) } else { Pick::Click(path.clone(), held) };
            interact.click(pick, among_selected, on_pick.clone());
        })
        .child(
            rect()
                .padding(t.space_xs)
                .corner_radius(t.radius_card)
                .maybe(selected || target, |el| el.background(colour(t.colour_fill_strong)))
                .maybe(target, |el| el.border(crate::interact::drop_ring(theme)))
                .child(list_view::badged(
                    entry,
                    crate::thumbnail::Thumbnail { entry: entry.clone(), size: grid.icon, dark: grid.dark, remote: tab.remote, icon: None }.into_element(),
                    grid.icon,
                ))
                .maybe_child(entry.writing.then(|| {
                    rect()
                        .width(Size::px(grid.icon))
                        .padding((t.space_xxs, grid.icon / 8.))
                        .child(list_view::writing_bar(theme, grid.icon * 0.75, grid.interact.writing))
                })),
        )
        .child(match grid.interact.renaming(&entry.path) {
            Some(rename) => crate::interact::rename_field(theme, rename, Size::px(grid.cell)),
            None => rect()
                .padding((1., t.space_xs))
                .corner_radius(t.radius_small)
                .maybe(selected, |el| el.background(colour(capsule)))
                .child(
                    label()
                        .max_width(Size::px(grid.cell - 4. * t.space_xs))
                        .font_size(body.0)
                        .line_height(body.1 / body.0)
                        .font_weight(body.2 as i32)
                        .color(colour(ink))
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis)
                        .text({
                            // Two lines, then cut in the middle.
                            let per_line = ((grid.cell - 4. * t.space_xs) / (body.0 * 0.56)).floor() as usize;
                            text::cut_middle(crate::prefs::display_name(entry), per_line * 2)
                        }),
                )
                .into_element(),
        })
        .maybe_child(info.map(|info| text::line(theme, text::Style::Subheadline, colour(t.colour_text_2), info)))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_starts_its_own_row() {
        let lines = vec![
            Line::Heading("Folders".into()),
            Line::Item { index: 0, odd: false },
            Line::Heading("Documents".into()),
            Line::Item { index: 1, odd: false },
            Line::Item { index: 2, odd: true },
            Line::Item { index: 3, odd: false },
        ];
        assert_eq!(
            grid(lines, 2),
            [
                GridLine::Heading("Folders".into()),
                GridLine::Cells(vec![0]),
                GridLine::Heading("Documents".into()),
                GridLine::Cells(vec![1, 2]),
                GridLine::Cells(vec![3]),
            ]
        );
    }
}
