//! Isle on the hardware: a logind seat through libseat, DRM/KMS outputs, libinput.
//! One GPU renders and its connectors are driven; another GPU's are not yet (P14).

use std::{collections::HashMap, path::Path, time::Duration};

use smithay::{
    backend::{
        allocator::{
            Fourcc,
            dmabuf::Dmabuf,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            DrmDevice, DrmDeviceFd, DrmEvent, DrmEventMetadata, DrmEventTime, DrmNode, NodeType,
            VrrSupport,
            compositor::{FrameFlags, PrimaryPlaneElement},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::{EGLContext, EGLDisplay},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            ImportDma, ImportMemWl, PresentationMode,
            element::{Element, Id, Kind, RenderElementStates, utils::select_dmabuf_feedback},
            gles::GlesRenderer,
        },
        session::{Event as SessionEvent, Session, libseat::LibSeatSession},
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    input::pointer::CursorImageStatus,
    output::{Mode, Output, PhysicalProperties, Scale},
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        drm::{
            Device as _,
            control::{ModeTypeFlags, connector, crtc},
        },
        input::{self as libinput, DeviceCapability, Libinput},
        rustix::fs::OFlags,
        wayland_server::backend::GlobalId,
    },
    desktop::{layer_map_for_output, utils::surface_primary_scanout_output},
    utils::{DeviceFd, Transform},
    wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder},
};
use smithay_drm_extras::{
    display_info,
    drm_scanner::{DrmScanEvent, DrmScanner},
};
use tracing::{error, info, warn};

use super::{Backend, CLEAR, Rendered};
use crate::{
    cursor::Cursors,
    present::{self, Planes, Presented},
    render::{IsleElement, NamedCursor},
    state::{Isle, State},
};

const COLOUR_FORMATS: &[Fourcc] = &[Fourcc::Argb8888, Fourcc::Xrgb8888];
/// How often connectors are probed while no output is lit (`compositor.md`, Outputs 5).
const REPROBE: Duration = Duration::from_secs(3);

type Manager = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    (),
    DrmDeviceFd,
>;
type Surface =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;

/// A connected display for `Displays1.List`: identity, name, modes, size in mm, the EDID's
/// refresh range, and its HDR10 peak in cd/m² or 0.
pub type ConnectedDisplay = (String, String, Vec<isle_ipc::DisplayMode>, (u32, u32), (u32, u32), f64);

/// Which device and CRTC an output is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OutputId {
    device: DrmNode,
    crtc: crtc::Handle,
}

struct Lit {
    output: Output,
    global: GlobalId,
    surface: Surface,
    /// Lit again after being off: its first frame is composited, never scanned out
    /// directly, which some NVIDIA cards fault on waking into.
    woken: bool,
    feedback: Option<Feedback>,
    vrr: present::VrrCapability,
    gamma: Option<super::gamma::Gamma>,
    /// The client buffers the frame waiting for its vblank was drawn from. A buffer's
    /// explicit-sync release is signalled when it is dropped, so these are held until the
    /// frame is on screen and the GPU has finished reading them.
    in_flight: Vec<smithay::backend::renderer::utils::Buffer>,
    /// How long a pointer-only frame may wait under VRR.
    pointer_hold: Duration,
    /// The commit of the full-screen window last drawn, and when a new one was.
    front_commit: Option<smithay::backend::renderer::utils::CommitCounter>,
    front_drawn_at: Option<Duration>,
    /// The VRR state the connector refused, not asked for again until wanted otherwise.
    vrr_refused: Option<bool>,
    /// An HDR screen's intermediate, made at its first frame.
    hdr_pass: Option<crate::hdr_pass::HdrPass>,
    colour_epoch: u64,
}

/// The dmabuf feedback for a surface on this output: what Isle renders from, and what
/// its primary plane scans out first.
struct Feedback {
    render: DmabufFeedback,
    scanout: DmabufFeedback,
}

/// A connector with a screen on it, lit or turned off by its setting.
#[derive(Clone)]
struct Connected {
    connector: connector::Handle,
    identity: String,
    name: String,
    modes: Vec<isle_ipc::DisplayMode>,
    size_mm: (u32, u32),
    hz: (u32, u32),
    /// HDR10, when both the EDID and the connector take it.
    hdr: Option<crate::hdr::HdrCaps>,
}

struct Device {
    manager: Manager,
    scanner: DrmScanner,
    lit: HashMap<crtc::Handle, Lit>,
    connected: HashMap<crtc::Handle, Connected>,
    nvidia: bool,
    _token: RegistrationToken,
}

pub struct Udev {
    pub session: LibSeatSession,
    libinput: Libinput,
    primary: DrmNode,
    render_node: DrmNode,
    renderer: Option<GlesRenderer>,
    devices: HashMap<DrmNode, Device>,
    cursors: Cursors,
    pointers: Vec<libinput::Device>,
    reprobe: Option<RegistrationToken>,
    /// The render GPU, until the session is first active and it can be opened.
    waiting: Option<(DrmNode, std::path::PathBuf)>,
    /// linux-dmabuf, served once the render GPU is open.
    dmabuf_global: Option<smithay::wayland::dmabuf::DmabufGlobal>,
    /// Night light's warmth, in kelvin.
    warmth: f64,
}

