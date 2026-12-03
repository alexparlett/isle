//! Menus: rows, marks, shortcut hints and submenus, as `p1/surfaces/menus.md` draws them,
//! for the menu bar, a window's menu and context menus.

use std::{cell::RefCell, rc::Rc, time::Duration};

use freya::prelude::*;

use crate::{Glyph, colour, shadows, text, use_theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    None,
    /// Checked, or the chosen one of a radio group.
    Check,
    /// Some of what it stands for is on.
    Mixed,
    /// A minimised window in the Window menu's list.
    Diamond,
}

/// A shortcut as the menu shows it: Mac symbols in Apple's order and the key, or for a PC
/// keyboard the whole chord in words with `modifiers` empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub modifiers: String,
    pub key: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItem {
    /// The owner's id, handed back when the item is chosen or its submenu opens.
    pub id: u64,
    pub label: String,
    pub enabled: bool,
    pub mark: Mark,
    pub hint: Option<Hint>,
    /// A count in a quiet badge at the trailing end: Software Update's.
    pub badge: Option<String>,
    pub submenu: Option<Rc<Vec<MenuEntry>>>,
    /// A name for an item drawn as something other than its label.
    pub alt: Option<String>,
}

impl MenuItem {
    pub fn new(id: u64, label: impl Into<String>) -> Self {
        Self {
            id,
            label: label.into(),
            enabled: true,
            ..Default::default()
        }
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn mark(mut self, mark: Mark) -> Self {
        self.mark = mark;
        self
    }

    pub fn hint(mut self, hint: Option<Hint>) -> Self {
        self.hint = hint;
        self
    }

    pub fn badge(mut self, badge: Option<String>) -> Self {
        self.badge = badge;
        self
    }

    pub fn submenu(mut self, entries: Vec<MenuEntry>) -> Self {
        self.submenu = Some(Rc::new(entries));
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuEntry {
    Item(MenuItem),
    Separator,
    /// A heading row, not selectable.
    Section(String),
}

impl MenuEntry {
    pub fn item(&self) -> Option<&MenuItem> {
        match self {
            MenuEntry::Item(item) => Some(item),
            _ => None,
        }
    }
}

/// `entries` with leading, trailing and repeated separators dropped.
pub fn tidy(entries: &[MenuEntry]) -> Vec<MenuEntry> {
    let mut out: Vec<MenuEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if matches!(entry, MenuEntry::Separator)
            && matches!(out.last(), None | Some(MenuEntry::Separator))
        {
            continue;
        }
        out.push(entry.clone());
    }
    while matches!(out.last(), Some(MenuEntry::Separator)) {
        out.pop();
    }
    out
}

/// The next enabled item from `from` in direction `dir`, wrapping; from nothing, the first
/// or the last.
pub fn step(entries: &[MenuEntry], from: Option<usize>, dir: i32) -> Option<usize> {
    let n = entries.len() as i32;
    if n == 0 {
        return None;
    }
    let start = match from {
        Some(i) => i as i32,
        None if dir > 0 => -1,
        None => n,
    };
    (1..=n)
        .map(|k| (start + dir * k).rem_euclid(n) as usize)
        .find(|&i| entries[i].item().is_some_and(|item| item.enabled))
}

/// The next enabled item after `from` whose label starts with `typed`, ignoring case.
pub fn type_select(entries: &[MenuEntry], from: Option<usize>, typed: &str) -> Option<usize> {
    let typed = typed.to_lowercase();
    let n = entries.len();
    let start = from.map_or(0, |i| i + 1);
    (0..n).map(|k| (start + k) % n).find(|&i| {
        entries[i]
            .item()
            .is_some_and(|item| item.enabled && item.label.to_lowercase().starts_with(&typed))
    })
}

/// The items under `menus` whose labels match `query`, each with the labels of the menus
/// above it, in Spotlight's order (`isle_search::rank`) and then shallower first. Submenus
/// themselves are not results, only what they hold.
pub fn search(menus: &[(String, Rc<Vec<MenuEntry>>)], query: &str) -> Vec<(Vec<String>, MenuItem)> {
    fn walk(entries: &[MenuEntry], path: &mut Vec<String>, out: &mut Vec<(Vec<String>, MenuItem)>) {
        for item in entries.iter().filter_map(MenuEntry::item) {
            match &item.submenu {
                Some(children) => {
                    path.push(item.label.clone());
                    walk(children, path, out);
                    path.pop();
                }
                None => out.push((path.clone(), item.clone())),
            }
        }
    }
    if query.trim().is_empty() {
        return Vec::new();
    }
    let mut all = Vec::new();
    for (title, entries) in menus {
        let mut path = vec![title.clone()];
        walk(entries, &mut path, &mut all);
    }
    let mut matcher = isle_search::Matcher::new();
    let mut found: Vec<(isle_search::Rank, Vec<String>, MenuItem)> = all
        .into_iter()
        .filter_map(|(path, item)| {
            let m = matcher.find(query, &item.label)?;
            Some((isle_search::Rank::new(&m, 0.0, false, &item.label), path, item))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.len().cmp(&b.1.len())));
    found.truncate(20);
    found.into_iter().map(|(_, path, item)| (path, item)).collect()
}

/// What a menu tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEvent {
    /// An item was chosen; the menu is done.
    Chosen(u64),
    /// A submenu is about to show, so its owner can fill it.
    Opening(u64),
    /// Escape at the top level, or Left there: the owner moves on or closes.
    Back,
    /// Right on an item with no submenu: the owner may move to the next menu.
    Forward,
}

/// Where a menu is drawn: glass from the shell, opaque in a window, solid over glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Glass,
    Window,
    Solid,
}

