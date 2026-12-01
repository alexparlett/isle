//! Picture-in-picture windows: recognised, held in a corner of their screen and kept in
//! aspect (`p20a-windows.md` choices 6–12; P1 `surfaces/pip.md`).

use smithay::{
    output::Output,
    utils::{Logical, Point, Rectangle, Size},
};

use super::geometry::{self, Rect};
use crate::state::{Isle, State};

/// The title players give their picture-in-picture window, matched without case and with
/// hyphens read as spaces.
const TITLE: &str = "picture in picture";
/// The `xdg_toplevel_tag` that marks one.
pub const TAG: &str = "picture-in-picture";
/// How far ahead, in seconds, a throw is followed to find the corner it heads for.
const THROW_AHEAD: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    /// The order a new window looks for a free corner in: bottom ones first, trailing first.
    pub const ORDER: [Corner; 4] = [
        Corner::BottomRight,
        Corner::BottomLeft,
        Corner::TopRight,
        Corner::TopLeft,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Corner::TopLeft => "top-left",
            Corner::TopRight => "top-right",
            Corner::BottomLeft => "bottom-left",
            Corner::BottomRight => "bottom-right",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ORDER.into_iter().find(|c| c.name() == name)
    }

    /// The quarter zone it stands for, as the quarter chords and the zone preview name it.
    pub fn zone(self) -> geometry::Zone {
        match self {
            Corner::TopLeft => geometry::Zone::TopLeft,
            Corner::TopRight => geometry::Zone::TopRight,
            Corner::BottomLeft => geometry::Zone::BottomLeft,
            Corner::BottomRight => geometry::Zone::BottomRight,
        }
    }

    pub fn of_zone(zone: geometry::Zone) -> Option<Self> {
        Self::ORDER.into_iter().find(|c| c.zone() == zone)
    }

    fn top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }

    fn left(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::BottomLeft)
    }
}

/// Where a picture-in-picture window sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Corner(Corner),
    /// Dropped with the move modifier: its top left from the work area's.
    Free(Point<i32, Logical>),
}

fn centre(rect: Rect) -> Point<f64, Logical> {
    let r = rect.to_f64();
    r.loc + r.size.downscale(2.0).to_point()
}

pub fn recognised(title: &str, tag: Option<&str>) -> bool {
    title.replace('-', " ").eq_ignore_ascii_case(TITLE) || tag == Some(TAG)
}

/// The sizes a picture-in-picture window may take on one screen, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub default_width: f64,
    pub min_width: f64,
    pub max_width: f64,
    pub max_height: f64,
}

impl Limits {
    pub fn of(area: Rect, tokens: &isle_tokens::Tokens) -> Self {
        Self {
            default_width: tokens.size_pip_width as f64,
            min_width: tokens.size_pip_min_width as f64,
            max_width: area.size.w as f64 * tokens.size_pip_max_scale as f64,
            max_height: area.size.h as f64 / 2.0,
        }
    }

    /// `width` at `aspect` (width over height), brought within the limits; the floor wins
    /// over the ceiling on a screen too small for both.
    pub fn sized(&self, aspect: f64, width: f64) -> Size<i32, Logical> {
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 16.0 / 9.0 };
        let w = width.min(self.max_width).min(self.max_height * aspect).max(self.min_width).round();
        (w as i32, (w / aspect).round().max(1.0) as i32).into()
    }

    /// `size` brought within the limits, its aspect kept.
    pub fn fit(&self, size: Size<i32, Logical>) -> Size<i32, Logical> {
        self.sized(size.w as f64 / size.h.max(1) as f64, size.w as f64)
    }
}

/// Where a window of `size` sits at `spot` in `area`, `inset` from its edges; a free place
/// is kept wholly inside the area.
pub fn rect_at(area: Rect, size: Size<i32, Logical>, spot: Spot, inset: i32) -> Rect {
    let loc = match spot {
        Spot::Corner(corner) => {
            let x = if corner.left() {
                area.loc.x + inset
            } else {
                area.loc.x + area.size.w - inset - size.w
            };
            let y = if corner.top() {
                area.loc.y + inset
            } else {
                area.loc.y + area.size.h - inset - size.h
            };
            (x, y).into()
        }
        Spot::Free(at) => area.loc + at,
    };
    geometry::clamp_whole(Rectangle::new(loc, size), area)
}