impl Udev {
    /// Opens the seat and picks the render GPU: `render-device`, else the boot GPU.
    pub fn new(
        render_device: Option<&str>,
    ) -> Result<
        (
            Self,
            smithay::backend::session::libseat::LibSeatSessionNotifier,
        ),
        Box<dyn std::error::Error>,
    > {
        let (session, notifier) = LibSeatSession::new()?;
        let seat = session.seat();
        let path = match render_device {
            Some(path) => Some(path.into()),
            None => primary_gpu(&seat)?.or_else(|| all_gpus(&seat).ok()?.into_iter().next()),
        }
        .ok_or("no GPU")?;
        let node = DrmNode::from_path(&path)?;
        let primary = node
            .node_with_type(NodeType::Primary)
            .and_then(Result::ok)
            .unwrap_or(node);
        let render_node = node
            .node_with_type(NodeType::Render)
            .and_then(Result::ok)
            .unwrap_or(node);
        info!(?path, %primary, %render_node, "render GPU");
        let libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
            session.clone().into(),
        );
        Ok((
            Self {
                session,
                libinput,
                primary,
                render_node,
                renderer: None,
                devices: HashMap::new(),
                cursors: Cursors::load(),
                pointers: Vec::new(),
                reprobe: None,
                waiting: None,
                dmabuf_global: None,
                warmth: crate::night_light::NEUTRAL,
            },
            notifier,
        ))
    }

    pub fn seat_name(&self) -> String {
        self.session.seat()
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        self.renderer.as_mut().expect("the render GPU is open")
    }

    pub fn renderer_opt(&mut self) -> Option<&mut GlesRenderer> {
        self.renderer.as_mut()
    }

    /// Whether clients are offered the GPU's buffers: linux-dmabuf is served.
    pub fn renders(&self) -> bool {
        self.dmabuf_global.is_some()
    }

    pub fn import_dmabuf(&mut self, dmabuf: &Dmabuf) -> bool {
        let imported = self
            .renderer
            .as_mut()
            .is_some_and(|r| r.import_dmabuf(dmabuf, None).is_ok());
        // The scanout exporter only takes buffers from the render node, and clients almost
        // never name the device they allocated on; one the renderer imports is taken as its.
        if imported && dmabuf.node().is_none() {
            dmabuf.set_node(self.render_node);
        }
        imported
    }

    /// The renderer with the themed image of the pointer's named cursor at `scale`.
    pub fn renderer_with_cursor(
        &mut self,
        isle: &Isle,
        scale: f64,
    ) -> Option<(&mut GlesRenderer, Option<NamedCursor<'_>>)> {
        let renderer = self.renderer.as_mut()?;
        let cursor = match &isle.cursor_status {
            CursorImageStatus::Named(icon) => self.cursors.get(*icon, scale),
            _ => None,
        };
        Some((renderer, cursor))
    }

    /// Tells each surface on `output` which formats to allocate, by where `states` put
    /// it; after the frame's primary scanout outputs are recorded.
    pub fn send_feedback(&self, isle: &Isle, output: &Output, states: &RenderElementStates) {
        let Some(id) = output.user_data().get::<OutputId>() else {
            return;
        };
        if let Some(feedback) = self
            .devices
            .get(&id.device)
            .and_then(|d| d.lit.get(&id.crtc))
            .and_then(|lit| lit.feedback.as_ref())
        {
            send_feedback(isle, output, feedback, states);
        }
    }

    pub fn render(&mut self, isle: &mut Isle, output: &Output) -> Result<Rendered, String> {
        let id = *output
            .user_data()
            .get::<OutputId>()
            .ok_or("not a DRM output")?;
        let renderer = self.renderer.as_mut().ok_or("no renderer")?;
        let lit = self
            .devices
            .get_mut(&id.device)
            .and_then(|d| d.lit.get_mut(&id.crtc))
            .ok_or("the output is gone")?;
        let scale = output.current_scale().fractional_scale();
        let cursor = match &isle.cursor_status {
            CursorImageStatus::Named(icon) => self.cursors.get(*icon, scale),
            _ => None,
        };
        let mut elements = Vec::new();
        isle.render_elements(renderer, output, cursor, &mut |e| elements.push(e));
        let setting = isle
            .settings
            .output
            .get(&Isle::output_identity(output))
            .map_or(isle_settings::schema::Vrr::Fullscreen, |c| c.vrr);
        // What is on screen decides, not focus: the switcher over a game leaves VRR on.
        let shown = isle.full_screen_shown(output);
        let want = present::wants_vrr(setting, lit.vrr, shown.is_some());
        let refused = lit.vrr_refused.filter(|r| *r == want);
        let (vrr, failed) = if lit.vrr == present::VrrCapability::OnDemand {
            lit.surface.with_compositor(|c| {
                let failed = (c.vrr_enabled() != want && refused.is_none())
                    .then(|| c.use_vrr(want).err())
                    .flatten();
                (c.vrr_enabled(), failed)
            })
        } else {
            (lit.surface.with_compositor(|c| c.vrr_enabled()), None)
        };
        if let Some(err) = failed {
            warn!(output = output.name(), want, "could not change VRR: {err:?}");
            lit.vrr_refused = Some(want);
        } else if refused.is_none() {
            lit.vrr_refused = None;
        }
        // A pointer-only frame waits to ride with the full-screen window's next frame, but
        // only while that window is drawing; an idle game's pointer moves at once.
        let now: Duration = isle.clock.now().into();
        let front_commit = shown
            .and_then(|id| isle.wm.get(id))
            .and_then(|r| r.surface())
            .map(|s| Id::from_wayland_resource(&s))
            .and_then(|id| elements.iter().find(|e| *e.id() == id))
            .map(|e| e.current_commit());
        if front_commit.is_some() && front_commit != lit.front_commit {
            lit.front_drawn_at = Some(now);
        }
        lit.front_commit = front_commit;
        let hold = {
            let mut state = crate::redraw::OutputState::of(output).borrow_mut();
            state.vrr = vrr;
            let drawing = lit.front_drawn_at.filter(|_| front_commit.is_some());
            present::hold_left(vrr, drawing, now, lit.pointer_hold)
        };
        // Any format the plane takes, not only the swapchain's: games draw in their own.
        let mut flags = if std::mem::take(&mut lit.woken) {
            FrameFlags::empty()
        } else {
            FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY
        };
        if hold.is_some() {
            flags |= FrameFlags::SKIP_CURSOR_ONLY_UPDATES;
        }
        // Under a full-screen desktop nothing shows through, and a black clear lets the
        // window's buffer be scanned out though it does not say it is opaque.
        let clear = if isle.wallpaper_covered(output) {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            CLEAR
        };
        // An async flip leaves the cursor plane alone, so with the pointer shown the frame
        // goes with vsync: its cursor on its plane and the game still scanned out.
        let hdr = crate::hdr::OutputHdr::of(output).cloned();
        // An HDR screen's frame is the pass's texture, never a client's buffer (P22 choice 16).
        let tear = hdr.is_none()
            && isle.wants_tearing(output)
            && !elements.iter().any(|e| e.kind() == Kind::Cursor);
        if tear {
            flags |= FrameFlags::ASYNC_SCANOUT_ONLY | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY;
        }
        let mode = if tear {
            PresentationMode::Async
        } else {
            PresentationMode::VSync
        };
        let cursor_drawn = if elements.iter().any(|e| e.kind() == Kind::Cursor) {
            present::Cursor::Drawn
        } else {
            present::Cursor::None
        };
        let direct = match &hdr {
            // Scanned out, a frame would skip night light's warmth, which is the pass's.
            Some(hdr) if self.warmth >= crate::night_light::NEUTRAL && hdr10_in_front(isle, output, &elements) => {
                let white = hdr.sdr_white.get();
                let cursor = match &isle.cursor_status {
                    CursorImageStatus::Named(icon) => {
                        self.cursors
                            .get_pq(*icon, scale, white, crate::colour::Target::of(output).sdr_to_2020)
                    }
                    _ => None,
                };
                let mut direct = Vec::new();
                isle.render_elements(renderer, output, cursor, &mut |e| direct.push(e));
                let tear = isle.wants_tearing(output) && !direct.iter().any(|e| e.kind() == Kind::Cursor);
                let mut flags = FrameFlags::DEFAULT | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY;
                if tear {
                    flags |= FrameFlags::ASYNC_SCANOUT_ONLY;
                }
                let mode = if tear { PresentationMode::Async } else { PresentationMode::VSync };
                let result = lit
                    .surface
                    .render_frame(renderer, &direct, clear, flags, mode)
                    .map_err(|e| format!("{e:?}"))?;
                match &result.primary_element {
                    PrimaryPlaneElement::Element(element) => {
                        let primary = scanned_out(isle, element.id());
                        let planes = Planes {
                            primary,
                            cursor: if result.cursor_element.is_some() {
                                present::Cursor::Plane
                            } else {
                                cursor_drawn
                            },
                            overlays: result.overlay_elements.len(),
                            asked_async: tear,
                        };
                        if let Some(pass) = lit.hdr_pass.as_mut() {
                            pass.invalidate();
                        }
                        Some((!result.is_empty, planes, result.states))
                    }
                    // Composited, it would be drawn without the PQ pass: the frame is drawn
                    // again through it.
                    PrimaryPlaneElement::Swapchain(_) => {
                        drop(result);
                        explain_composited(renderer, output, &direct, clear, flags);
                        lit.surface.reset_buffers();
                        None
                    }
                }
            }
            _ => None,
        };
        let (damaged, planes, states) = if let Some(direct) = direct {
            direct
        } else if let Some(hdr) = &hdr {
            if !lit.hdr_pass.as_ref().is_some_and(|p| p.fits(output)) {
                lit.hdr_pass = Some(crate::hdr_pass::HdrPass::new(renderer, output)?);
            }
            let pass = lit.hdr_pass.as_mut().expect("made above");
            let states = pass.composite(renderer, &elements, clear, isle.colour_epoch.get())?;
            let element = pass.element(crate::hdr_pass::Encode {
                sdr_white: hdr.sdr_white.get() as f32,
                peak: hdr.caps.peak as f32,
                gains: crate::night_light::gains(self.warmth).map(|g| g as f32),
                to2020: crate::colour::column_major(crate::colour::Target::of(output).sdr_to_2020),
            });
            let pass_elements = [element];
            let result = lit
                .surface
                .render_frame(renderer, &pass_elements, clear, FrameFlags::empty(), PresentationMode::VSync)
                .map_err(|e| format!("{e:?}"))?;
            let damaged = !result.is_empty;
            wait_unfenced(&result, damaged, output);
            let planes = Planes {
                primary: present::Primary::Composited,
                cursor: cursor_drawn,
                overlays: 0,
                asked_async: false,
            };
            (damaged, planes, states)
        } else {
            if std::mem::replace(&mut lit.colour_epoch, isle.colour_epoch.get()) != isle.colour_epoch.get() {
                lit.surface.reset_buffers();
            }
            let result = lit
                .surface
                .render_frame(renderer, &elements, clear, flags, mode)
                .map_err(|e| format!("{e:?}"))?;
            let damaged = !result.is_empty;
            if damaged
                && matches!(result.primary_element, PrimaryPlaneElement::Swapchain(_))
                && isle.full_screen_front(output).is_some()
            {
                explain_composited(renderer, output, &elements, clear, flags);
            }
            wait_unfenced(&result, damaged, output);
            let planes = Planes {
                primary: match &result.primary_element {
                    PrimaryPlaneElement::Swapchain(_) => present::Primary::Composited,
                    PrimaryPlaneElement::Element(element) => scanned_out(isle, element.id()),
                },
                cursor: if result.cursor_element.is_some() {
                    present::Cursor::Plane
                } else {
                    cursor_drawn
                },
                overlays: result.overlay_elements.len(),
                asked_async: tear,
            };
            (damaged, planes, result.states)
        };
        if damaged {
            lit.surface.queue_frame(()).map_err(|e| format!("{e:?}"))?;
            if !matches!(planes.primary, present::Primary::Window(_)) {
                lit.in_flight = super::sampled_buffers(isle, output, &elements);
            }
        }
        Ok(Rendered {
            damaged,
            states,
            planes,
            retry_in: hold.filter(|_| !damaged),
        })
    }
}