/// A menu and its open submenus, laid out from its top-left corner. The surface that hosts
/// it gives it room; submenus open to the right, or to the left when it is `leading`.
#[derive(Clone, PartialEq)]
pub struct Menu {
    entries: Rc<Vec<MenuEntry>>,
    material: Material,
    on_event: EventHandler<MenuEvent>,
    /// The row to select when it opens, as from the keyboard.
    first_selected: bool,
    /// Typing selects the item it starts; off while a search field takes the typing.
    type_select: bool,
    leading: bool,
    /// Drawn across the top of the first panel, inside its glass, and its height.
    header: Option<(Element, f32)>,
    /// The first panel's least width.
    min_width: f32,
    /// A change starts the selection afresh, as Help's results do on each query.
    reset: String,
}

impl Menu {
    pub fn new(entries: Rc<Vec<MenuEntry>>, on_event: impl Into<EventHandler<MenuEvent>>) -> Self {
        Self {
            entries,
            material: Material::Glass,
            on_event: on_event.into(),
            first_selected: false,
            type_select: true,
            leading: false,
            header: None,
            min_width: 0.0,
            reset: String::new(),
        }
    }

    /// Starts the selection afresh whenever `key` changes, keeping the header's state.
    pub fn reset_on(mut self, key: impl Into<String>) -> Self {
        self.reset = key.into();
        self
    }

