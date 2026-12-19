//! The icon or prompt and the list on a focused sign-in field: which field it is, where it
//! is, what it offers, and the fill committed through `text-input-v3` (`platform.md`,
//! Passwords and AutoFill 7–9).

use std::time::{Duration, Instant};

use isle_shell::autofill::{self as shell, AutoFillAction};
use isle_vault::{EntryId, Field as VaultField};
use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::wp::text_input::zv3::server::zwp_text_input_v3::{
            ContentHint, ContentPurpose,
        },
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size},
    wayland::text_input::TextInputSeat,
};
use tracing::{info, warn};

use super::{atspi::Focused, vault};
use crate::state::State;

/// How far in from its leading edge GTK draws an empty field's caret.
const CARET_INSET: i32 = 9;
/// How recent a focus event or a press must be to place the field that took focus.
const PLACE_WITHIN: Duration = Duration::from_millis(1500);
/// A password field focused this soon after an email field's fill offers that entry first.
const JUST_USED: Duration = Duration::from_secs(30);
/// A field finding nothing asks for the list again when it is older than this.
pub const STALE: Duration = Duration::from_secs(60);
/// The list's width when the field's own is unknown or narrower.
const LIST_WIDTH: f32 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Password,
    Email,
}

impl Kind {
    /// What a field's content type makes it: a password by its purpose or, as Qt says it, by
    /// the hidden and sensitive hints; an email only where the app declares one.
    pub fn of(hint: ContentHint, purpose: ContentPurpose) -> Option<Kind> {
        if matches!(purpose, ContentPurpose::Password | ContentPurpose::Pin)
            || hint.contains(ContentHint::HiddenText | ContentHint::SensitiveData)
        {
            return Some(Kind::Password);
        }
        (purpose == ContentPurpose::Email).then_some(Kind::Email)
    }

    fn field(self) -> VaultField {
        match self {
            Kind::Password => VaultField::Password,
            Kind::Email => VaultField::User,
        }
    }
}

/// A fill for a field that has not taken focus back yet; dropped, and zeroed, unless that
/// field returns within `WAIT_FOR_FIELD`.
pub struct Waiting {
    surface: WlSurface,
    kind: Kind,
    window_id: u64,
    id: EntryId,
    secret: zeroize::Zeroizing<String>,
    at: Instant,
}

const WAIT_FOR_FIELD: Duration = Duration::from_secs(3);

/// A field focus left, and where it was.
pub struct Left {
    pub surface: WlSurface,
    pub kind: Kind,
    pub place: Place,
}

/// Where the field is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Its bounds, in its surface's coordinates, from AT-SPI.
    Field(Rectangle<i32, Logical>),
    /// Where the click that focused it landed, in the global space.
    Click(Point<f64, Logical>),
    /// Its caret, in its surface's coordinates, from `text-input-v3`.
    Caret(Rectangle<i32, Logical>),
}

/// The field AutoFill is on.
pub struct Open {
    pub surface: WlSurface,
    pub window: Window,
    pub window_id: u64,
    pub pid: Option<i32>,
    /// The app's id and its other names, for the skip list and the table of sites.
    pub names: Vec<String>,
    pub app_name: String,
    pub kind: Kind,
    pub place: Option<Place>,
    /// The field's caret as last committed, in its surface's coordinates.
    pub caret: Option<Rectangle<i32, Logical>>,
    /// A fill, typing or its ✕ took the prompt away.
    pub typed: bool,
    pub entries: Vec<EntryId>,
    pub just_used: Option<EntryId>,
    pub list_open: bool,
    pub selected: usize,
    pub menu: bool,
    pub since: Instant,
    /// The icon's or prompt's and the list's top-leading corners as last drawn, in the global
    /// space.
    pub drawn: Option<((f32, f32), (f32, f32))>,
}