impl Udev {
    /// Warms every lit screen to `kelvin`, remembering it for screens lit later.
    pub fn set_warmth(&mut self, kelvin: f64) {
        self.warmth = kelvin;
        let gains = crate::night_light::gains(kelvin);
        for device in self.devices.values_mut() {
            let drm = device.manager.device();
            for (crtc, lit) in device.lit.iter_mut() {
                if let Some(gamma) = &mut lit.gamma {
                    gamma.set(drm, *crtc, &crate::night_light::ramp(gains, gamma.size()));
                }
            }
        }
    }

    /// Gives every screen its ramp from before Isle back.
    pub fn restore_gamma(&mut self) {
        for device in self.devices.values_mut() {
            let drm = device.manager.device();
            for (crtc, lit) in device.lit.iter_mut() {
                if let Some(gamma) = &mut lit.gamma {
                    gamma.restore(drm, *crtc);
                }
            }
        }
    }

    pub fn gamma_paths(&self) -> Vec<serde_json::Value> {
        self.devices
            .values()
            .flat_map(|d| d.lit.values())
            .map(|lit| {
                serde_json::json!({
                    "output": lit.output.name(),
                    "path": lit.gamma.as_ref().map_or("none", |g| g.name()),
                })
            })
            .collect()
    }

    /// Off disables the output's connector and CRTC; on waits for the next frame, which
    /// lights it with a mode set.
    pub fn set_power(&mut self, output: &Output, on: bool) {
        let Some(id) = output.user_data().get::<OutputId>().copied() else {
            return;
        };
        let Some(lit) = self
            .devices
            .get_mut(&id.device)
            .and_then(|d| d.lit.get_mut(&id.crtc))
        else {
            return;
        };
        if on {
            lit.woken = true;
        } else {
            if let Err(err) = lit.surface.with_compositor(|c| c.clear()) {
                tracing::warn!(output = output.name(), "could not turn the screen off: {err:?}");
            }
            // No vblank comes to give them back.
            lit.in_flight.clear();
        }
    }
}

/// Opens the render GPU, lights its connectors and hooks udev, the session and libinput
/// into the loop.
pub fn setup(
    state: &mut State,
    notifier: smithay::backend::session::libseat::LibSeatSessionNotifier,
) -> Result<(), Box<dyn std::error::Error>> {
    let Backend::Udev(udev) = &mut state.backend else {
        unreachable!("setup for the udev backend");
    };
    let seat = udev.session.seat();
    let udev_backend = UdevBackend::new(&seat)?;
    let devices: Vec<(DrmNode, std::path::PathBuf)> = udev_backend
        .device_list()
        .filter_map(|(id, path)| Some((DrmNode::from_dev_id(id).ok()?, path.to_owned())))
        .collect();
    let primary = udev.primary;
    for (node, _) in devices.iter().filter(|(node, _)| *node != primary) {
        info!(%node, "not driving this GPU's outputs; one GPU renders for now");
    }
    udev.waiting = devices.into_iter().find(|(node, _)| *node == primary);
    if udev.waiting.is_none() {
        return Err(format!("the render GPU {primary} is not on seat {seat}").into());
    }
    // A device opened before the session is active cannot become DRM master.
    if udev.session.is_active() {
        state.open_render_gpu()?;
    } else {
        info!("waiting for the session to become active");
    }

    let handle = state.isle.loop_handle.clone();
    handle
        .insert_source(udev_backend, move |event, _, state| {
            let _beat = state.isle.heartbeat.beat("udev");
            // What changed while the session was away is reprobed when it comes back.
            if !state.udev().session.is_active() {
                return;
            }
            match event {
                UdevEvent::Added { device_id, path } => {
                    if let Ok(node) = DrmNode::from_dev_id(device_id)
                        && node == primary
                        && !state.udev().devices.contains_key(&node)
                    {
                        state.udev().waiting = Some((node, path));
                        if let Err(err) = state.open_render_gpu() {
                            error!(%node, "could not open the GPU: {err}");
                        }
                    }
                }
                UdevEvent::Changed { device_id } => {
                    if let Ok(node) = DrmNode::from_dev_id(device_id) {
                        state.device_changed(node);
                    }
                }
                UdevEvent::Removed { device_id } => {
                    if let Ok(node) = DrmNode::from_dev_id(device_id) {
                        state.device_removed(node);
                    }
                }
            }
        })
        .map_err(|e| e.error)?;

    handle
        .insert_source(notifier, |event, _, state| {
            let _beat = state.isle.heartbeat.beat("session");
            state.session_event(event);
        })
        .map_err(|e| e.error)?;

    let Backend::Udev(udev) = &mut state.backend else {
        unreachable!();
    };
    udev.libinput
        .udev_assign_seat(&seat)
        .map_err(|()| "libinput could not take the seat")?;
    let input = LibinputInputBackend::new(udev.libinput.clone());
    handle
        .insert_source(input, |event, _, state| {
            let _beat = state.isle.heartbeat.beat("libinput");
            state.libinput_event(event);
        })
        .map_err(|e| e.error)?;
    // The devices found on taking the seat wake no source, so the first input would bring
    // them in: take them now.
    handle.insert_idle(|state| {
        let mut libinput = state.udev().libinput.clone();
        if let Err(err) = libinput.dispatch() {
            warn!(?err, "libinput would not dispatch");
        }
        let added: Vec<libinput::Device> = libinput
            .by_ref()
            .filter_map(|event| match event {
                libinput::Event::Device(libinput::event::DeviceEvent::Added(added)) => {
                    Some(libinput::event::EventTrait::device(&added))
                }
                _ => None,
            })
            .collect();
        for device in added {
            state.libinput_event(InputEvent::DeviceAdded { device });
        }
    });
    Ok(())
}

