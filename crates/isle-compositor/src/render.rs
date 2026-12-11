//! What an output shows, collected front to back through a push closure.

use smithay::{
    backend::renderer::{
        element::{
            AsRenderElements, Kind,
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
        },
        gles::GlesRenderer,
    },
    desktop::{LayerMap, layer_map_for_output},
    input::pointer::{CursorImageAttributes, CursorImageStatus},
    output::Output,
    render_elements,
    utils::{Logical, Point, Rectangle, Scale},
    wayland::{compositor::with_states, shell::wlr_layer::Layer},
};
use std::sync::Mutex;

use crate::state::Isle;

/// Where in the stack front to back a collection starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Cursor,
    /// The on-screen keyboard, over prompts and their scrim.
    Keyboard,
    Prompt,
    Scrim,
    ShellOverlay,
    LayerOverlay,
    ShellTop,
    /// Mission Control's scene, in place of the windows: its front surface, the tiles, its
    /// back surface, the veil.
    MissionFront,
    MissionTiles,
    MissionBack,
    MissionVeil,
    Windows,
}

render_elements! {
    pub IsleElement<=GlesRenderer>;
    Surface = WaylandSurfaceRenderElement<GlesRenderer>,
    Memory = MemoryRenderBufferRenderElement<GlesRenderer>,
    Solid = smithay::backend::renderer::element::solid::SolidColorRenderElement,
    Window = crate::wm::draw::Placed,
    Shell = isle_shell::ShellElement,
    Wallpaper = crate::wallpaper::WallpaperElement,
    Texture = smithay::backend::renderer::element::texture::TextureRenderElement<smithay::backend::renderer::gles::GlesTexture>,
}

impl IsleElement {
    /// What kind of thing the element draws, for the Test interface: `client` for any
    /// client's surface.
    #[cfg(feature = "test-hooks")]
    pub fn kind_name(&self) -> &'static str {
        match self {
            IsleElement::Surface(_) | IsleElement::Window(_) => "client",
            IsleElement::Memory(_) => "cursor",
            IsleElement::Solid(_) => "solid",
            IsleElement::Shell(_) => "shell",
            IsleElement::Wallpaper(_) => "wallpaper",
            IsleElement::Texture(_) => "frozen",
            _ => "other",
        }
    }
}

/// Shell surfaces a picture of the screen never holds: the capture tool's own.
pub const CAPTURE_SURFACES: &[&str] = &[
    "capture-readout",
    "capture-camera",
    "capture-toolbar",
    "capture-loupe",
    "capture-thumbnail",
    "share-picker",
];

/// A themed cursor image the backend draws itself, with its hotspot.
#[derive(Clone, Copy)]
pub struct NamedCursor<'a> {
    pub buffer: &'a MemoryRenderBuffer,
    pub hotspot: Point<i32, Logical>,
    /// At a fractional scale: the image's logical size, and all of its pixels.
    pub size: Option<smithay::utils::Size<i32, Logical>>,
    pub src: Option<Rectangle<f64, Logical>>,
}

impl NamedCursor<'_> {
    /// The cursor drawn with its hotspot at `at`, logical and relative to the output; on
    /// whole pixels, so it covers exactly its buffer and the cursor plane can take it.
    pub fn element(
        &self,
        renderer: &mut GlesRenderer,
        at: Point<f64, Logical>,
        scale: Scale<f64>,
    ) -> Option<MemoryRenderBufferRenderElement<GlesRenderer>> {
        let location = (at - self.hotspot.to_f64()).to_physical(scale).to_i32_round::<i32>().to_f64();
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            location,
            self.buffer,
            None,
            self.src,
            self.size,
            Kind::Cursor,
        )
        .ok()
    }
}