impl State {
    /// A field took `text-input-v3`, said what it is, or gave it up.
    pub fn autofill_field(&mut self, content: Option<(ContentHint, ContentPurpose)>) {
        let kind = content.and_then(|(hint, purpose)| Kind::of(hint, purpose));
        let Some(kind) = kind else {
            self.autofill_close();
            return;
        };
        if self.isle.lock.locked || !self.isle.settings.autofill.enabled {
            self.autofill_close();
            return;
        }
        let Some(surface) = self.isle.seat.text_input().focus() else {
            self.autofill_close();
            return;
        };
        // The same field resends its content type after each key and commit.
        if let Some(open) = &self.isle.autofill.open
            && open.surface == surface
            && open.kind == kind
        {
            return;
        }
        let Some(record) = self.isle.wm.for_surface(&surface) else {
            self.autofill_close();
            return;
        };
        let (app_id, _) = record.names();
        let names: Vec<String> = [record.app.clone(), app_id]
            .into_iter()
            .filter(|n| !n.is_empty())
            .collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        if self
            .isle
            .settings
            .autofill
            .skip
            .iter()
            .any(|p| isle_keys::tables::matches(p, &refs))
        {
            self.autofill_close();
            return;
        }
        let (window, window_id, pid) = (record.window.clone(), record.id, record.pid);
        let app_name = {
            let n = self.isle.app_name(&record.app);
            if n.is_empty() { names.first().cloned().unwrap_or_default() } else { n }
        };
        let now = Instant::now();
        let list = self.isle.autofill.list.clone();
        let mut entries = entries_for(&list, &names);
        if entries.is_empty() && list.read_at().is_none_or(|t| now.duration_since(t) > STALE) {
            self.isle.autofill.ask(vault::Ask::Refresh(None));
        }
        let just_used = match (&self.isle.autofill.just_used, kind) {
            (Some((w, id, at)), Kind::Password)
                if *w == window_id && now.duration_since(*at) < JUST_USED && list.get(id).is_some() =>
            {
                entries.retain(|e| e != id);
                entries.insert(0, id.clone());
                Some(id.clone())
            }
            _ => None,
        };
        let mut place = self.autofill_place_for(pid, &window, now);
        // Under a prompt the list waits for Fill.
        let mut list_open = !entries.is_empty() && matches!(place, Some(Place::Field(_)));
        // Focus back from a prompt or another window: the field where it was, its list closed.
        if place.is_none()
            && let Some(left) = &self.isle.autofill.left
            && left.surface == surface
            && left.kind == kind
            && match left.place {
                Place::Click(at) => self
                    .isle
                    .space
                    .element_geometry(&window)
                    .is_some_and(|f| f.to_f64().contains(at)),
                Place::Field(_) | Place::Caret(_) => true,
            }
        {
            place = Some(left.place);
            list_open = false;
        }
        info!(app = %app_name, ?kind, count = entries.len(), placed = place.is_some(), "autofill field");
        self.isle.autofill.open = Some(Open {
            surface,
            window,
            window_id,
            pid,
            names,
            app_name,
            kind,
            place,
            caret: None,
            typed: false,
            list_open,
            entries,
            just_used,
            selected: 0,
            menu: false,
            since: now,
            drawn: None,
        });
        self.autofill_draw();
        if let Some(w) = self.isle.autofill.waiting.take()
            && self.isle.autofill.open.as_ref().is_some_and(|o| o.surface == w.surface)
            && w.kind == kind
            && now.duration_since(w.at) < WAIT_FOR_FIELD
        {
            if let Some(open) = self.isle.autofill.open.as_mut() {
                open.list_open = false;
            }
            self.autofill_draw();
            let surface = w.surface.clone();
            self.autofill_commit(&surface, w.kind, w.window_id, w.id, Ok(w.secret));
        }
    }