impl State {
    /// Opens the render GPU, then serves the formats it can import.
    /// The GPU stays waiting when it fails, to be tried again.
    fn open_render_gpu(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let Some((node, path)) = self.udev().waiting.clone() else {
            return Ok(());
        };
        if !self.udev().devices.contains_key(&node) {
            self.device_added(node, &path)?;
        }
        let udev = self.udev();
        let render_node = udev.render_node;
        let renderer = udev
            .renderer
            .as_mut()
            .ok_or("the render GPU did not open")?;
        let shm = renderer.shm_formats();
        let formats = renderer.dmabuf_formats();
        self.isle.shm_state.update_formats(shm);
        let feedback = DmabufFeedbackBuilder::new(render_node.dev_id(), formats).build()?;
        let fd = self.udev().devices[&node].manager.device().device_fd().clone();
        self.isle.serve_syncobj(fd);
        let global = self
            .isle
            .dmabuf_state
            .create_global_with_default_feedback::<State>(&self.isle.display_handle, &feedback);
        let udev = self.udev();
        udev.dmabuf_global = Some(global);
        udev.waiting = None;
        Ok(())
    }

    /// Stops the loop and ends Isle with `why`, for its supervisor to start it again.
    fn give_up(&mut self, why: String) {
        error!("{why}");
        self.isle.exit_error = Some(why);
        self.isle.loop_signal.stop();
    }

    fn udev(&mut self) -> &mut Udev {
        match &mut self.backend {
            Backend::Udev(udev) => udev,
            _ => unreachable!("a udev call on another backend"),
        }
    }

    fn device_added(
        &mut self,
        node: DrmNode,
        path: &Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let udev = self.udev();
        let fd = udev.session.open(
            path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )?;
        let fd = DrmDeviceFd::new(DeviceFd::from(fd));
        let (drm, drm_events) = DrmDevice::new(fd.clone(), true)?;
        let gbm = GbmDevice::new(fd)?;
        if udev.renderer.is_none() {
            let display = unsafe { EGLDisplay::new(gbm.clone())? };
            let context = EGLContext::new(&display)?;
            udev.renderer = Some(unsafe { GlesRenderer::new(context)? });
        }
        let nvidia = drm
            .get_driver()
            .map(|d| d.name().to_string_lossy().to_lowercase().contains("nvidia"))
            .unwrap_or(false);
        info!(%node, nvidia, "GPU opened");

        let token = self
            .isle
            .loop_handle
            .insert_source(drm_events, move |event, metadata, state| {
                let _beat = state.isle.heartbeat.beat("drm");
                match event {
                    DrmEvent::VBlank(crtc) => state.drm_vblank(node, crtc, metadata.take()),
                    DrmEvent::Error(err) => error!(%node, "DRM: {err}"),
                }
            })
            .map_err(|e| e.error)?;

        let udev = self.udev();
        let renderer = udev.renderer.as_mut().unwrap();
        let render_formats: FormatSet = renderer
            .egl_context()
            .dmabuf_render_formats()
            .iter()
            .copied()
            .collect();
        // Streams are drawn by the renderer, so their buffers come from its device.
        let (primary, render_node) = (udev.primary, udev.render_node);
        if node == primary && self.isle.casting.gbm.is_none() {
            self.isle.image_copy.set_dma(render_node, &render_formats);
            self.isle.casting.gbm = Some((gbm.clone(), render_formats.clone()));
        }
        let udev = self.udev();
        let allocator = GbmAllocator::new(
            gbm.clone(),
            GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
        );
        let exporter = GbmFramebufferExporter::new(gbm.clone(), Some(udev.render_node).into());
        let manager = DrmOutputManager::new(
            drm,
            allocator,
            exporter,
            Some(gbm),
            COLOUR_FORMATS.iter().copied(),
            render_formats,
        );
        udev.devices.insert(
            node,
            Device {
                manager,
                scanner: DrmScanner::new(),
                lit: HashMap::new(),
                connected: HashMap::new(),
                nvidia,
                _token: token,
            },
        );
        self.device_changed(node);
        Ok(())
    }