/// The corner whose quarter of `area` holds `at`.
pub fn nearest(area: Rect, at: Point<f64, Logical>) -> Corner {
    let middle = area.to_f64().loc + area.to_f64().size.downscale(2.0).to_point();
    match (at.y < middle.y, at.x < middle.x) {
        (true, true) => Corner::TopLeft,
        (true, false) => Corner::TopRight,
        (false, true) => Corner::BottomLeft,
        (false, false) => Corner::BottomRight,
    }
}

/// The corner a window released with its centre at `at`, moving at `velocity` points per
/// second, settles in: the one it was thrown toward when faster than `flick`, else the
/// nearest.
pub fn settle(area: Rect, at: Point<f64, Logical>, velocity: Point<f64, Logical>, flick: f64) -> Corner {
    if velocity.x.hypot(velocity.y) > flick {
        return nearest(area, at + velocity.upscale(THROW_AHEAD));
    }
    nearest(area, at)
}

/// The corner a new window takes: the last used if free, else the next free one, else the
/// last used.
pub fn next_corner(last: Corner, taken: &[Corner]) -> Corner {
    if !taken.contains(&last) {
        return last;
    }
    Corner::ORDER
        .into_iter()
        .find(|c| !taken.contains(c))
        .unwrap_or(last)
}

impl Isle {
    /// Whether `id`'s title or tag marks it as a picture-in-picture window.
    pub fn is_pip_window(&self, id: u64) -> bool {
        let Some(record) = self.wm.get(id) else {
            return false;
        };
        if record.parent.is_some() {
            return false;
        }
        let tag = record.surface().and_then(|s| {
            smithay::wayland::compositor::with_states(&s, |states| {
                states
                    .data_map
                    .get::<smithay::wayland::xdg_toplevel_tag::XdgToplevelTagSurfaceData>()
                    .and_then(|d| d.tag())
            })
        });
        recognised(&record.names().1, tag.as_deref())
    }

    /// The part of `output` a picture-in-picture window sits in: the screen less the strip
    /// and what layer-shell keeps, whatever the desktop's arrangement.
    pub fn pip_area(&self, output: &Output) -> Rect {
        let geometry = self.space.output_geometry(output).unwrap_or_default();
        let mut free = smithay::desktop::layer_map_for_output(output).non_exclusive_zone();
        free.loc += geometry.loc;
        geometry::work_area(geometry, free, self.strip())
    }

    pub fn pip_limits(&self, output: &Output) -> Limits {
        Limits::of(self.pip_area(output), &self.shell.theme().tokens)
    }

    fn pip_inset(&self) -> i32 {
        self.shell.theme().tokens.space_l.round() as i32
    }

    /// Where `id` belongs now at its present size.
    pub fn pip_rect(&self, id: u64) -> Option<Rect> {
        let record = self.wm.get(id)?;
        let spot = record.pip?;
        let output = self.output_of(id)?;
        let size = record.window.geometry().size;
        Some(rect_at(self.pip_area(&output), size, spot, self.pip_inset()))
    }

    /// What `output` remembers: its spot and size.
    pub fn pip_saved(&self, output: &Output) -> Option<(Spot, Size<i32, Logical>)> {
        let place = self.pip.screens.get(&Self::output_identity(output))?;
        let spot = match Corner::parse(&place.corner) {
            Some(corner) => Spot::Corner(corner),
            None => Spot::Free((place.x, place.y).into()),
        };
        Some((spot, (place.width, place.height).into()))
    }

    /// The corners other picture-in-picture windows hold on `output`.
    fn pip_taken(&self, output: &Output, except: u64) -> Vec<Corner> {
        self.wm
            .records
            .iter()
            .filter(|r| r.id != except && r.mapped && self.output_of(r.id).as_ref() == Some(output))
            .filter_map(|r| match r.pip {
                Some(Spot::Corner(corner)) => Some(corner),
                _ => None,
            })
            .collect()
    }