    /// `header`, `height` points tall, across the top of the menu above its rows: Help's
    /// search field.
    pub fn header(mut self, header: impl IntoElement, height: f32) -> Self {
        self.header = Some((header.into_element(), height));
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Laid out from its top-right corner, its submenus opening to the left: a menu flipped
    /// at the screen's trailing edge.
    pub fn leading(mut self, leading: bool) -> Self {
        self.leading = leading;
        self
    }

    /// Typing selects the item it starts, and the menu takes focus as it opens; off while
    /// a search field above it takes the typing and keeps the focus.
    pub fn type_select(mut self, on: bool) -> Self {
        self.type_select = on;
        self
    }

    pub fn material(mut self, material: Material) -> Self {
        self.material = material;
        self
    }

    pub fn first_selected(mut self, first: bool) -> Self {
        self.first_selected = first;
        self
    }
}

/// One open level: which row is selected and whether its submenu shows.
#[derive(Clone, Debug, Default, PartialEq)]
struct Level {
    selected: Option<usize>,
    open: bool,
}

/// A menu's width from its longest label and hint, within the design's least and most. Text
/// is estimated from the type size, as the layout cannot size a row with a spring in it to
/// its content.
fn panel_width(theme: &isle_tokens::Theme, entries: &[MenuEntry], pad: f32) -> f32 {
    let t = &theme.tokens;
    let size = text::metrics(theme, text::Style::Body).0;
    let estimate = |s: &str| s.chars().count() as f32 * size * 0.58;
    let (mut label, mut hint, mut chevron) = (0.0f32, 0.0f32, false);
    for item in entries.iter().filter_map(MenuEntry::item) {
        label = label.max(estimate(&item.label));
        if let Some(h) = &item.hint {
            hint = hint.max(estimate(&h.modifiers) * 1.3 + estimate(&h.key));
        }
        if let Some(b) = &item.badge {
            hint = hint.max(estimate(b) + 2.0 * t.space_xs);
        }
        chevron |= item.submenu.is_some();
    }
    let trailing = if hint > 0.0 { t.space_xxl + hint } else { 0.0 }
        + if chevron {
            t.space_s + t.size_glyph_small
        } else {
            0.0
        };
    let width = 2.0 * pad + t.space_xs + 16.0 + t.space_s + label + trailing + t.space_s;
    width.clamp(t.size_menu_min, t.size_menu_max).ceil()
}

/// The room `entries` take as a menu, and as one with its widest submenu open beside it:
/// width and rows.
pub fn extent(theme: &isle_tokens::Theme, entries: &[MenuEntry]) -> (f32, usize) {
    let t = &theme.tokens;
    let pad = (t.radius_card - t.radius_row).max(0.0);
    let (sub_w, sub_rows) = entries
        .iter()
        .filter_map(MenuEntry::item)
        .filter_map(|i| i.submenu.as_ref())
        .map(|sub| (panel_width(theme, sub, pad), sub.len()))
        .fold((0.0f32, 0usize), |(w, r), (sw, sr)| (w.max(sw), r.max(sr)));
    (panel_width(theme, entries, pad) + sub_w, entries.len() + sub_rows)
}

/// The width `entries` take as a menu, without a submenu.
pub fn width(theme: &isle_tokens::Theme, entries: &[MenuEntry]) -> f32 {
    let t = &theme.tokens;
    panel_width(theme, entries, (t.radius_card - t.radius_row).max(0.0))
}

/// The width of the widest shortcut key in `entries`.
fn key_slot(theme: &isle_tokens::Theme, entries: &[MenuEntry]) -> f32 {
    let size = text::metrics(theme, text::Style::Body).0;
    entries
        .iter()
        .filter_map(MenuEntry::item)
        .filter_map(|i| i.hint.as_ref())
        .map(|h| h.key.chars().count() as f32 * size * 0.62)
        .fold(0.0, f32::max)
        .ceil()
}

/// Opens `item`'s submenu below level `depth`, telling the owner first.
fn open_sub(
    on_event: &EventHandler<MenuEvent>,
    levels: &mut Vec<Level>,
    depth: usize,
    item: &MenuItem,
) {
    if item.submenu.is_some() && item.enabled {
        on_event.call(MenuEvent::Opening(item.id));
        levels.truncate(depth + 1);
        levels[depth].open = true;
        levels.push(Level::default());
    }
}

/// The entries of each open level, the root first.
fn levels_of(root: &Rc<Vec<MenuEntry>>, levels: &[Level]) -> Vec<Rc<Vec<MenuEntry>>> {
    let mut out = vec![root.clone()];
    for level in levels {
        let Some(sub) = level
            .open
            .then_some(())
            .and(level.selected)
            .and_then(|i| out.last().unwrap().get(i).and_then(|e| e.item()))
            .and_then(|item| item.submenu.clone())
        else {
            break;
        };
        out.push(Rc::new(tidy(&sub)));
    }
    out
}

impl Component for Menu {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        // Entries can change while the menu is open, a submenu the app filled for one.
        let root = Rc::new(tidy(&self.entries));
        let first = self.first_selected;
        let mut levels = use_state({
            let root = root.clone();
            move || {
                vec![Level {
                    selected: if first { step(&root, None, 1) } else { None },
                    open: false,
                }]
            }
        });
        let mut reset_seen = use_state({
            let reset = self.reset.clone();
            move || reset
        });
        use_side_effect_with_deps(
            &(self.reset.clone(), root.clone(), first),
            move |(reset, root, first): &(String, Rc<Vec<MenuEntry>>, bool)| {
                if *reset_seen.peek() == *reset {
                    return;
                }
                reset_seen.set(reset.clone());
                levels.set(vec![Level {
                    selected: if *first { step(root, None, 1) } else { None },
                    open: false,
                }]);
            },
        );
        let mut typed = use_state(String::new);
        let mut typed_at = use_state(std::time::Instant::now);
        let on_event = self.on_event.clone();
        let menus = levels_of(&root, &levels.read());
        let depth = menus.len() - 1;