    /// Probes the device's connectors and lights or drops what changed.
    pub fn device_changed(&mut self, node: DrmNode) {
        let Some(device) = self.udev().devices.get_mut(&node) else {
            return;
        };
        let events = match device.scanner.scan_connectors(device.manager.device()) {
            Ok(events) => events,
            Err(err) => {
                warn!(%node, "could not scan connectors: {err}");
                return;
            }
        };
        for event in events {
            match event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                } => self.connector_connected(node, connector, crtc),
                DrmScanEvent::Disconnected {
                    crtc: Some(crtc), ..
                } => self.connector_disconnected(node, crtc),
                _ => {}
            }
        }
        self.arm_reprobe();
    }

    fn device_removed(&mut self, node: DrmNode) {
        let crtcs: Vec<crtc::Handle> = self
            .udev()
            .devices
            .get(&node)
            .map(|d| d.lit.keys().copied().collect())
            .unwrap_or_default();
        for crtc in crtcs {
            self.connector_disconnected(node, crtc);
        }
        self.udev().devices.remove(&node);
        // The renderer, its textures, linux-dmabuf and syncobj are all the GPU's; a fresh
        // start opens them again on what is there now.
        if node == self.udev().primary && self.udev().renderer.is_some() {
            self.give_up("the render GPU was removed".to_owned());
            return;
        }
        self.arm_reprobe();
    }

    fn connector_connected(
        &mut self,
        node: DrmNode,
        connector: connector::Info,
        crtc: crtc::Handle,
    ) {
        let State { backend, isle } = self;
        let Backend::Udev(udev) = backend else {
            return;
        };
        let Some(device) = udev.devices.get_mut(&node) else {
            return;
        };
        let drm = device.manager.device();
        let name = format!(
            "{}-{}",
            connector.interface().as_str(),
            connector.interface_id()
        );
        let info = display_info::for_connector(drm, connector.handle());
        let make = info
            .as_ref()
            .and_then(|i| i.make())
            .unwrap_or_else(|| "Unknown".into());
        let model = info
            .as_ref()
            .and_then(|i| i.model())
            .unwrap_or_else(|| "Unknown".into());
        let serial = info
            .as_ref()
            .and_then(|i| i.serial())
            .unwrap_or_else(|| "Unknown".into());
        let identity = format!("{make} {model} {serial}");
        let hz = info
            .as_ref()
            .and_then(|i| i.edid())
            .and_then(|edid| {
                edid.display_descriptors()
                    .iter()
                    .find_map(|d| d.range_limits())
                    .map(|r| (r.min_vert_rate_hz.max(0) as u32, r.max_vert_rate_hz.max(0) as u32))
            })
            .unwrap_or((0, 0));
        let hdr_caps = info
            .as_ref()
            .and_then(crate::hdr::HdrCaps::from_info)
            .filter(|_| crate::hdr::connector_takes_hdr(drm, connector.handle()));
        let mut modes: Vec<&smithay::reexports::drm::control::Mode> = connector.modes().iter().collect();
        modes.sort_by_key(|m| !m.mode_type().contains(ModeTypeFlags::PREFERRED));
        device.connected.insert(
            crtc,
            Connected {
                connector: connector.handle(),
                identity: identity.clone(),
                name: name.clone(),
                modes: modes
                    .iter()
                    .map(|m| {
                        let mode = Mode::from(**m);
                        isle_ipc::DisplayMode {
                            width: mode.size.w,
                            height: mode.size.h,
                            refresh: mode.refresh,
                        }
                    })
                    .collect(),
                size_mm: connector.size().unwrap_or((0, 0)),
                hz,
                hdr: hdr_caps,
            },
        );
        let config = isle.effective_output(&identity);
        if !config.enabled {
            info!(name, identity, "output disabled in settings");
            return;
        }

        let preferred = connector
            .modes()
            .iter()
            .position(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .unwrap_or(0);
        let Some(&preferred_mode) = connector.modes().get(preferred) else {
            warn!(name, "the connector offers no mode");
            return;
        };
        let drm_mode = config
            .mode
            .as_deref()
            .and_then(|wanted| pick_mode(connector.modes(), wanted))
            .unwrap_or_else(|| fastest_at(connector.modes(), preferred_mode));

        let (w_mm, h_mm) = connector.size().unwrap_or((0, 0));
        let output = Output::new(
            name.clone(),
            PhysicalProperties {
                size: (w_mm as i32, h_mm as i32).into(),
                subpixel: connector.subpixel().into(),
                make,
                model,
                serial_number: serial,
            },
        );
        let global = output.create_global::<State>(&isle.display_handle);
        output.set_preferred(Mode::from(preferred_mode));
        output.change_current_state(
            Some(Mode::from(drm_mode)),
            Some(transform(config.transform)),
            Some(Scale::Fractional(config.scale)),
            None,
        );
        output
            .user_data()
            .insert_if_missing(|| OutputId { device: node, crtc });

        let gamma = super::gamma::Gamma::probe(drm, crtc);
        let mut planes = match drm.planes(&crtc) {
            Ok(planes) => planes,
            Err(err) => {
                warn!(name, "could not read the CRTC's planes: {err}");
                return;
            }
        };
        // Overlay planes break NVIDIA's display engine (cosmic-comp's quirk, P2 choice 9).
        if device.nvidia {
            planes.overlay.clear();
        }
        let renderer = udev.renderer.as_mut().unwrap();
        let surface = match device
            .manager
            .lock()
            .initialize_output::<_, IsleElement>(
                crtc,
                drm_mode,
                &[connector.handle()],
                &output,
                Some(planes),
                renderer,
                &DrmOutputRenderElements::default(),
            ) {
            Ok(surface) => surface,
            Err(err) => {
                warn!(name, "could not light the output: {err}");
                super::retire_output_global(isle, global);
                return;
            }
        };
        let hdr = match hdr_caps {
            Some(caps) if config.hdr => {
                light_hdr(&surface, device.manager.allocator(), renderer, caps, (config.sdr_white as f64, config.sdr_colour), &name)
            }
            _ => None,
        };
        // Night light on an HDR screen is the final pass's, never the ramp (P22 choice 18). A
        // ramp left on the CRTC from SDR would warm the PQ signal again, on the wrong curve.
        let gamma = match (gamma, &hdr) {
            (Some(mut gamma), Some(_)) => {
                let identity = crate::night_light::ramp([1.0; 3], gamma.size());
                gamma.set(device.manager.device(), crtc, &identity);
                None
            }
            (gamma, _) => gamma,
        };
        if let Some(hdr) = hdr {
            output.user_data().insert_if_missing(|| hdr);
        }
        let feedback = surface_feedback(&surface, renderer, udev.render_node, node == udev.primary);
        let vrr = match surface.with_compositor(|c| c.vrr_supported(connector.handle())) {
            Ok(VrrSupport::Supported) => present::VrrCapability::OnDemand,
            Ok(VrrSupport::RequiresModeset) => present::VrrCapability::AtModeset,
            _ => present::VrrCapability::None,
        };
        // A connector that changes VRR only with a modeset takes Always now, at the first.
        if vrr == present::VrrCapability::AtModeset
            && config.vrr == isle_settings::schema::Vrr::Always
            && let Err(err) = surface.with_compositor(|c| c.use_vrr(true))
        {
            warn!(name, "could not turn VRR on: {err:?}");
        }
        let min_hz = Some(hz.0).filter(|hz| *hz > 0);
        info!(name, vrr = vrr.name(), ?min_hz, "refresh range");
        output.user_data().insert_if_missing(|| vrr);
        device.lit.insert(
            crtc,
            Lit {
                output: output.clone(),
                global,
                surface,
                woken: false,
                feedback,
                vrr,
                gamma,
                in_flight: Vec::new(),
                pointer_hold: present::pointer_hold(min_hz),
                front_commit: None,
                front_drawn_at: None,
                vrr_refused: None,
                hdr_pass: None,
                colour_epoch: 0,
            },
        );

        let x = isle
            .space
            .outputs()
            .filter_map(|o| isle.space.output_geometry(o))
            .map(|g| g.loc.x + g.size.w)
            .max()
            .unwrap_or(0);
        let position = match (config.x, config.y) {
            (Some(x), Some(y)) => (x, y),
            _ => (x, 0),
        };
        if let Some(lit) = device.lit.get_mut(&crtc)
            && let Some(gamma) = &mut lit.gamma
            && udev.warmth < crate::night_light::NEUTRAL
        {
            let ramp = crate::night_light::ramp(crate::night_light::gains(udev.warmth), gamma.size());
            gamma.set(device.manager.device(), crtc, &ramp);
        }
        info!(name, identity, mode = ?Mode::from(drm_mode), ?position, "output lit");
        isle.add_output(&output, position.into());
        isle.refresh_colour_preferences();
        isle.queue_redraw(&output);
    }

    fn connector_disconnected(&mut self, node: DrmNode, crtc: crtc::Handle) {
        if let Some(device) = self.udev().devices.get_mut(&node) {
            device.connected.remove(&crtc);
        }
        self.unlight(node, crtc);
    }

    /// Takes the output on `crtc` off the screen and out of the layout.
    fn unlight(&mut self, node: DrmNode, crtc: crtc::Handle) {
        let State { backend, isle } = self;
        let Backend::Udev(udev) = backend else {
            return;
        };
        let Some(device) = udev.devices.get_mut(&node) else {
            return;
        };
        let Some(lit) = device.lit.remove(&crtc) else {
            return;
        };
        info!(name = lit.output.name(), "output gone");
        isle.remove_output(&lit.output);
        lit.output.leave_all();
        super::retire_output_global(isle, lit.global);
        drop(lit.surface);
        let renderer = udev.renderer.as_mut().unwrap();
        let _ = device
            .manager
            .lock()
            .try_to_restore_modifiers::<_, IsleElement>(
                renderer,
                &DrmOutputRenderElements::default(),
            );
    }

    /// While nothing is lit, probe the connectors every few seconds until something is,
    /// since a KVM can hand a screen back without a hotplug event.
    fn arm_reprobe(&mut self) {
        let lit = !self.isle.space.outputs().next().is_none();
        let udev = self.udev();
        if lit {
            if let Some(token) = udev.reprobe.take() {
                self.isle.loop_handle.remove(token);
            }
            return;
        }
        if udev.reprobe.is_some() {
            return;
        }
        warn!("no output is lit; probing every {} s", REPROBE.as_secs());
        let token = self
            .isle
            .loop_handle
            .insert_source(Timer::from_duration(REPROBE), |_, _, state| {
                let _beat = state.isle.heartbeat.beat("reprobe");
                let nodes: Vec<DrmNode> = state.udev().devices.keys().copied().collect();
                for node in nodes {
                    state.device_changed(node);
                }
                if state.isle.space.outputs().next().is_some() {
                    state.udev().reprobe = None;
                    TimeoutAction::Drop
                } else {
                    TimeoutAction::ToDuration(REPROBE)
                }
            })
            .expect("the reprobe timer");
        self.udev().reprobe = Some(token);
    }

    /// Lights the display with this identity again from its settings in force, alone:
    /// off if it is now turned off, in its new mode or rotation if those changed.
    pub fn relight(&mut self, identity: &str) {
        let Backend::Udev(udev) = &self.backend else {
            return;
        };
        let found = udev.devices.iter().find_map(|(node, device)| {
            device
                .connected
                .iter()
                .find(|(_, c)| c.identity == identity)
                .map(|(crtc, c)| (*node, *crtc, c.connector))
        });
        let Some((node, crtc, handle)) = found else {
            return;
        };
        info!(identity, "relighting");
        self.unlight(node, crtc);
        let Some(device) = self.udev().devices.get_mut(&node) else {
            return;
        };
        match smithay::reexports::drm::control::Device::get_connector(device.manager.device(), handle, false) {
            Ok(connector) => self.connector_connected(node, connector, crtc),
            Err(err) => warn!(identity, "the connector could not be read again: {err}"),
        }
        self.arm_reprobe();
    }

    /// Every connector with a screen on it, lit or not, for `Displays1.List`.
    pub fn connected_displays(&self) -> Vec<ConnectedDisplay> {
        let Backend::Udev(udev) = &self.backend else {
            return self.parked_headless();
        };
        udev.devices
            .values()
            .flat_map(|d| d.connected.values())
            .map(|c| {
                (
                    c.identity.clone(),
                    c.name.clone(),
                    c.modes.clone(),
                    c.size_mm,
                    c.hz,
                    c.hdr.map_or(0.0, |h| h.peak),
                )
            })
            .collect()
    }

    /// Releases every output and probes again as one step (`isle displays redetect`).
    pub fn redetect(&mut self) {
        if !matches!(self.backend, Backend::Udev(_)) {
            return;
        }
        info!("redetecting outputs");
        let nodes: Vec<DrmNode> = self.udev().devices.keys().copied().collect();
        for node in nodes {
            let crtcs: Vec<crtc::Handle> = self.udev().devices[&node].lit.keys().copied().collect();
            for crtc in crtcs {
                self.connector_disconnected(node, crtc);
            }
            if let Some(device) = self.udev().devices.get_mut(&node) {
                device.scanner = DrmScanner::new();
            }
            self.device_changed(node);
        }
    }

    fn drm_vblank(&mut self, node: DrmNode, crtc: crtc::Handle, metadata: Option<DrmEventMetadata>) {
        let now: Duration = self.isle.clock.now().into();
        let Some(lit) = self
            .udev()
            .devices
            .get_mut(&node)
            .and_then(|d| d.lit.get_mut(&crtc))
        else {
            return;
        };
        let asynchronous = lit.surface.with_compositor(|c| {
            c.pending_frame()
                .is_some_and(|f| f.presentation_mode == PresentationMode::Async)
        });
        if let Err(err) = lit.surface.frame_submitted() {
            warn!("frame not submitted: {err:?}");
        }
        lit.in_flight.clear();
        let output = lit.output.clone();
        self.on_vblank(&output, Some(presented(metadata, now, asynchronous)));
    }

    fn session_event(&mut self, event: SessionEvent) {
        match event {
            SessionEvent::PauseSession => {
                info!("session paused");
                self.end_held_chord();
                let udev = self.udev();
                udev.libinput.suspend();
                // The console or another session gets its screens untinted.
                udev.restore_gamma();
                for device in udev.devices.values_mut() {
                    for lit in device.lit.values_mut() {
                        // Turned off with its colour reset to SDR, so the console is not sent
                        // HDR; the first frame back is a modeset that asks for it again.
                        if crate::hdr::OutputHdr::of(&lit.output).is_some()
                            && let Err(err) = lit.surface.with_compositor(|c| c.clear())
                        {
                            warn!(output = lit.output.name(), "could not leave HDR: {err:?}");
                        }
                    }
                    device.manager.pause();
                    for lit in device.lit.values_mut() {
                        lit.in_flight.clear();
                    }
                }
            }
            SessionEvent::ActivateSession => {
                info!("session active");
                if self.udev().waiting.is_some() {
                    if let Err(err) = self.open_render_gpu() {
                        self.give_up(format!("could not open the render GPU: {err}"));
                    }
                    // Input devices could not be opened while the session was inactive.
                    let udev = self.udev();
                    udev.libinput.suspend();
                    if udev.libinput.resume().is_err() {
                        error!("libinput did not resume");
                    }
                    return;
                }
                let udev = self.udev();
                if udev.libinput.resume().is_err() {
                    error!("libinput did not resume");
                }
                for device in udev.devices.values_mut() {
                    if let Err(err) = device.manager.lock().activate(false) {
                        error!("could not take the GPU back: {err}");
                    }
                    for lit in device.lit.values() {
                        lit.surface.reset_buffers();
                    }
                }
                let warmth = udev.warmth;
                udev.set_warmth(warmth);
                // A KVM or another session may have changed what is connected.
                let nodes: Vec<DrmNode> = self.udev().devices.keys().copied().collect();
                for node in nodes {
                    self.device_changed(node);
                }
                self.isle.queue_redraw_all();
            }
        }
    }

    fn libinput_event(&mut self, event: InputEvent<LibinputInputBackend>) {
        match &event {
            InputEvent::DeviceAdded { device } => {
                info!(
                    name = %device.name(),
                    keyboard = device.has_capability(DeviceCapability::Keyboard),
                    pointer = device.has_capability(DeviceCapability::Pointer),
                    "input device"
                );
                if device.has_capability(DeviceCapability::Keyboard) {
                    use smithay::backend::input::Device as _;
                    self.keyboard_added(&device.id(), &device.name(), None);
                    const KEY_A: u32 = 30;
                    if !device.keyboard_has_key(KEY_A).unwrap_or(true)
                        && let Some(k) =
                            self.isle.keyboards.devices.iter_mut().find(|k| k.id == device.id())
                    {
                        k.typing = false;
                    }
                }
                if device.has_capability(DeviceCapability::Pointer) {
                    let mut device = device.clone();
                    self.apply_pointer_settings(&mut device);
                    self.udev().pointers.push(device);
                    self.isle.notify(crate::worker::Event::KeyboardsChanged);
                }
            }
            InputEvent::DeviceRemoved { device } => {
                use smithay::backend::input::Device as _;
                self.keyboard_removed(&device.id());
                let before = self.udev().pointers.len();
                self.udev().pointers.retain(|d| d != device);
                if self.udev().pointers.len() != before {
                    self.isle.notify(crate::worker::Event::KeyboardsChanged);
                }
            }
            _ => {}
        }
        self.process_input_event(event);
    }

    /// The name a pointing device's settings are kept under: the Keychron mouse it comes
    /// through, else its own; None for a Keychron keyboard's mouse keys, which are no mouse.
    pub fn pointer_key(&self, device: &libinput::Device) -> Option<String> {
        use isle_keychron::protocol::Kind;
        let syspath = unsafe { device.udev_device() }.map(|u| u.syspath().to_path_buf());
        match syspath.as_deref().and_then(|p| self.isle.keychron_at(p, Kind::Mouse)) {
            Some(p) if p.kind == Kind::Keyboard => None,
            Some(p) => Some(p.name.clone()),
            None => Some(device.name().into_owned()),
        }
    }

    /// A pointing device's settings, by its name (`pointer "name" { }`).
    pub fn apply_pointer_settings(&self, device: &mut libinput::Device) {
        use isle_settings::schema::{AccelProfile, ScrollMethod};
        let Some(config) = self
            .pointer_key(device)
            .and_then(|key| self.isle.settings.pointer.get(&key).cloned())
        else {
            let _ = device.config_accel_set_profile(libinput::AccelProfile::Flat);
            return;
        };
        let _ = device.config_accel_set_profile(match config.accel_profile {
            AccelProfile::Flat => libinput::AccelProfile::Flat,
            AccelProfile::Adaptive => libinput::AccelProfile::Adaptive,
        });
        let _ = device.config_accel_set_speed(config.speed);
        let _ = device.config_left_handed_set(config.left_handed);
        if let Some(natural) = config.natural_scroll {
            let _ = device.config_scroll_set_natural_scroll_enabled(natural);
        }
        if let Some(tap) = config.tap {
            let _ = device.config_tap_set_enabled(tap);
        }
        if let Some(method) = config.scroll_method {
            let _ = device.config_scroll_set_method(match method {
                ScrollMethod::TwoFinger => libinput::ScrollMethod::TwoFinger,
                ScrollMethod::Edge => libinput::ScrollMethod::Edge,
                ScrollMethod::OnButtonDown => libinput::ScrollMethod::OnButtonDown,
                ScrollMethod::NoScroll => libinput::ScrollMethod::NoScroll,
            });
        }
    }

    /// Each physical pointing device by the name its settings are kept under; virtual
    /// devices and touchpads are left out (`p13/rows.md`, Mouse).
    pub fn pointer_names(&self) -> Vec<String> {
        let Backend::Udev(udev) = &self.backend else {
            #[cfg(feature = "test-hooks")]
            return self.isle.test_pointers.clone();
            #[cfg(not(feature = "test-hooks"))]
            return Vec::new();
        };
        // The device's own context is libinput's, made from the session's udev.
        let virtual_device = |d: &libinput::Device| {
            unsafe { d.udev_device() }
                .is_some_and(|u| u.syspath().starts_with("/sys/devices/virtual"))
        };
        let mut names: Vec<String> = udev
            .pointers
            .iter()
            .filter(|d| !virtual_device(d) && d.config_tap_finger_count() == 0)
            .filter_map(|d| self.pointer_key(d))
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Applies pointer settings to every device after they change.
    pub fn reapply_pointer_settings(&mut self) {
        let Backend::Udev(udev) = &mut self.backend else {
            return;
        };
        let mut devices = std::mem::take(&mut udev.pointers);
        for device in &mut devices {
            self.apply_pointer_settings(device);
        }
        self.udev().pointers = devices;
    }

    pub fn switch_vt(&mut self, vt: i32) {
        if let Backend::Udev(udev) = &mut self.backend
            && let Err(err) = udev.session.change_vt(vt)
        {
            warn!(vt, "could not switch VT: {err}");
        }
    }
}

/// The fastest mode at `preferred`'s size, where an output with no mode set starts.
fn fastest_at(
    modes: &[smithay::reexports::drm::control::Mode],
    preferred: smithay::reexports::drm::control::Mode,
) -> smithay::reexports::drm::control::Mode {
    use smithay::reexports::drm::control::ModeFlags;
    let shapes: Vec<_> = modes
        .iter()
        .map(|m| (m.size(), Mode::from(*m).refresh, m.flags().contains(ModeFlags::INTERLACE)))
        .collect();
    let preferred_shape = (preferred.size(), Mode::from(preferred).refresh, false);
    fastest(&shapes, preferred_shape).map_or(preferred, |i| modes[i])
}

/// Of modes as (size, millihertz, interlaced), the index of the fastest progressive one at
/// `preferred`'s size.
fn fastest(modes: &[((u16, u16), i32, bool)], preferred: ((u16, u16), i32, bool)) -> Option<usize> {
    modes
        .iter()
        .enumerate()
        .filter(|(_, (size, _, interlaced))| *size == preferred.0 && !interlaced)
        .max_by_key(|(_, (_, refresh, _))| *refresh)
        .map(|(i, _)| i)
}

/// When the display says a frame was shown; its clock is the monotonic one Isle uses.
fn presented(metadata: Option<DrmEventMetadata>, now: Duration, asynchronous: bool) -> Presented {
    let time = match metadata.map(|m| m.time) {
        Some(DrmEventTime::Monotonic(time)) if !time.is_zero() && time <= now => Some(time),
        _ => None,
    };
    Presented {
        time: time.unwrap_or(now),
        sequence: metadata.map_or(0, |m| m.sequence as u64),
        hardware: time.is_some(),
        asynchronous,
    }
}

/// The window whose buffer the primary plane carries, by its surface's element id.
fn scanned_out(isle: &Isle, id: &Id) -> present::Primary {
    for record in &isle.wm.records {
        let mut found = false;
        record.window.with_surfaces(|surface, _| {
            found |= Id::from_wayland_resource(surface) == *id;
        });
        if found {
            return present::Primary::Window(record.id);
        }
    }
    present::Primary::Surface
}

/// Whether an HDR screen's front is a full-screen window in BT.2020 PQ with nothing over it
/// but Isle's pointer: then it may be scanned out with no transform (P22 choice 16).
fn hdr10_in_front(isle: &Isle, output: &Output, elements: &[IsleElement]) -> bool {
    use smithay::wayland::color::management::{Chromaticities, Primaries, TransferFunction};
    if matches!(isle.cursor_status, CursorImageStatus::Surface(_)) {
        return false;
    }
    let Some(surface) = isle
        .full_screen_shown(output)
        .and_then(|id| isle.wm.get(id))
        .and_then(|r| r.surface())
    else {
        return false;
    };
    let (Some(desc), _) = smithay::wayland::color::management::get_surface_description(&surface) else {
        return false;
    };
    let bt2020 = desc.primaries.named == Some(Primaries::Bt2020)
        || desc.primaries.values == Some(Chromaticities::from_named(Primaries::Bt2020));
    let id = Id::from_wayland_resource(&surface);
    desc.transfer == TransferFunction::St2084Pq
        && bt2020
        && elements
            .iter()
            .find(|e| e.kind() != Kind::Cursor)
            .is_some_and(|e| *e.id() == id)
}

/// Where the display cannot wait on the render's fence, the frame is finished here, or a
/// half-drawn frame would be scanned out.
fn wait_unfenced<B, F, E>(
    result: &smithay::backend::drm::compositor::RenderFrameResult<'_, B, F, E>,
    damaged: bool,
    output: &Output,
) where
    B: smithay::backend::allocator::Buffer,
    F: smithay::backend::drm::Framebuffer,
{
    if damaged
        && result.needs_sync()
        && let PrimaryPlaneElement::Swapchain(element) = &result.primary_element
    {
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            info!("composited frames are waited for: the display takes no render fence");
        }
        if let Err(err) = element.sync.wait() {
            warn!(output = output.name(), "could not wait for the frame to render: {err:?}");
        }
    }
}