    /// The spot a new picture-in-picture window takes on `output`.
    fn pip_spot_for(&self, id: u64, output: &Output) -> Spot {
        let last = self.pip_saved(output).map(|(spot, _)| spot);
        match last {
            Some(Spot::Free(at)) if self.pip_taken(output, id).is_empty() => Spot::Free(at),
            Some(Spot::Corner(corner)) => Spot::Corner(next_corner(corner, &self.pip_taken(output, id))),
            _ => Spot::Corner(next_corner(Corner::BottomRight, &self.pip_taken(output, id))),
        }
    }

    /// Remembers `id`'s spot and size for its screen.
    pub fn save_pip(&mut self, id: u64) {
        let (Some(record), Some(output)) = (self.wm.get(id), self.output_of(id)) else {
            return;
        };
        let Some(spot) = record.pip else {
            return;
        };
        let size = record.window.geometry().size;
        let (corner, at) = match spot {
            Spot::Corner(corner) => (corner.name().to_owned(), Point::default()),
            Spot::Free(at) => ("free".to_owned(), at),
        };
        let place = isle_state::domains::PipPlace {
            corner,
            x: at.x,
            y: at.y,
            width: size.w,
            height: size.h,
        };
        self.pip.screens.insert(Self::output_identity(&output), place);
        if let Some(saver) = &self.pip_saver {
            saver.save(self.pip.clone());
        }
    }

    /// Where a drag of `id` would settle if released now at `velocity`; `None` while it would
    /// stay where dropped.
    pub fn pip_preview(&mut self, id: u64, velocity: Option<Point<f64, Logical>>) {
        let target = velocity.and_then(|velocity| {
            let frame = self.frame(id)?;
            let output = self.output_of(id)?;
            let area = self.pip_area(&output);
            let flick = self.shell.theme().tokens.motion_flick_speed as f64;
            let corner = settle(area, centre(frame), velocity, flick);
            let rect = rect_at(area, frame.size, Spot::Corner(corner), self.pip_inset());
            Some((output, corner.zone(), rect))
        });
        self.set_zone_preview(id, target);
    }

    /// Puts every picture-in-picture window back at its spot, as after a screen goes: one
    /// left on no screen takes the same corner of the screen with focus.
    pub fn place_all_pip(&mut self) {
        let ids: Vec<u64> = self.wm.records.iter().filter(|r| r.pip.is_some() && r.mapped).map(|r| r.id).collect();
        for id in ids {
            if let Some(rect) = self.pip_rect(id) {
                self.move_window(id, rect.loc);
            }
        }
    }

    pub fn load_pip(&mut self, runtime: &tokio::runtime::Handle) {
        use isle_state::{Loaded, StateDir};
        let dir = StateDir::new(StateDir::default_dir());
        let (pip, loaded) = dir.load::<isle_state::domains::Pip>();
        if !matches!(loaded, Loaded::Read | Loaded::Missing) {
            tracing::warn!(?loaded, "picture-in-picture places");
        }
        self.pip = pip;
        self.pip_saver = Some(crate::state_writer::Saver::spawn(runtime, dir));
    }
}

impl State {
    /// Before its first configure: a window recognised now is marked, on every desktop.
    pub fn plan_pip(&mut self, id: u64) -> bool {
        if !self.isle.is_pip_window(id) {
            return false;
        }
        let Some(output) = self.isle.opening_output(id) else {
            return false;
        };
        let spot = self.isle.pip_spot_for(id, &output);
        let record = self.isle.wm.get_mut(id).unwrap();
        record.pip = Some(spot);
        record.desktop = 0;
        tracing::info!(id, ?spot, "picture in picture");
        true
    }

    /// At map, or when a mapped window's title or tag first marks it: its place in its
    /// corner, and the size it is asked for.
    pub fn map_pip(&mut self, id: u64) -> Option<Point<i32, Logical>> {
        if self.isle.wm.get(id)?.pip.is_none() && !self.plan_pip(id) {
            return None;
        }
        let rect = self.isle.pip_rect(id)?;
        self.ask_pip_size(id);
        Some(rect.loc)
    }