impl Isle {
    /// `cursor` is the themed image for a named cursor, when the backend draws one.
    /// Front to back: the cursor, shell overlays, layer-shell overlay and top, shell surfaces
    /// over windows, windows, layer-shell bottom and background, the shell's background, the
    /// wallpaper.
    pub fn render_elements(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        cursor: Option<NamedCursor<'_>>,
        push: &mut dyn FnMut(IsleElement),
    ) {
        #[cfg(feature = "test-hooks")]
        let mut kinds = Vec::new();
        #[cfg(feature = "test-hooks")]
        let push = &mut |e: IsleElement| {
            kinds.push(e.kind_name());
            push(e)
        };
        if self.freeze_elements(renderer, output, cursor, push) {
            #[cfg(feature = "test-hooks")]
            self.lock.frame_kinds.borrow_mut().insert(output.name(), kinds);
            return;
        }
        self.dim_elements(output, push);
        if self.lock.locked {
            self.render_locked(output, renderer, cursor, true, push);
        } else {
            self.render_elements_from(renderer, output, cursor, Stage::Cursor, &[], None, true, push);
        }
        #[cfg(feature = "test-hooks")]
        self.lock.frame_kinds.borrow_mut().insert(output.name(), kinds);
    }

    /// What lies behind shell surfaces of `layer`, front to back, for their glass.
    pub fn render_elements_below(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        layer: isle_shell::Layer,
        push: &mut dyn FnMut(IsleElement),
    ) {
        if self.lock.locked {
            self.render_locked(output, renderer, None, false, push);
            return;
        }
        let from = match layer {
            isle_shell::Layer::Overlay | isle_shell::Layer::Lock => Stage::LayerOverlay,
            isle_shell::Layer::Keyboard => Stage::Prompt,
            isle_shell::Layer::Prompt => Stage::Scrim,
            isle_shell::Layer::Top => Stage::Windows,
            isle_shell::Layer::Background => return,
        };
        self.render_elements_from(renderer, output, None, from, &[], None, true, push);
    }

    /// What lies behind the glass of surface `name` in `layer`: Mission Control's surfaces
    /// see its own scene behind them.
    pub fn render_elements_below_surface(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        layer: isle_shell::Layer,
        name: &str,
        push: &mut dyn FnMut(IsleElement),
    ) {
        let from = match name {
            "mission-front" if !self.lock.locked => Stage::MissionTiles,
            "mission-back" if !self.lock.locked => Stage::MissionVeil,
            _ => return self.render_elements_below(renderer, output, layer, push),
        };
        self.render_elements_from(renderer, output, None, from, &[], None, true, push);
    }

    /// What lies behind window `id`, front to back, for its backdrop.
    pub fn render_elements_below_window(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        id: u64,
        push: &mut dyn FnMut(IsleElement),
    ) {
        self.render_elements_from(renderer, output, None, Stage::Windows, &[], Some(id), true, push);
    }

    /// What a picture of `output` holds, front to back: what it shows but the idle dim and
    /// the capture tool, with the pointer only when `cursor` is given. A locked screen
    /// gives the lock.
    pub fn capture_elements(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        cursor: Option<NamedCursor<'_>>,
        pointer: bool,
        push: &mut dyn FnMut(IsleElement),
    ) {
        let cursor = cursor.filter(|_| pointer);
        // A picture is SDR: HDR windows are tone-mapped into SDR's white (P22 choice 20).
        let _capturing = crate::colour::Capturing::start(&self.capturing);
        if self.lock.locked {
            self.render_locked(output, renderer, cursor, true, push);
        } else {
            let from = if pointer { Stage::Cursor } else { Stage::Keyboard };
            self.render_elements_from(renderer, output, cursor, from, CAPTURE_SURFACES, None, true, push);
        }
    }