        let typing = self.type_select;
        let on_key = {
            let menus = menus.clone();
            let on_event = on_event.clone();
            move |e: Event<KeyboardEventData>| {
                let entries = menus[depth].clone();
                let mut ls = levels.write();
                let selected = ls[depth].selected;
                match &e.key {
                    Key::Named(NamedKey::ArrowDown) => {
                        ls[depth].selected = step(&entries, selected, 1)
                    }
                    Key::Named(NamedKey::ArrowUp) => {
                        ls[depth].selected = step(&entries, selected, -1)
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        match selected.and_then(|i| entries[i].item()) {
                            Some(item) if item.submenu.is_some() => {
                                let item = item.clone();
                                open_sub(&on_event, &mut ls, depth, &item);
                                let sub = levels_of(&menus[0], &ls);
                                if let Some(sub) = sub.get(depth + 1) {
                                    ls[depth + 1].selected = step(sub, None, 1);
                                }
                            }
                            _ => {
                                drop(ls);
                                on_event.call(MenuEvent::Forward);
                            }
                        }
                    }
                    Key::Named(NamedKey::ArrowLeft) if depth > 0 => {
                        ls.truncate(depth);
                        ls[depth - 1].open = false;
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        drop(ls);
                        on_event.call(MenuEvent::Back);
                    }
                    Key::Named(NamedKey::Escape) if depth > 0 => {
                        ls.truncate(depth);
                        ls[depth - 1].open = false;
                    }
                    Key::Named(NamedKey::Escape) => {
                        drop(ls);
                        on_event.call(MenuEvent::Back);
                    }
                    Key::Named(NamedKey::Enter) | Key::Character(_)
                        if matches!(&e.key, Key::Named(NamedKey::Enter))
                            || (matches!(&e.key, Key::Character(c) if c == " ")
                                && typing
                                && typed.peek().is_empty()) =>
                    {
                        if let Some(item) = selected.and_then(|i| entries[i].item()) {
                            let item = item.clone();
                            if item.submenu.is_some() {
                                open_sub(&on_event, &mut ls, depth, &item);
                            } else if item.enabled {
                                drop(ls);
                                on_event.call(MenuEvent::Chosen(item.id));
                            }
                        }
                    }
                    Key::Character(_) if !typing => {}
                    Key::Character(c) => {
                        let now = std::time::Instant::now();
                        let fresh =
                            now.duration_since(*typed_at.peek()) > Duration::from_millis(1000);
                        typed_at.set(now);
                        let mut buffer = if fresh {
                            String::new()
                        } else {
                            typed.peek().clone()
                        };
                        buffer.push_str(c);
                        // A longer prefix may still match the item already selected.
                        let n = entries.len();
                        let from = if buffer.chars().count() > 1 {
                            selected.map(|i| (i + n - 1) % n)
                        } else {
                            selected
                        };
                        if let Some(i) = type_select(&entries, from, &buffer) {
                            ls[depth].selected = Some(i);
                        }
                        typed.set(buffer);
                    }
                    _ => {}
                }
            }
        };

        let row_height = text::metrics(&theme, text::Style::Body).1 + 6.0;
        let row_height = row_height.max(t.size_menu_row);
        let pad = (t.radius_card - t.radius_row).max(0.0);

        let (fill, solid) = match self.material {
            Material::Glass => (Color::TRANSPARENT, false),
            Material::Window => (colour(t.colour_window_raised), true),
            Material::Solid => (colour(t.material_solid), true),
        };