    fn autofill_place_for(&mut self, pid: Option<i32>, window: &Window, now: Instant) -> Option<Place> {
        if let (Some(f), Some(pid)) = (self.isle.autofill.focused, pid)
            && f.pid as i32 == pid
            && now.duration_since(f.at) < PLACE_WITHIN
            && f.w > 0
            && f.h > 0
        {
            let field = Rectangle::new((f.x, f.y).into(), (f.w, f.h).into());
            if let Some(field) = self.autofill_extents(f.pid, window, field, None, now) {
                return Some(Place::Field(field));
            }
        }
        let (at, when) = self.isle.autofill.last_press?;
        let frame = self.isle.space.element_geometry(window)?;
        (now.duration_since(when) < PLACE_WITHIN && frame.to_f64().contains(at)).then_some(Place::Click(at))
    }

    /// The list was read again: the open field's entries follow it.
    pub fn autofill_reread(&mut self) {
        let list = self.isle.autofill.list.clone();
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return;
        };
        let mut entries = entries_for(&list, &open.names);
        if let Some(id) = &open.just_used
            && entries.contains(id)
        {
            entries.retain(|e| e != id);
            entries.insert(0, id.clone());
        }
        if entries == open.entries {
            return;
        }
        if open.entries.is_empty() && !entries.is_empty() && matches!(open.place, Some(Place::Field(_))) {
            open.list_open = true;
        }
        open.entries = entries;
        open.selected = open.selected.min(open.entries.len().saturating_sub(1));
        self.autofill_draw();
    }

    /// AT-SPI said what took focus; a field waiting for its place takes it.
    pub fn autofill_focused(&mut self, focused: Focused) {
        self.isle.autofill.focused = Some(focused);
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return;
        };
        let field = Rectangle::new((focused.x, focused.y).into(), (focused.w, focused.h).into());
        if open.pid == Some(focused.pid as i32)
            && !matches!(open.place, Some(Place::Field(_)))
            && focused.at.duration_since(open.since) < PLACE_WITHIN
            && focused.w > 0
        {
            let (window, caret) = (open.window.clone(), open.caret);
            let Some(field) = self.autofill_extents(focused.pid, &window, field, caret, focused.at) else {
                return;
            };
            if let Some(open) = self.isle.autofill.open.as_mut() {
                open.place = Some(Place::Field(field));
                open.list_open = !open.entries.is_empty();
            }
            self.autofill_draw();
        }
    }

    /// The field's caret: a field without extents hangs its list under it, where it stays
    /// as the caret moves, and extents that miss it are not trusted.
    pub fn autofill_caret(&mut self, caret: Rectangle<i32, Logical>) {
        let surface = self.isle.seat.text_input().focus();
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return;
        };
        if surface.as_ref() != Some(&open.surface) {
            return;
        }
        open.caret = Some(caret);
        if open.typed {
            return;
        }
        let place = match open.place {
            Some(Place::Caret(_)) => return,
            Some(Place::Field(field)) if holds(field, caret) => return,
            Some(Place::Field(field)) => {
                let (pid, window) = (open.pid.unwrap_or_default() as u32, open.window.clone());
                self.autofill_extents(pid, &window, field, Some(caret), Instant::now())
                    .map_or(Place::Caret(caret), Place::Field)
            }
            None | Some(Place::Click(_)) => {
                let (pid, window, since) = (open.pid, open.window.clone(), open.since);
                let now = Instant::now();
                self.isle
                    .autofill
                    .focused
                    .filter(|f| {
                        let apart = f.at.max(since).duration_since(f.at.min(since));
                        Some(f.pid as i32) == pid && f.w > 0 && apart < PLACE_WITHIN
                    })
                    .and_then(|f| {
                        let field = Rectangle::new((f.x, f.y).into(), (f.w, f.h).into());
                        self.autofill_extents(f.pid, &window, field, Some(caret), now)
                    })
                    .map_or(Place::Caret(caret), Place::Field)
            }
        };
        if let Some(open) = self.isle.autofill.open.as_mut() {
            open.list_open = matches!(place, Place::Field(_)) && !open.entries.is_empty();
            open.place = Some(place);
        }
        self.autofill_draw();
    }

    /// AT-SPI's extents as the field in its surface's coordinates. Extents that miss the
    /// field's caret or the click that focused it are not trusted again from that process, as
    /// libadwaita's dialogs offset theirs; their size still holds, so with a caret the field
    /// is that size at the caret.
    fn autofill_extents(
        &mut self,
        pid: u32,
        window: &Window,
        field: Rectangle<i32, Logical>,
        caret: Option<Rectangle<i32, Logical>>,
        now: Instant,
    ) -> Option<Rectangle<i32, Logical>> {
        if !self.isle.autofill.misplaced.contains(&pid) && self.autofill_fits(window, field, caret, now) {
            return Some(field);
        }
        self.isle.autofill.misplaced.insert(pid);
        let c = caret?;
        let at = Point::from((c.loc.x - CARET_INSET, c.loc.y + (c.size.h - field.size.h) / 2));
        let at = Rectangle::new(at, field.size);
        let surface = Rectangle::new(window.geometry().loc, window.geometry().size);
        (surface.contains_rect(at) && self.autofill_fits(window, at, caret, now)).then_some(at)
    }

    /// Whether `field`, in its surface's coordinates, holds its caret and the recent click on
    /// its window, where known.
    fn autofill_fits(
        &self,
        window: &Window,
        field: Rectangle<i32, Logical>,
        caret: Option<Rectangle<i32, Logical>>,
        now: Instant,
    ) -> bool {
        if caret.is_some_and(|c| !holds(field, c)) {
            return false;
        }
        let (Some((at, when)), Some(frame), Some(origin)) = (
            self.isle.autofill.last_press,
            self.isle.space.element_geometry(window),
            self.autofill_surface_origin(window),
        ) else {
            return true;
        };
        if now.saturating_duration_since(when) >= PLACE_WITHIN || !frame.to_f64().contains(at) {
            return true;
        }
        Rectangle::new(origin + field.loc, field.size).to_f64().contains(at)
    }

    /// A press anywhere, kept to place a field the press focuses.
    pub fn autofill_press(&mut self, at: Point<f64, Logical>) {
        self.isle.autofill.last_press = Some((at, Instant::now()));
    }

    pub fn autofill_close(&mut self) {
        if let Some(open) = self.isle.autofill.open.take() {
            self.isle.autofill.left = open.place.map(|place| Left {
                surface: open.surface,
                kind: open.kind,
                place,
            });
            self.isle.shell.close("autofill");
            self.dispatch_shell();
            self.isle.queue_redraw_all();
        }
    }

    /// The field's surface's origin in the global space.
    fn autofill_surface_origin(&self, window: &Window) -> Option<Point<i32, Logical>> {
        Some(self.isle.space.element_location(window)? - window.geometry().loc)
    }

    /// Lays out and shows the icon or the prompt and the list for the open field.
    pub fn autofill_draw(&mut self) {
        let Some(open) = &self.isle.autofill.open else {
            return;
        };
        let Some(place) = open.place else {
            self.isle.shell.close("autofill");
            return;
        };
        let theme = self.isle.shell.theme().clone();
        let t = &theme.tokens;
        let gap = t.space_xxs;
        let Some(origin) = self.autofill_surface_origin(&open.window) else {
            return;
        };
        // The icon in the field and the list under it; where the field's place is unknown, a
        // prompt centred on the window with the list under it (B210).
        let (corner, size, prompt, list_at, width) = match place {
            Place::Field(r) => {
                let field = Rectangle::new(origin + r.loc, r.size).to_f64();
                let icon = (
                    (field.loc.x + field.size.w) as f32 - t.space_xs - shell::ICON,
                    field.loc.y as f32 + (field.size.h as f32 - shell::ICON) / 2.0,
                );
                let width = (field.size.w as f32).max(LIST_WIDTH.min(field.size.w as f32 * 1.5));
                let list = (field.loc.x as f32, (field.loc.y + field.size.h) as f32 + gap);
                (icon, (shell::ICON, shell::ICON), false, list, width)
            }
            Place::Click(_) | Place::Caret(_) => {
                if open.entries.is_empty() {
                    self.isle.shell.close("autofill");
                    return;
                }
                let content = Rectangle::new(origin + open.window.geometry().loc, open.window.geometry().size);
                let (left, w) = (content.loc.x as f32, content.size.w as f32);
                let middle = left + w / 2.0;
                // The prompt and the list share a width and a leading edge.
                let width = LIST_WIDTH.min(w);
                // Under Isle's title bar; above a window that draws its own, clear of its
                // content, unless that is off the screen.
                let top = content.loc.y as f32;
                let above = top - t.space_s - shell::PROMPT_HEIGHT;
                let screen_top = self
                    .isle
                    .space
                    .output_under(content.loc.to_f64())
                    .next()
                    .and_then(|o| self.isle.space.output_geometry(o))
                    .map_or(f32::MIN, |g| g.loc.y as f32);
                let y = if self.isle.wants_bar(open.window_id) || above < screen_top {
                    top + t.space_xs
                } else {
                    above
                };
                let at = ((middle - width / 2.0).max(left), y);
                let list = (at.0, at.1 + shell::PROMPT_HEIGHT + gap);
                (at, (width, shell::PROMPT_HEIGHT), true, list, width)
            }
        };
        let rows: Vec<shell::Row> = open
            .entries
            .iter()
            .filter_map(|id| self.isle.autofill.list.get(id))
            .map(|e| shell::Row {
                title: e.title.clone(),
                user: e.user.clone().unwrap_or_default(),
                source: e.id.source.name().to_owned(),
                just_used: open.just_used.as_ref() == Some(&e.id),
            })
            .collect();
        let list = open.list_open.then(|| shell::List {
            at: list_at,
            width,
            selected: (!rows.is_empty()).then_some(open.selected.min(rows.len().saturating_sub(1))),
            rows: rows.clone(),
            menu: open.menu,
        });
        // The box holding the icon, the list and the menu, with room for their shadows.
        let m = shell::margin(&theme);
        let mut left = corner.0.min(list_at.0);
        let mut top = corner.1.min(list_at.1);
        let mut right = corner.0 + size.0 + 6.0;
        let mut bottom = corner.1 + size.1;
        if let Some(l) = &list {
            right = right.max(l.at.0 + l.width);
            bottom = bottom.max(l.at.1 + shell::list_height(&theme, l));
            if l.menu {
                bottom = bottom.max(l.at.1 + 40.0 + shell::menu_height(&theme));
            }
        }
        left -= m;
        top -= m + 6.0;
        right += m;
        bottom += m;
        let Some(output) = self
            .isle
            .space
            .output_under(Point::from((corner.0 as f64, corner.1 as f64)))
            .next()
            .or_else(|| self.isle.space.outputs().next())
            .cloned()
        else {
            return;
        };
        let Some(screen) = self.isle.space.output_geometry(&output) else {
            return;
        };
        let rel = |(x, y): (f32, f32)| (x - left, y - top);
        if let Some(open) = self.isle.autofill.open.as_mut() {
            open.drawn = Some((corner, list_at));
        }
        let open = self.isle.autofill.open.as_ref().unwrap();
        let model = shell::Fill {
            app: open.app_name.clone(),
            icon: (!prompt).then(|| rel(corner)),
            prompt: prompt.then(|| (rel(corner), size.0)),
            count: rows.len(),
            list: list.map(|mut l| {
                l.at = rel(l.at);
                l
            }),
        };
        let geometry = Rectangle::new(
            (left.floor() as i32 - screen.loc.x, top.floor() as i32 - screen.loc.y).into(),
            ((right - left).ceil() as i32, (bottom - top).ceil() as i32).into(),
        );
        let surface = self.isle.autofill_surface.clone();
        surface.set_model(model.clone());
        self.isle.shell.with_root("autofill", || surface.set(model.clone()));
        let place = isle_shell::OutputPlace {
            output: output.clone(),
            geometry: screen,
            scale: output.current_scale().fractional_scale(),
        };
        self.isle.shell.open_placed("autofill", &place, geometry);
        self.dispatch_shell();
        self.isle.queue_redraw_all();
    }

    pub fn autofill_action(&mut self, action: AutoFillAction) {
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return;
        };
        match action {
            AutoFillAction::Icon => {
                open.list_open = !open.list_open;
                open.menu = false;
            }
            AutoFillAction::Hover(i) => {
                if open.selected == i {
                    return;
                }
                open.selected = i;
            }
            AutoFillAction::More => open.menu = !open.menu,
            AutoFillAction::Dismiss => {
                open.place = None;
                open.typed = true;
                open.list_open = false;
                open.menu = false;
            }
            AutoFillAction::Choose(i) => {
                open.selected = i;
                self.autofill_fill();
                return;
            }
            AutoFillAction::Passwords => {
                let app = open.names.first().cloned().unwrap_or_default();
                open.list_open = false;
                open.menu = false;
                self.autofill_draw();
                crate::binds::spawn(&format!(
                    "isle-keychain --autofill-for {}",
                    shell_quote(&app)
                ));
                return;
            }
            AutoFillAction::DontOffer => {
                let app = open.names.first().cloned().unwrap_or_default();
                let mut skip = self.isle.settings.autofill.skip.clone();
                if !skip.contains(&app) {
                    skip.push(app);
                }
                self.isle.write_setting("autofill.skip", isle_settings::Value::List(skip.clone()));
                self.isle.settings.autofill.skip = skip;
                self.autofill_close();
                return;
            }
        }
        self.autofill_draw();
    }

    /// Fills the field with the selected entry: the password into a password field, the
    /// user name into an email field, fetched for this fill alone.
    pub fn autofill_fill(&mut self) {
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return;
        };
        let Some(id) = open.entries.get(open.selected).cloned() else {
            return;
        };
        open.list_open = false;
        open.menu = false;
        let (surface, kind, window_id) = (open.surface.clone(), open.kind, open.window_id);
        self.autofill_draw();
        let last_input = self.isle.idle.last_input();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.isle.autofill.ask(vault::Ask::Fetch {
            id: id.clone(),
            field: kind.field(),
            last_input,
            reply: tx,
        });
        self.isle.run_service(
            async move { rx.await.map_err(|e| Box::new(e) as isle_bus::Error) },
            move |state, fetched| {
                let fetched = match fetched {
                    Ok(f) => f,
                    Err(_) => return,
                };
                state.autofill_commit(&surface, kind, window_id, id, fetched);
            },
        );
    }

    fn autofill_commit(
        &mut self,
        surface: &WlSurface,
        kind: Kind,
        window_id: u64,
        id: EntryId,
        fetched: vault::Fetched,
    ) {
        let secret = match fetched {
            Ok(s) => s,
            Err(vault::Failure::Refused) => return,
            Err(vault::Failure::Vault(e)) => {
                warn!("autofill: the fetch failed: {e}");
                return;
            }
        };
        // Only into the field it was chosen for, which may still be coming back.
        let ti = self.isle.seat.text_input();
        if ti.focus().as_ref() != Some(surface)
            || self.isle.autofill.open.as_ref().is_none_or(|o| &o.surface != surface || o.kind != kind)
        {
            self.isle.autofill.waiting = Some(Waiting {
                surface: surface.clone(),
                kind,
                window_id,
                id,
                secret,
                at: Instant::now(),
            });
            return;
        }
        ti.with_active_text_input(|t, _| t.commit_string(Some(String::from(secret.as_str()))));
        ti.done(false);
        info!(source = id.source.name(), ?kind, "autofill filled");
        // A filled field needs no prompt.
        if let Some(open) = self.isle.autofill.open.as_mut()
            && matches!(open.place, Some(Place::Click(_) | Place::Caret(_)))
        {
            open.place = None;
            open.typed = true;
            self.autofill_draw();
        }
        if kind == Kind::Email {
            self.isle.autofill.just_used = Some((window_id, id, Instant::now()));
        }
    }

    /// While the list is open, ↑ ↓ choose, Return fills and Escape closes it; any other key
    /// closes it and reaches the field. True when the key was the list's.
    pub fn autofill_key(&mut self, keysym: u32) -> bool {
        use smithay::input::keyboard::keysyms as k;
        let Some(open) = self.isle.autofill.open.as_mut() else {
            return false;
        };
        let ours = matches!(keysym, k::KEY_Up | k::KEY_Down | k::KEY_Return | k::KEY_KP_Enter | k::KEY_Escape);
        // Typing takes the prompt away; ⌘\ still fills through Spotlight.
        if !ours && matches!(open.place, Some(Place::Click(_) | Place::Caret(_))) {
            open.place = None;
            open.typed = true;
            open.list_open = false;
            open.menu = false;
            self.autofill_draw();
            return false;
        }
        if !open.list_open {
            return false;
        }
        let rows = open.entries.len();
        match keysym {
            k::KEY_Up if rows > 0 => open.selected = open.selected.saturating_sub(1),
            k::KEY_Down if rows > 0 => open.selected = (open.selected + 1).min(rows - 1),
            k::KEY_Return | k::KEY_KP_Enter if rows > 0 => {
                self.autofill_fill();
                return true;
            }
            k::KEY_Escape => {
                open.list_open = false;
                open.menu = false;
            }
            _ if ours => return true,
            _ => {
                open.list_open = false;
                open.menu = false;
                self.autofill_draw();
                return false;
            }
        }
        self.autofill_draw();
        true
    }
}