    /// Asks `id` for its screen's remembered width at its own aspect, within the limits.
    fn ask_pip_size(&mut self, id: u64) {
        let Some(output) = self.isle.output_of(id) else {
            return;
        };
        let Some(record) = self.isle.wm.get(id) else {
            return;
        };
        let size = record.window.geometry().size;
        if size.w <= 0 || size.h <= 0 {
            return;
        }
        let limits = self.isle.pip_limits(&output);
        let width = self
            .isle
            .pip_saved(&output)
            .map_or(limits.default_width, |(_, s)| s.w as f64);
        let wanted = limits.sized(size.w as f64 / size.h as f64, width);
        if wanted != size {
            record.configure_size(wanted);
        }
    }

    /// A mapped window whose title or tag now marks it moves once into its corner.
    pub fn pip_recheck(&mut self, id: u64) {
        let Some(record) = self.isle.wm.get(id) else {
            return;
        };
        if !record.mapped || record.pip.is_some() || !self.isle.is_pip_window(id) {
            return;
        }
        if matches!(record.mode, super::Mode::FullScreen { .. }) {
            return;
        }
        let was_focused = self.focused_window() == Some(id);
        self.float(id);
        let Some(at) = self.map_pip(id) else {
            return;
        };
        self.isle.move_window(id, at);
        self.isle.sync_space();
        self.animate_arriving(id, None);
        if was_focused {
            self.focus_next();
        }
    }

    /// Moves `id` to `spot` on the screen it is on, gliding from where it is drawn now at
    /// `velocity` points per second, and remembers it there.
    pub fn pip_to(&mut self, id: u64, spot: Spot, velocity: Point<f64, Logical>) {
        let Some(from) = self.isle.frame(id) else {
            return;
        };
        self.isle.wm.get_mut(id).unwrap().pip = Some(spot);
        let Some(to) = self.isle.pip_rect(id) else {
            return;
        };
        self.isle.move_window(id, to.loc);
        self.glide(id, from.loc - to.loc, velocity);
        self.isle.save_pip(id);
    }

    /// A drag of `id` released at `velocity`: to the corner it settles in, or, with `free`,
    /// kept where it was dropped.
    pub fn pip_dropped(&mut self, id: u64, velocity: Point<f64, Logical>, free: bool) {
        self.isle.set_zone_preview(id, None);
        let (Some(frame), Some(output)) = (self.isle.frame(id), self.isle.output_of(id)) else {
            return;
        };
        let area = self.isle.pip_area(&output);
        if free {
            self.isle.wm.get_mut(id).unwrap().pip = Some(Spot::Free(frame.loc - area.loc));
            self.isle.save_pip(id);
            return;
        }
        let flick = self.isle.shell.theme().tokens.motion_flick_speed as f64;
        let corner = settle(area, centre(frame), velocity, flick);
        self.pip_to(id, Spot::Corner(corner), velocity);
    }

    /// The size a resize from `edges` makes of `initial` when the pointer asks for `asked`:
    /// its aspect kept, within the limits.
    pub fn pip_resized(
        &self,
        id: u64,
        initial: Size<i32, Logical>,
        asked: Size<i32, Logical>,
        horizontal: bool,
        vertical: bool,
    ) -> Option<Size<i32, Logical>> {
        self.isle.wm.get(id)?.pip?;
        let output = self.isle.output_of(id)?;
        let aspect = initial.w as f64 / initial.h.max(1) as f64;
        let by_height = asked.h as f64 * aspect;
        let width = match (horizontal, vertical) {
            (true, true) => (asked.w as f64).max(by_height),
            (true, false) => asked.w as f64,
            _ => by_height,
        };
        Some(self.isle.pip_limits(&output).sized(aspect, width))
    }

    /// A resize from a leading or top edge put `id` at `loc`: a free one's spot follows, a
    /// corner keeps its corner.
    pub fn pip_resized_to(&mut self, id: u64, loc: Point<i32, Logical>) {
        let Some(Spot::Free(_)) = self.isle.wm.get(id).and_then(|r| r.pip) else {
            return;
        };
        let Some(output) = self.isle.output_of(id) else {
            return;
        };
        let area = self.isle.pip_area(&output);
        self.isle.wm.get_mut(id).unwrap().pip = Some(Spot::Free(loc - area.loc));
    }