        let panels = menus.iter().enumerate().map(|(level, entries)| {
            let selected = levels.read().get(level).and_then(|l| l.selected);
            let open = levels.read().get(level).is_some_and(|l| l.open);
            let deepest = level == depth;
            let key_slot = key_slot(&theme, entries);
            let rows = entries.iter().enumerate().map(|(i, entry)| {
                match entry {
                    MenuEntry::Separator => rect()
                        .width(Size::fill())
                        .height(Size::px(9.))
                        .padding((4., t.space_s))
                        .child(
                            rect()
                                .width(Size::fill())
                                .height(Size::px(t.stroke_hairline.max(1.0)))
                                .background(colour(t.colour_hairline)),
                        )
                        .into_element(),
                    MenuEntry::Section(heading) => rect()
                        .width(Size::fill())
                        .height(Size::px(row_height))
                        .padding((0., t.space_xs + 16.0 + t.space_s))
                        .main_align(Alignment::Center)
                        .child(
                            text::line(
                                &theme,
                                text::Style::Subheadline,
                                colour(t.colour_text_2),
                                heading.clone(),
                            )
                            .font_weight(t.type_weight_semibold as i32),
                        )
                        .into_element(),
                    MenuEntry::Item(item) => {
                        let is_selected = selected == Some(i) && item.enabled;
                        let accent = is_selected && deepest;
                        let parent = is_selected && open && !deepest;
                        let (ink, ink2) = if !item.enabled {
                            (
                                colour(t.colour_text_disabled),
                                colour(t.colour_text_disabled),
                            )
                        } else if accent {
                            (colour(t.colour_on_accent), colour(t.colour_on_accent))
                        } else {
                            (colour(t.colour_text), colour(t.colour_text_2))
                        };
                        let background = if accent {
                            colour(t.colour_accent)
                        } else if parent {
                            colour(t.colour_fill_strong)
                        } else {
                            Color::TRANSPARENT
                        };
                        let mark = match item.mark {
                            Mark::None => None,
                            Mark::Check => Some(("check", false)),
                            Mark::Mixed => Some(("minus", false)),
                            Mark::Diamond => Some(("diamond", true)),
                        };
                        let item_c = item.clone();
                        let item_p = item.clone();
                        let (on_move, on_pick) = (on_event.clone(), on_event.clone());
                        rect()
                            .width(Size::fill())
                            .height(Size::px(row_height))
                            .corner_radius(t.radius_row)
                            .background(background)
                            .horizontal()
                            .content(Content::flex())
                            .cross_align(Alignment::Center)
                            .padding((0., t.space_s, 0., t.space_xs))
                            .a11y_role(AccessibilityRole::MenuItem)
                            .a11y_alt(item.alt.clone().unwrap_or_else(|| item.label.clone()))
                            .maybe(!item.enabled, |el| el.a11y_builder(|n| n.set_disabled()))
                            .on_pointer_move(move |_| {
                                if !item_c.enabled {
                                    return;
                                }
                                let mut ls = levels.write();
                                if ls.get(level).and_then(|l| l.selected) == Some(i) {
                                    return;
                                }
                                ls.truncate(level + 1);
                                ls[level].selected = Some(i);
                                ls[level].open = false;
                                if item_c.submenu.is_some() {
                                    let item = item_c.clone();
                                    let on_event = on_move.clone();
                                    drop(ls);
                                    // A short dwell, so a pointer crossing rows on its way to an
                                    // open submenu does not swap it.
                                    spawn(async move {
                                        freya::prelude::timer(Duration::from_millis(120)).await;
                                        let mut ls = levels.write();
                                        if ls.get(level).and_then(|l| l.selected) == Some(i)
                                            && !ls[level].open
                                        {
                                            open_sub(&on_event, &mut ls, level, &item);
                                        }
                                    });
                                }
                            })
                            .on_press(move |_| {
                                if !item_p.enabled {
                                    return;
                                }
                                if item_p.submenu.is_some() {
                                    open_sub(&on_pick, &mut levels.write(), level, &item_p);
                                } else {
                                    on_pick.call(MenuEvent::Chosen(item_p.id));
                                }
                            })
                            .child(rect().width(Size::px(16.)).center().map(
                                mark,
                                |el, (name, fill)| {
                                    el.child(Glyph::new(name, t.size_glyph_small, ink).fill(fill))
                                },
                            ))
                            .child(rect().width(Size::px(t.space_s)))
                            .child(text::line(
                                &theme,
                                text::Style::Body,
                                ink,
                                item.label.clone(),
                            ))
                            .child(rect().width(Size::flex(1.)))
                            .map(item.hint.clone(), |el, hint| {
                                // Modifiers right-aligned against a key slot as wide as the
                                // menu's widest key, so the keys line up.
                                el.child(rect().width(Size::px(t.space_xxl)))
                                    .child(text::line(
                                        &theme,
                                        text::Style::Body,
                                        ink2,
                                        hint.modifiers,
                                    ))
                                    .child(rect().width(Size::px(key_slot)).child(text::line(
                                        &theme,
                                        text::Style::Body,
                                        ink2,
                                        hint.key,
                                    )))
                            })
                            .map(item.badge.clone(), |el, badge| {
                                el.child(rect().width(Size::px(t.space_xxl))).child(
                                    rect()
                                        .height(Size::px(t.size_badge_quiet))
                                        .padding((0., t.space_xs))
                                        .corner_radius(t.size_badge_quiet / 2.0)
                                        .background(colour(t.colour_fill_strong))
                                        .center()
                                        .child(
                                            text::line(
                                                &theme,
                                                text::Style::Subheadline,
                                                colour(t.colour_text),
                                                badge,
                                            )
                                            .font_weight(t.type_weight_semibold as i32),
                                        ),
                                )
                            })
                            .maybe(item.submenu.is_some(), |el| {
                                el.child(rect().width(Size::px(t.space_s)))
                                    .child(Glyph::new("caret-right", t.size_glyph_small, ink2))
                            })
                            .into_element()
                    }
                }
            });
            let header = self.header.clone().filter(|_| level == 0);
            let header_height = header.as_ref().map_or(0.0, |(_, h)| *h);
            let width = panel_width(&theme, entries, pad).max(if level == 0 { self.min_width } else { 0.0 });
            // An auto height would let the glass behind, filling it, take the room below.
            let height: f32 = header_height + entries
                .iter()
                .map(|e| match e {
                    MenuEntry::Separator => 9.0,
                    _ => row_height,
                })
                .sum::<f32>()
                + 2.0 * pad;
            rect()
                .width(Size::px(width))
                .height(Size::px(height))
                .corner_radius(t.radius_card)
                .background(fill)
                .map(Some(shadows(&t.shadow_menu)), |el, list| {
                    list.into_iter().fold(el, |el, s| el.shadow(s))
                })
                .maybe(!solid, |el| el.child(crate::Glass::new(t.radius_card)))
                .a11y_role(AccessibilityRole::Menu)
                // Padded inside, so the glass fills the whole panel.
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::fill())
                        .padding(pad)
                        .map(header, |el, (header, h)| {
                            el.child(rect().width(Size::fill()).height(Size::px(h)).child(header))
                        })
                        .children(rows),
                )
                .into_element()
        });

        let panels: Vec<Element> = panels.collect();
        let panels = if self.leading { panels.into_iter().rev().collect() } else { panels };
        rect()
            .horizontal()
            .a11y_focusable(typing)
            .a11y_auto_focus(typing)
            .on_global_key_down(on_key)
            .children(panels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(labels: &[(&str, bool)]) -> Vec<MenuEntry> {
        labels
            .iter()
            .enumerate()
            .map(|(i, (label, enabled))| match *label {
                "-" => MenuEntry::Separator,
                _ => MenuEntry::Item(MenuItem::new(i as u64, *label).enabled(*enabled)),
            })
            .collect()
    }

    #[test]
    fn arrows_skip_separators_and_disabled_items_and_wrap() {
        let menu = items(&[
            ("Undo", true),
            ("-", true),
            ("Redo", false),
            ("Cut", true),
            ("Copy", true),
        ]);
        assert_eq!(step(&menu, None, 1), Some(0));
        assert_eq!(
            step(&menu, Some(0), 1),
            Some(3),
            "past the separator and Redo"
        );
        assert_eq!(step(&menu, Some(4), 1), Some(0), "wraps to the top");
        assert_eq!(
            step(&menu, None, -1),
            Some(4),
            "up from nothing is the last"
        );
        assert_eq!(step(&menu, Some(3), -1), Some(0));
        assert_eq!(step(&items(&[("-", true), ("Off", false)]), None, 1), None);
    }

    #[test]
    fn separators_collapse() {
        let menu = items(&[
            ("-", true),
            ("A", true),
            ("-", true),
            ("-", true),
            ("B", true),
            ("-", true),
        ]);
        let tidied = tidy(&menu);
        assert_eq!(tidied.len(), 3);
        assert!(matches!(tidied[1], MenuEntry::Separator));
    }

    #[test]
    fn search_finds_items_under_their_menus_starts_first() {
        let edit = vec![
            MenuEntry::Item(MenuItem::new(1, "Copy")),
            MenuEntry::Item(MenuItem::new(2, "Find").submenu(vec![
                MenuEntry::Item(MenuItem::new(3, "Find and Replace")),
                MenuEntry::Item(MenuItem::new(4, "Use Selection to Find").enabled(false)),
            ])),
        ];
        let menus = vec![("Edit".to_string(), Rc::new(edit))];
        let found = search(&menus, "find");
        let paths: Vec<String> = found
            .iter()
            .map(|(p, i)| format!("{} › {}", p.join(" › "), i.label))
            .collect();
        assert_eq!(paths, ["Edit › Find › Find and Replace", "Edit › Find › Use Selection to Find"]);
        assert!(!found[1].1.enabled, "disabled results are kept, marked");
        assert!(search(&menus, "zzz").is_empty());
        assert!(search(&menus, "  ").is_empty());
        let initials = search(&menus, "far");
        assert_eq!(initials[0].1.label, "Find and Replace");
    }

    #[test]
    fn typing_selects_the_next_item_that_starts_with_it() {
        let menu = items(&[
            ("Copy", true),
            ("Cut", true),
            ("Close", false),
            ("Paste", true),
        ]);
        assert_eq!(type_select(&menu, None, "c"), Some(0));
        assert_eq!(type_select(&menu, Some(0), "c"), Some(1), "the next one");
        assert_eq!(
            type_select(&menu, Some(1), "c"),
            Some(0),
            "wraps, skipping disabled Close"
        );
        assert_eq!(type_select(&menu, None, "PA"), Some(3));
        assert_eq!(type_select(&menu, None, "x"), None);
    }
}