/// Whether `field` holds the middle of `caret`, both in the same surface's coordinates.
fn holds(field: Rectangle<i32, Logical>, caret: Rectangle<i32, Logical>) -> bool {
    let middle = caret.loc + Point::from((caret.size.w / 2, caret.size.h / 2));
    Rectangle::new(field.loc - Point::from((2, 2)), field.size + Size::from((4, 4))).contains(middle)
}

/// The entries for an app known by `names`: those remembered for it, then its sites'.
pub fn entries_for(list: &isle_vault::list::List, names: &[String]) -> Vec<EntryId> {
    let remembered = remembered_for(names);
    let mut entries: Vec<EntryId> = Vec::new();
    for name in names {
        for e in list.for_app(name, &remembered) {
            if !entries.contains(&e.id) {
                entries.push(e.id.clone());
            }
        }
    }
    entries
}

/// The entries AutoFill was told to use for one of `names`.
fn remembered_for(names: &[String]) -> Vec<EntryId> {
    use isle_state::StateDir;
    let dir = StateDir::new(StateDir::default_dir());
    let (saved, _) = dir.load::<isle_state::domains::AutoFill>();
    names
        .iter()
        .filter_map(|n| saved.used_for.get(n))
        .flatten()
        .filter_map(|s| EntryId::from_state(s))
        .collect()
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extents_hold_a_caret_inside_them_and_not_one_a_field_below() {
        let field = Rectangle::new((120, 90).into(), (170, 34).into());
        assert!(holds(field, Rectangle::new((130, 98).into(), (0, 18).into())));
        assert!(!holds(field, Rectangle::new((130, 138).into(), (0, 18).into())));
    }
}