    /// Grows (`step` above 0) or shrinks `id` by `step` points of width, its aspect and spot
    /// kept.
    pub fn pip_step_size(&mut self, id: u64, step: i32) {
        let (Some(record), Some(output)) = (self.isle.wm.get(id), self.isle.output_of(id)) else {
            return;
        };
        let size = record.window.geometry().size;
        let aspect = size.w as f64 / size.h.max(1) as f64;
        let wanted = self.isle.pip_limits(&output).sized(aspect, (size.w + step) as f64);
        record.configure_size(wanted);
    }

    /// A commit of a new size keeps the window at its spot, its corner fixed.
    pub fn pip_committed(&mut self, surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface) {
        let Some(id) = self.isle.wm.for_surface(surface).filter(|r| r.pip.is_some() && r.mapped).map(|r| r.id) else {
            return;
        };
        // A video commits every frame; while it is dragged the pointer places it.
        let moving = self.isle.seat.get_pointer().and_then(|p| {
            p.with_grab(|_, grab| {
                grab.as_any()
                    .downcast_ref::<crate::grabs::MoveGrab>()
                    .is_some_and(|g| crate::wm::window_id(&g.window) == id)
            })
        });
        if moving == Some(true) {
            return;
        }
        let Some(rect) = self.isle.pip_rect(id) else {
            return;
        };
        if self.isle.space.element_location(&self.isle.wm.get(id).unwrap().window) != Some(rect.loc) {
            self.isle.move_window(id, rect.loc);
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rectangle::new((0, 32).into(), (1920, 1048).into())
    }

    fn limits() -> Limits {
        Limits { default_width: 480.0, min_width: 240.0, max_width: 1920.0 * 0.33, max_height: 1048.0 / 2.0 }
    }

    #[test]
    fn a_corner_is_inset_from_the_work_area() {
        let size = (480, 270).into();
        assert_eq!(rect_at(area(), size, Spot::Corner(Corner::BottomRight), 16).loc, (1424, 794).into());
        assert_eq!(rect_at(area(), size, Spot::Corner(Corner::TopLeft), 16).loc, (16, 48).into());
        let free = rect_at(area(), size, Spot::Free((5000, 10).into()), 16);
        assert_eq!(free.loc, (1440, 42).into(), "a free place stays on the screen");
    }

    #[test]
    fn sizes_keep_their_aspect_between_floor_and_ceiling() {
        let l = limits();
        assert_eq!(l.sized(16.0 / 9.0, 480.0), (480, 270).into());
        assert_eq!(l.sized(16.0 / 9.0, 100.0), (240, 135).into());
        assert_eq!(l.sized(16.0 / 9.0, 4000.0), (634, 357).into());
        // A tall video stops at half the area's height.
        assert_eq!(l.sized(9.0 / 16.0, 480.0), (295, 524).into());
        assert_eq!(l.fit((1280, 720).into()), (634, 357).into());
    }

    #[test]
    fn a_new_window_takes_the_last_corner_or_the_next_free_bottom_first() {
        assert_eq!(next_corner(Corner::TopLeft, &[]), Corner::TopLeft);
        assert_eq!(next_corner(Corner::BottomRight, &[Corner::BottomRight]), Corner::BottomLeft);
        assert_eq!(next_corner(Corner::TopLeft, &[Corner::TopLeft, Corner::BottomRight]), Corner::BottomLeft);
        assert_eq!(next_corner(Corner::TopRight, &Corner::ORDER), Corner::TopRight);
    }

    #[test]
    fn a_release_settles_in_the_nearest_corner_or_the_one_thrown_toward() {
        let at = Point::from((1500.0, 900.0));
        assert_eq!(settle(area(), at, (0.0, 0.0).into(), 600.0), Corner::BottomRight);
        assert_eq!(settle(area(), at, (-500.0, 0.0).into(), 600.0), Corner::BottomRight, "too slow to be a throw");
        assert_eq!(settle(area(), at, (-2000.0, -1500.0).into(), 600.0), Corner::TopLeft);
    }

    #[test]
    fn titles_and_the_tag_mark_a_window() {
        assert!(recognised("Picture in picture", None));
        assert!(recognised("Picture-in-Picture", None));
        assert!(recognised("Picture-in-picture", None));
        assert!(recognised("", Some("picture-in-picture")));
        assert!(!recognised("Picture in picture - YouTube", None));
    }
}