    fn render_elements_from(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        cursor: Option<NamedCursor<'_>>,
        from: Stage,
        leave: &[&str],
        under: Option<u64>,
        with_lower: bool,
        push: &mut dyn FnMut(IsleElement),
    ) {
        let Some(geometry) = self.space.output_geometry(output) else {
            return;
        };
        let _target = self.colour_target_for(output);
        let scale = Scale::from(output.current_scale().fractional_scale());
        let pointer = self
            .seat
            .get_pointer()
            .map(|p| p.current_location())
            .filter(|p| geometry.to_f64().contains(*p));

        match (&self.cursor_status, pointer.filter(|_| from <= Stage::Cursor)) {
            (CursorImageStatus::Surface(surface), Some(at)) => {
                let hotspot = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .map(|a| a.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                let location = at - geometry.loc.to_f64() - hotspot.to_f64();
                for element in render_elements_from_surface_tree(
                    renderer,
                    surface,
                    location.to_physical(scale).to_i32_round(),
                    scale,
                    1.0,
                    Kind::Cursor,
                ) {
                    push(IsleElement::Surface(element));
                }
            }
            (CursorImageStatus::Named(_), Some(at)) => {
                if let Some(cursor) = cursor
                    && let Some(element) = cursor.element(renderer, at - geometry.loc.to_f64(), scale)
                {
                    push(IsleElement::Memory(element));
                }
            }
            _ => {}
        }
        // The drag's icon, under the cursor and over every surface.
        if let (Some(icon), Some(at)) = (&self.dnd_icon, pointer.filter(|_| from <= Stage::Cursor)) {
            let location = at - geometry.loc.to_f64() + self.dnd_icon_offset.to_f64();
            for element in render_elements_from_surface_tree(
                renderer,
                icon,
                location.to_physical(scale).to_i32_round(),
                scale,
                1.0,
                Kind::Unspecified,
            ) {
                push(IsleElement::Surface(element));
            }
        }
        if let Some(back) = self.dnd_return.as_ref().filter(|_| from <= Stage::Cursor) {
            let (at, alpha) = back.at();
            let location = (at - geometry.loc.to_f64() + back.offset.to_f64()).to_physical(scale).to_i32_round::<i32>().to_f64();
            if let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                location,
                &back.buffer,
                Some(alpha),
                None,
                None,
                Kind::Unspecified,
            ) {
                push(IsleElement::Memory(element));
            }
        }

        let shell = |layer, push: &mut dyn FnMut(IsleElement)| {
            self.shell
                .elements_without(output, layer, leave, &mut |e| push(IsleElement::Shell(e)))
        };
        if from <= Stage::Keyboard {
            shell(isle_shell::Layer::Keyboard, push);
        }
        // A prompt and the island over its scrim, the scrim over the rest.
        let prompting = self.scrimmed();
        if from <= Stage::Prompt && prompting {
            shell(isle_shell::Layer::Prompt, push);
            self.shell
                .elements_of(output, "island", &mut |e| push(IsleElement::Shell(e)));
        }
        if from <= Stage::Scrim && prompting {
            self.scrim_elements(output, push);
        }
        // The dashboard covers its screen as the lock does: the island and its own surface
        // over its backdrop, and once that is opaque, nothing under it.
        let dashboard = self.dashboard_backdrop(output).filter(|_| under.is_none());
        if let Some(alpha) = dashboard {
            if from <= Stage::ShellOverlay {
                if !prompting {
                    self.shell
                        .elements_of(output, "island", &mut |e| push(IsleElement::Shell(e)));
                }
                if !leave.contains(&"dashboard") {
                    let pieces: &[isle_shell::Piece] = if !self.dashboard.flowing.is_empty() {
                        &self.dashboard.flowing
                    } else if self.shell.is_moving("dashboard") {
                        &self.dashboard.pieces
                    } else {
                        &[]
                    };
                    self.shell
                        .pieces_of(output, "dashboard", pieces, &mut |e| push(IsleElement::Shell(e)));
                    self.shell
                        .pieces_of(output, "dashboard-plates", pieces, &mut |e| push(IsleElement::Shell(e)));
                    self.shell
                        .elements_of(output, "dashboard-cells", &mut |e| push(IsleElement::Shell(e)));
                }
            }
            if from <= Stage::LayerOverlay {
                self.dashboard_backdrop_elements(output, alpha, push);
            }
            if alpha >= 1.0 {
                return;
            }
        }
        // A tray item's own menu over Control Centre, which asked for it.
        if from <= Stage::ShellOverlay
            && under.is_none()
            && let Some(popup) = self.tray_popup.as_ref().and_then(|p| p.window.as_ref())
        {
            self.x11_elements(renderer, popup, geometry, scale, push);
        }
        // Windows floating over a shell surface, as Quick Look over Spotlight, above it.
        let over_shell = self.floats_over_shell();
        if from <= Stage::ShellOverlay && under.is_none() {
            for &id in over_shell.iter().rev() {
                let Some(frame) = self.frame(id).filter(|f| f.overlaps(geometry)) else {
                    continue;
                };
                let motion = self.wm.get(id).and_then(|r| r.motion);
                let (mut to, alpha) = match motion {
                    Some(motion) => (motion.apply(frame), motion.opacity()),
                    None => (frame.to_f64(), 1.0),
                };
                to.loc -= geometry.loc.to_f64();
                let from_rect = Rectangle::new(frame.loc - geometry.loc, frame.size);
                let scale_x = scale.x;
                self.window_pieces(renderer, id, geometry.loc, scale_x, true, alpha, &mut |p| {
                    push(IsleElement::Window(crate::wm::draw::place(p, from_rect, to, scale_x)))
                });
            }
        }
        if from <= Stage::ShellOverlay {
            if prompting || dashboard.is_some() {
                let mut without = vec!["island", "dashboard", "dashboard-plates", "dashboard-cells"];
                without.extend_from_slice(leave);
                self.shell.elements_without(
                    output,
                    isle_shell::Layer::Overlay,
                    &without,
                    &mut |e| push(IsleElement::Shell(e)),
                );
            } else {
                shell(isle_shell::Layer::Overlay, push);
            }
        }
        // The capture toolbar's drawing over the live screen, under its bar and never in a
        // picture of it.
        if from <= Stage::ShellOverlay && leave.is_empty() {
            self.toolbar_elements(renderer, output, push);
        }
        let layers = layer_map_for_output(output);
        if from <= Stage::LayerOverlay {
            push_layers(&layers, Layer::Overlay, renderer, scale, push);
            push_layers(&layers, Layer::Top, renderer, scale, push);
        }
        let mission = self.mission_on(output) && under.is_none();
        if from <= Stage::ShellTop {
            if mission {
                let mut without = vec!["mission-back", "mission-front"];
                without.extend_from_slice(leave);
                self.shell.elements_without(output, isle_shell::Layer::Top, &without, &mut |e| {
                    push(IsleElement::Shell(e))
                });
            } else {
                shell(isle_shell::Layer::Top, push);
            }
        }
        if mission {
            if from <= Stage::MissionFront {
                self.shell
                    .elements_of(output, "mission-front", &mut |e| push(IsleElement::Shell(e)));
            }
            if from <= Stage::MissionTiles {
                self.mission_tiles(renderer, output, push);
            }
            if from <= Stage::MissionBack {
                self.shell
                    .elements_of(output, "mission-back", &mut |e| push(IsleElement::Shell(e)));
            }
            if from <= Stage::MissionVeil {
                self.mission_veil(output, push);
            }
        }
        drop(layers);
        if !with_lower {
            return;
        }
        let shared = (leave.is_empty() && under.is_none())
            .then(|| self.frame_lower.borrow_mut().take_if(|(name, _)| *name == output.name()))
            .flatten();
        match shared {
            Some((_, lower)) => lower.into_iter().for_each(push),
            None => self.lower_elements(renderer, output, geometry, scale, leave, under, mission, push),
        }
    }