/// Asks `surface` for HDR10: a 10-bit swapchain, else 8-bit, and the screen's colour state,
/// applied with its next frame's modeset. None, and 8-bit SDR, when the connector refuses.
fn light_hdr(
    surface: &Surface,
    allocator: &GbmAllocator<DrmDeviceFd>,
    renderer: &mut GlesRenderer,
    caps: crate::hdr::HdrCaps,
    (sdr_white, sdr_colour): (f64, f64),
    name: &str,
) -> Option<crate::hdr::OutputHdr> {
    let modifiers = |code: Fourcc| -> Vec<smithay::backend::allocator::Modifier> {
        renderer
            .egl_context()
            .dmabuf_render_formats()
            .iter()
            .filter(|f| f.code == code)
            .map(|f| f.modifier)
            .collect()
    };
    // NVIDIA scans out 10-bit only in ABGR order.
    let ten_bit = [Fourcc::Xbgr2101010, Fourcc::Abgr2101010].into_iter().find(|&code| {
        surface
            .with_compositor(|c| c.set_format(allocator.clone(), code, modifiers(code)))
            .map_err(|err| info!(name, ?code, "no 10-bit swapchain: {err:?}"))
            .is_ok()
    });
    match surface.with_compositor(|c| c.use_color_state(caps.colour_state())) {
        Ok(()) => {
            info!(name, peak = caps.peak, ten_bit = ten_bit.is_some(), "HDR10");
            Some(crate::hdr::OutputHdr::new(caps, sdr_white, sdr_colour, ten_bit.is_some()))
        }
        Err(err) => {
            warn!(name, "the connector refused HDR10: {err:?}");
            if ten_bit.is_some() {
                let _ = surface.with_compositor(|c| {
                    c.set_format(allocator.clone(), Fourcc::Argb8888, modifiers(Fourcc::Argb8888))
                });
            }
            None
        }
    }
}