/// A menu's height as `entries` lay it out.
pub fn height(theme: &isle_tokens::Theme, entries: &[MenuEntry]) -> f32 {
    let t = &theme.tokens;
    let pad = (t.radius_card - t.radius_row).max(0.0);
    let rows: f32 = tidy(entries)
        .iter()
        .map(|e| match e {
            MenuEntry::Separator => 9.0,
            _ => t.size_menu_row,
        })
        .sum();
    rows + 2.0 * pad
}

/// Where a menu of `size` opens at `at` inside `room`: its top-leading corner on the point,
/// flipped to whichever side fits, kept `margin` from the edges.
pub fn place(at: (f32, f32), size: (f32, f32), room: (f32, f32), margin: f32) -> (f32, f32) {
    let fit = |at: f32, size: f32, room: f32| {
        let flipped = if at + size + margin > room { at - size } else { at };
        flipped.min(room - size - margin).max(margin)
    };
    (fit(at.0, size.0, room.0), fit(at.1, size.1, room.1))
}

/// A context menu in a window: `entries` at `at`, in the window's coordinates, on the window's
/// material, flipped to stay inside it. A press outside closes it, as Escape does, with
/// [`MenuEvent::Back`].
#[derive(Clone, PartialEq)]
pub struct ContextMenu {
    entries: Rc<Vec<MenuEntry>>,
    at: (f32, f32),
    on_event: EventHandler<MenuEvent>,
    first_selected: bool,
}