    /// What lies behind shell surfaces of `layer` down to the windows, for glass whose
    /// windows and below are [`Isle::lower_elements_of`]; false for a layer this cannot serve.
    pub fn upper_elements_below(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        layer: isle_shell::Layer,
        push: &mut dyn FnMut(IsleElement),
    ) -> bool {
        let from = match layer {
            isle_shell::Layer::Overlay => Stage::LayerOverlay,
            isle_shell::Layer::Keyboard => Stage::Prompt,
            isle_shell::Layer::Prompt => Stage::Scrim,
            isle_shell::Layer::Top => Stage::Windows,
            isle_shell::Layer::Lock | isle_shell::Layer::Background => return false,
        };
        self.render_elements_from(renderer, output, None, from, &[], None, false, push);
        true
    }

    /// `output`'s colour target while building its elements, SDR's for a picture. Pieces keep
    /// the conversion they were made with, so window pieces made anywhere else, for previews
    /// and window captures, see SDR.
    fn colour_target_for(&self, output: &Output) -> crate::colour::TargetFor<'_> {
        let target = if self.capturing.get() {
            crate::colour::Target::SDR
        } else {
            crate::colour::Target::of(output)
        };
        crate::colour::TargetFor::set(&self.colour_target, target)
    }

    /// The windows and what lies under them, built once for the frame and the glass over
    /// them: [`Isle::frame_lower`] keeps it until the frame takes it.
    pub fn lower_elements_of(&self, renderer: &mut GlesRenderer, output: &Output) -> Vec<IsleElement> {
        let mut lower = Vec::new();
        let Some(geometry) = self.space.output_geometry(output) else {
            return lower;
        };
        let _target = self.colour_target_for(output);
        let scale = Scale::from(output.current_scale().fractional_scale());
        let mission = self.mission_on(output);
        self.lower_elements(renderer, output, geometry, scale, &[], None, mission, &mut |e| lower.push(e));
        lower
    }

    /// The windows, unless Mission Control shows in their place, then the bottom and
    /// background layers, the shell's background and the wallpaper.
    #[allow(clippy::too_many_arguments)]
    fn lower_elements(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        geometry: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        leave: &[&str],
        under: Option<u64>,
        mission: bool,
        push: &mut dyn FnMut(IsleElement),
    ) {
        self.perf.element_builds.set(self.perf.element_builds.get() + 1);
        if !mission {
            self.render_windows(renderer, output, geometry, scale, leave, under, push);
        }
        let layers = layer_map_for_output(output);
        push_layers(&layers, Layer::Bottom, renderer, scale, push);
        push_layers(&layers, Layer::Background, renderer, scale, push);
        drop(layers);
        self.shell
            .elements_without(output, isle_shell::Layer::Background, leave, &mut |e| push(IsleElement::Shell(e)));
        self.wallpaper_elements(output, &mut |e| push(IsleElement::Wallpaper(e)));
    }

    /// An unmanaged X11 window at the place it asks for.
    fn x11_elements(
        &self,
        renderer: &mut GlesRenderer,
        x11: &smithay::xwayland::X11Surface,
        geometry: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        push: &mut dyn FnMut(IsleElement),
    ) {
        let Some(surface) = x11.wl_surface() else {
            return;
        };
        let at = (x11.last_configure().loc - geometry.loc).to_physical_precise_round(scale);
        for element in
            render_elements_from_surface_tree(renderer, &surface, at, scale, 1.0, Kind::Unspecified)
        {
            push(IsleElement::Surface(element));
        }
    }

    /// The windows at their places, with what is drawn among them: unmanaged X11 windows
    /// over them, snapshots of windows going, sheets, backdrops, morphs and the zone preview.
    #[allow(clippy::too_many_arguments)]
    fn render_windows(
        &self,
        renderer: &mut GlesRenderer,
        output: &Output,
        geometry: Rectangle<i32, Logical>,
        scale: Scale<f64>,
        leave: &[&str],
        under: Option<u64>,
        push: &mut dyn FnMut(IsleElement),
    ) {
        let over_shell = self.floats_over_shell();
        if under.is_none() {
            self.divider_elements(output, push);
        }
        // X11 windows left alone, front last, at the place they ask for, over windows; a tray
        // item's menu is drawn over the shell instead.
        let popup = self.tray_popup.as_ref().and_then(|p| p.window.as_ref());
        for window in self.unmanaged.iter().rev().filter(|_| under.is_none()) {
            if let Some(x11) = window.x11_surface()
                && Some(x11) != popup
            {
                self.x11_elements(renderer, x11, geometry, scale, push);
            }
        }
        let preview = self.zone_preview.as_ref().filter(|p| &p.output == output);
        let output_scale = scale.x;
        for leaving in self.leaving.iter().filter(|l| &l.output == output && under.is_none()) {
            let snapshot = &leaving.snapshot;
            let from = Rectangle::new(snapshot.frame.loc - geometry.loc, snapshot.frame.size);
            let mut to = leaving.motion.apply(snapshot.frame);
            to.loc -= geometry.loc.to_f64();
            push(IsleElement::Window(crate::wm::draw::place(
                snapshot_piece(renderer, snapshot, geometry.loc, output_scale, leaving.motion.opacity()),
                from,
                to,
                output_scale,
            )));
        }
        // Under a window, only what is below it.
        let mut hidden = under.is_some();
        let backdrops = if under.is_none() { self.window_backdrops(output) } else { Vec::new() };
        for window in self.space.elements_for_output(output).rev() {
            let id = crate::wm::window_id(window);
            if hidden {
                hidden = under != Some(id);
                continue;
            }
            if over_shell.contains(&id) {
                continue;
            }
            let Some(frame) = self.frame(id) else {
                continue;
            };
            let record = self.wm.get(id);
            let motion = record.and_then(|r| r.motion);
            let morph = record.and_then(|r| r.morph.as_ref());
            let (mut to, alpha) = match (morph, motion) {
                (Some(morph), _) => (morph.frame(frame), morph.crossfade.value() as f32),
                (None, Some(motion)) => (motion.apply(frame), motion.opacity()),
                (None, None) => (frame.to_f64(), 1.0),
            };
            to.loc -= geometry.loc.to_f64();
            let from = Rectangle::new(frame.loc - geometry.loc, frame.size);
            let mut pieces = Vec::new();
            // The share sheet is the capture tool's own: drawn here, so a capture leaves it.
            if !leave.contains(&"share-picker")
                && let Some(sheet) =
                    self.sheet_element(id, frame.loc - geometry.loc, output_scale, alpha)
            {
                pieces.push(crate::wm::draw::WindowPiece::Bar(sheet));
            }
            self.window_pieces(renderer, id, geometry.loc, output_scale, true, alpha, &mut |p| {
                pieces.push(p)
            });
            for piece in pieces {
                push(IsleElement::Window(crate::wm::draw::place(piece, from, to, output_scale)));
            }
            if let Some((_, rect)) = backdrops.iter().find(|(b, _)| *b == id)
                && let Some(glass) = self.shell.backdrop_element(
                    id,
                    *rect,
                    output_scale,
                    self.shell.theme().tokens.radius_window,
                )
            {
                push(IsleElement::Shell(glass));
            }
            if let Some(morph) = morph {
                let snapshot = &morph.snapshot;
                let held = Rectangle::new(snapshot.frame.loc - geometry.loc, snapshot.frame.size);
                let fade = 1.0 - morph.crossfade.value() as f32;
                push(IsleElement::Window(crate::wm::draw::place(
                    snapshot_piece(renderer, snapshot, geometry.loc, output_scale, fade),
                    held,
                    to,
                    output_scale,
                )));
            }
            if let Some(preview) = preview.filter(|p| p.under == crate::wm::window_id(window)) {
                let at = (preview.rect.loc - geometry.loc).to_physical_precise_round(scale);
                push(IsleElement::Solid(
                    smithay::backend::renderer::element::solid::SolidColorRenderElement::from_buffer(
                        &preview.buffer,
                        at,
                        scale,
                        1.0,
                        Kind::Unspecified,
                    ),
                ));
            }
        }

    }
}