/// Render formats in the default tranche; the primary plane's formats that Isle can also
/// render from, preferred, so a buffer that cannot be scanned out is still drawn.
fn surface_feedback(
    surface: &Surface,
    renderer: &GlesRenderer,
    render_node: DrmNode,
    same_device: bool,
) -> Option<Feedback> {
    use smithay::{
        backend::allocator::Modifier,
        reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags,
    };
    let render_formats = renderer.dmabuf_formats();
    let plane_formats = surface.with_compositor(|c| c.surface().plane_info().formats.clone());
    let mut scanout: Vec<_> = plane_formats
        .intersection(&render_formats)
        .copied()
        .collect();
    // A buffer from another device scans out cleanly only when linear.
    if !same_device {
        scanout.retain(|f| f.modifier == Modifier::Linear);
    }
    let builder = DmabufFeedbackBuilder::new(render_node.dev_id(), render_formats);
    let scanout = builder
        .clone()
        .add_preference_tranche(render_node.dev_id(), TrancheFlags::Scanout, scanout, 4..=u32::MAX)
        .build()
        .inspect_err(|err| warn!("no scanout feedback: {err}"))
        .ok()?;
    Some(Feedback {
        render: builder.build().ok()?,
        scanout,
    })
}

/// Tells each surface on `output` which formats to allocate: the scanout tranche first
/// when its buffer was on a plane, or could have been.
fn send_feedback(
    isle: &Isle,
    output: &Output,
    feedback: &Feedback,
    states: &RenderElementStates,
) {
    let select = |surface: &_, _: &_| {
        select_dmabuf_feedback(surface, states, &feedback.render, &feedback.scanout)
    };
    for window in isle.space.elements() {
        if isle.space.outputs_for_element(window).contains(output) {
            window.send_dmabuf_feedback(output, surface_primary_scanout_output, select);
        }
    }
    // Override-redirect and untitled X11 windows: a game may be one.
    for window in &isle.unmanaged {
        window.send_dmabuf_feedback(output, surface_primary_scanout_output, select);
    }
    for layer in layer_map_for_output(output).layers() {
        layer.send_dmabuf_feedback(output, surface_primary_scanout_output, select);
    }
}