impl ContextMenu {
    pub fn new(entries: Rc<Vec<MenuEntry>>, at: (f32, f32), on_event: impl Into<EventHandler<MenuEvent>>) -> Self {
        Self { entries, at, on_event: on_event.into(), first_selected: false }
    }

    /// Opened from the keyboard: its first row selected.
    pub fn first_selected(mut self, first: bool) -> Self {
        self.first_selected = first;
        self
    }
}

impl Component for ContextMenu {
    fn render(&self) -> impl IntoElement {
        let host = use_try_consume::<MenuHost>();
        use_hosted(
            host.as_ref(),
            Some(HostRequest {
                entries: self.entries.clone(),
                rect: (self.at.0, self.at.1, 0., 0.),
                side: Side::Trailing,
                first_selected: self.first_selected,
                on_event: self.on_event.clone(),
            }),
        );
        if host.is_some() {
            return rect().into_element();
        }
        let theme = use_theme();
        let t = &theme.tokens;
        let mut room = use_state(|| (0f32, 0f32));
        let size = (extent(&theme, &self.entries).0, height(&theme, &self.entries));
        let (x, y) = place(self.at, size, *room.read(), t.space_s);
        let (back, closing) = (self.on_event.clone(), self.on_event.clone());
        rect()
            .position(Position::new_global().top(0.).left(0.))
            .layer(Layer::Overlay)
            .width(Size::window_percent(100.))
            .height(Size::window_percent(100.))
            .on_sized(move |e: Event<SizedEventData>| room.set_if_modified((e.area.width(), e.area.height())))
            .on_mouse_down(move |e: Event<MouseEventData>| {
                e.stop_propagation();
                closing.call(MenuEvent::Back);
            })
            .maybe_child((room.read().0 > 0.).then(|| {
                rect()
                    .position(Position::new_absolute().left(x).top(y))
                    .on_mouse_down(|e: Event<MouseEventData>| e.stop_propagation())
                    .child(
                        Menu::new(self.entries.clone(), back)
                            .material(Material::Window)
                            .first_selected(self.first_selected),
                    )
            }))
            .into_element()
    }
}

/// Which side of its rectangle a menu outside the window opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Under it, leading edges aligned: a pop-up button's or a pull-down's.
    Below,
    /// Beside its trailing edge, tops aligned: a press point's.
    Trailing,
}

/// A menu to show outside the window, by a rectangle in the window's points.
#[derive(Clone)]
pub struct HostRequest {
    pub entries: Rc<Vec<MenuEntry>>,
    pub rect: (f32, f32, f32, f32),
    pub side: Side,
    /// Opened from the keyboard: its first item selected.
    pub first_selected: bool,
    pub on_event: EventHandler<MenuEvent>,
}

/// A menu shown outside the window; dropping it closes it.
pub trait Hosted {
    /// The owner drew it again, its entries or handler perhaps changed; false once it has
    /// closed.
    fn update(&self, entries: Rc<Vec<MenuEntry>>, on_event: EventHandler<MenuEvent>) -> bool;
}