fn push_layers(
    layers: &LayerMap,
    kind: Layer,
    renderer: &mut GlesRenderer,
    scale: Scale<f64>,
    push: &mut dyn FnMut(IsleElement),
) {
    for layer in layers.layers_on(kind).rev() {
        let Some(at) = layers.layer_geometry(layer) else {
            continue;
        };
        for element in AsRenderElements::<GlesRenderer>::render_elements::<WaylandSurfaceRenderElement<GlesRenderer>>(
            layer,
            renderer,
            at.loc.to_physical_precise_round(scale),
            scale,
            1.0,
        ) {
            push(IsleElement::Surface(element));
        }
    }
}

/// A window's last frame as a piece, at its frame relative to `origin`.
fn snapshot_piece(
    renderer: &mut GlesRenderer,
    snapshot: &crate::wm::motion::Snapshot,
    origin: Point<i32, Logical>,
    scale: f64,
    alpha: f32,
) -> crate::wm::draw::WindowPiece {
    let _ = renderer;
    let at = (snapshot.frame.loc - origin).to_f64().to_physical(scale);
    crate::wm::draw::WindowPiece::Snapshot(
        smithay::backend::renderer::element::texture::TextureRenderElement::from_texture_buffer(
            at,
            &snapshot.buffer,
            Some(alpha),
            None,
            Some(snapshot.frame.size),
            Kind::Unspecified,
        ),
    )
}