/// The connector mode a `WIDTHxHEIGHT[@HZ]` setting names, nearest in refresh.
fn pick_mode(
    modes: &[smithay::reexports::drm::control::Mode],
    wanted: &str,
) -> Option<smithay::reexports::drm::control::Mode> {
    let (size, hz) = match wanted.split_once('@') {
        Some((size, hz)) => (size, hz.parse::<f64>().ok()),
        None => (wanted, None),
    };
    let (w, h) = size.split_once('x')?;
    let (w, h): (u16, u16) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    modes
        .iter()
        .filter(|m| m.size() == (w, h))
        .min_by_key(|m| match hz {
            Some(hz) => ((Mode::from(**m).refresh as f64 / 1000.0 - hz).abs() * 1000.0) as i64,
            None => -(Mode::from(**m).refresh as i64),
        })
        .copied()
}

pub fn transform(setting: isle_settings::schema::Transform) -> Transform {
    use isle_settings::schema::Transform as T;
    match setting {
        T::Normal => Transform::Normal,
        T::Rotate90 => Transform::_90,
        T::Rotate180 => Transform::_180,
        T::Rotate270 => Transform::_270,
        T::Flipped => Transform::Flipped,
        T::Flipped90 => Transform::Flipped90,
        T::Flipped180 => Transform::Flipped180,
        T::Flipped270 => Transform::Flipped270,
    }
}

#[cfg(test)]
mod tests {
    use super::fastest;

    #[test]
    fn the_preferred_size_at_its_fastest_progressive_rate() {
        let modes = [
            ((3440, 1440), 59_973, false),
            ((3440, 1440), 143_923, false),
            ((3440, 1440), 165_000, true),
            ((2560, 1440), 165_000, false),
            ((3440, 1440), 99_982, false),
        ];
        assert_eq!(fastest(&modes, modes[0]), Some(1));
        assert_eq!(fastest(&modes[3..4], modes[0]), None);
    }
}

/// Logs, at most every two seconds, why a full-screen window's frame was drawn rather
/// than scanned out: each element's storage, buffer, geometry and opacity.
fn explain_composited<E: smithay::backend::renderer::element::RenderElement<GlesRenderer>>(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[E],
    clear: [f32; 4],
    flags: FrameFlags,
) {
    use smithay::backend::{allocator::Buffer as _, renderer::element::UnderlyingStorage};
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let scale = smithay::utils::Scale::from(output.current_scale().fractional_scale());
    info!(output = output.name(), count = elements.len(), ?clear, ?flags, "a full-screen frame composited");
    for (index, e) in elements.iter().enumerate() {
        let storage = match e.underlying_storage(renderer) {
            None => "none".to_owned(),
            Some(UnderlyingStorage::Memory(_)) => "memory".to_owned(),
            Some(UnderlyingStorage::Wayland(buffer)) => {
                match smithay::wayland::dmabuf::get_dmabuf(buffer) {
                    Ok(d) => format!(
                        "dmabuf {:?} {:?} {}x{} node {:?}",
                        d.format().code,
                        d.format().modifier,
                        d.width(),
                        d.height(),
                        d.node()
                    ),
                    Err(_) => format!("wayland {:?}", smithay::backend::renderer::buffer_type(buffer)),
                }
            }
        };
        info!(
            index,
            id = ?e.id(),
            kind = ?e.kind(),
            geometry = ?e.geometry(scale),
            src = ?e.src(),
            opaque = ?e.opaque_regions(scale),
            alpha = e.alpha(),
            transform = ?e.transform(),
            storage,
            "  element"
        );
    }
}