/// Shows menus outside the window, drawn by the compositor (`isle_menu_v1`). A window
/// provides it where the compositor offers that; without it menus are drawn in the window.
/// The menu's events reach `on_event` as a menu in the window sends them: a choice, or
/// [`MenuEvent::Back`] once when it closes without one.
#[derive(Clone)]
pub struct MenuHost(pub Rc<dyn Fn(HostRequest) -> Box<dyn Hosted>>);

/// Keeps `request` shown through `host` while there is one, closing it when it goes or the
/// element unmounts. One that closed and is asked for again somewhere else opens there.
fn use_hosted(host: Option<&MenuHost>, request: Option<HostRequest>) {
    let slot = use_hook(|| Rc::new(RefCell::new(None::<Box<dyn Hosted>>)));
    let at = use_hook(|| Rc::new(RefCell::new(None::<(f32, f32, f32, f32)>)));
    use_drop({
        let slot = slot.clone();
        move || drop(slot.borrow_mut().take())
    });
    let (Some(host), Some(request)) = (host, request) else {
        let gone = slot.borrow_mut().take();
        drop(gone);
        return;
    };
    let open = match slot.borrow().as_ref() {
        Some(menu) => menu.update(request.entries.clone(), request.on_event.clone()),
        None => false,
    };
    if open || (slot.borrow().is_some() && *at.borrow() == Some(request.rect)) {
        return;
    }
    let gone = slot.borrow_mut().take();
    drop(gone);
    *at.borrow_mut() = Some(request.rect);
    let menu = (host.0)(request);
    *slot.borrow_mut() = Some(menu);
}

/// A menu that opens under `anchor` while `open`: a pop-up button's or a toolbar's pull-down.
/// Drawn by the compositor outside the window where it can be, in the window under the anchor
/// otherwise.
#[derive(PartialEq)]
pub struct AnchoredMenu {
    anchor: Element,
    entries: Rc<Vec<MenuEntry>>,
    open: bool,
    on_event: EventHandler<MenuEvent>,
    offset: f32,
    first_selected: bool,
}

impl AnchoredMenu {
    pub fn new(
        anchor: impl IntoElement,
        entries: Rc<Vec<MenuEntry>>,
        open: bool,
        on_event: impl Into<EventHandler<MenuEvent>>,
    ) -> Self {
        Self {
            anchor: anchor.into_element(),
            entries,
            open,
            on_event: on_event.into(),
            offset: 0.,
            first_selected: false,
        }
    }

    /// The gap between the anchor and the menu.
    pub fn offset(mut self, offset: f32) -> Self {
        self.offset = offset;
        self
    }

    /// Opens with its first row selected, as a pop-up button's does.
    pub fn first_selected(mut self, first: bool) -> Self {
        self.first_selected = first;
        self
    }
}

impl Component for AnchoredMenu {
    fn render(&self) -> impl IntoElement {
        let host = use_try_consume::<MenuHost>();
        let mut area = use_state(|| None::<(f32, f32, f32, f32)>);
        let at = *area.read();
        use_hosted(
            host.as_ref(),
            at.filter(|_| self.open).map(|(x, y, w, h)| HostRequest {
                entries: self.entries.clone(),
                rect: (x, y, w, h + self.offset),
                side: Side::Below,
                first_selected: self.first_selected,
                on_event: self.on_event.clone(),
            }),
        );
        let anchor = rect()
            .on_sized(move |e: Event<SizedEventData>| {
                let a = e.area;
                area.set_if_modified(Some((a.min_x(), a.min_y(), a.width(), a.height())));
            })
            .child(self.anchor.clone());
        if host.is_some() {
            return anchor.into_element();
        }
        Attached::new(anchor)
            .bottom()
            .offset(self.offset)
            .maybe_child(self.open.then(|| {
                Menu::new(self.entries.clone(), self.on_event.clone())
                    .material(Material::Window)
                    .first_selected(self.first_selected)
            }))
            .into_element()
    }
}

#[cfg(test)]
mod context_tests {
    use super::*;

    #[test]
    fn a_context_menu_flips_to_the_side_that_fits() {
        let room = (800., 600.);
        assert_eq!(place((100., 100.), (220., 300.), room, 8.), (100., 100.));
        assert_eq!(place((700., 100.), (220., 300.), room, 8.), (480., 100.), "flipped left");
        assert_eq!(place((100., 500.), (220., 300.), room, 8.), (100., 200.), "flipped up");
        assert_eq!(place((100., 200.), (220., 590.), room, 8.), (100., 8.), "kept inside");
    }
}
