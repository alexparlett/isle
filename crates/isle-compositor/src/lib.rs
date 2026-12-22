//! The compositor: one calloop loop, its backends, outputs, input and shells (B9).

mod apps_theme;
mod autofill;
mod autostart;
pub mod backend;
mod background_effect;
mod badges;
mod banners;
mod binds;
mod bluetooth_agent;
pub mod build_info;
pub mod crash;
mod crashes;
mod cursor;
mod desktop_notes;
mod displays;
mod dnd;
mod dbus;
mod files;
mod focus;
mod focus_modes;
mod game_hold;
pub mod freeze;
mod force_quit;
mod games;
mod grabs;
mod greeter;
mod greeter_look;
mod handlers;
mod hdr;
mod hdr_pass;
mod helpers;
mod hot_corners;
mod idle;
mod image_copy;
mod input;
mod keyboard;
mod keychron;
mod island;
pub mod capture;
pub mod cast;
mod centre;
mod child_env;
mod clipboard;
mod colour;
mod colour_management;
mod control_centre;
mod control_edit;
mod keep_awake;
mod keyring;
mod launch;
mod lock;
mod lock_face;
mod menubar;
mod menus;
mod network_secrets;
mod notifications;
mod spotlight;
mod dashboard;
mod dashboard_flow;
mod weather;
mod timer;
mod providers;
mod widget_sources;
mod author;
mod overlays;
mod night_light;
mod steam;
mod switcher;
mod mission;
mod vpn_secrets;
mod top_edge;
mod osd;
pub mod osk;
mod outputs;
mod polkit;
mod processes;
mod files_link;
mod prompts;
mod screensaver;
mod services;
mod updates;
mod session_end;
mod perf;
mod pointer;
pub mod present;
pub mod redraw;
mod restore;
mod sync;
mod render;
pub mod settings;
pub mod state;
pub mod state_writer;
mod portal;
mod recording;
mod settings_link;
mod share;
mod thumbnail;
mod titlebar_overlay;
mod toolbar;
mod virtual_input;
pub mod tokens;
mod wallpaper;
pub mod watchdog;
pub mod worker;
mod wm;
mod xembed;
mod xwayland;

use std::time::Duration;

use smithay::reexports::{
    calloop::{EventLoop, channel},
    wayland_server::Display,
};
use tokio::sync::broadcast;
use tracing::{info, warn};

use crate::{
    backend::{Backend, winit::Winit},
    state::{Isle, State},
    watchdog::Heartbeat,
};

/// A main-loop dispatch stuck this long ends the process (choice 7).
const HANG_LIMIT: Duration = Duration::from_secs(10);

/// Runs the compositor; `greeter` for greetd's greeter (`p14b-greeter.md`).
pub fn run(kind: backend::Kind, greeter: bool) -> Result<(), Box<dyn std::error::Error>> {
    greeter::start(greeter);
    if greeter {
        greeter::count_start();
    }
    // The supervisor reads the ready pipe to its end; no child may hold it open.
    if let Some(fd) = std::env::var("ISLE_READY_FD")
        .ok()
        .and_then(|fd| fd.parse::<i32>().ok())
    {
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    // Read before any thread starts; no child sees it.
    let ready_fd = std::env::var("ISLE_READY_FD")
        .ok()
        .and_then(|fd| fd.parse::<i32>().ok());
    unsafe { std::env::remove_var("ISLE_READY_FD") };
    // Still before any thread: the cursor the tokens name, unless the session chose one.
    if std::env::var_os("XCURSOR_THEME").is_none() {
        let (theme, size) = tokens::cursor();
        unsafe {
            std::env::set_var("XCURSOR_THEME", theme);
            std::env::set_var("XCURSOR_SIZE", size.to_string());
        }
    }
    let heartbeat = Heartbeat::new();
    crash::install_panic_hook(heartbeat.clone());
    info!("isle-compositor {}", build_info::describe());
    helpers::pin();

    let safe_start = std::env::var("ISLE_SAFE_START").as_deref() == Ok("1");
    let store: isle_settings::Store<isle_settings::schema::Settings> = if greeter {
        // The greeter's settings are the look it is given, never a file of its own.
        isle_settings::Store::open(std::path::PathBuf::new())
    } else if safe_start {
        isle_settings::Store::defaults(settings::settings_path())
    } else {
        isle_settings::Store::open(settings::settings_path())
    };
    if let Some(err) = store.error() {
        warn!("starting on the default settings: {err}");
    }
    let initial = store.current().clone();
    heartbeat.set_abort(initial.debug.watchdog_abort);
    heartbeat.spawn_watchdog(HANG_LIMIT);

    let event_loop: EventLoop<'static, State> = EventLoop::try_new()?;
    let display: Display<State> = Display::new()?;
    let mut winit_events = None;
    let mut session_events = None;
    let backend = match kind {
        backend::Kind::Udev => {
            let (udev, notifier) = backend::udev::Udev::new(initial.render_device.as_deref())?;
            session_events = Some(notifier);
            Backend::Udev(udev)
        }
        backend::Kind::Winit => {
            let (winit, events) = Winit::new()?;
            winit_events = Some(events);
            Backend::Winit(winit)
        }
        backend::Kind::Headless => Backend::Headless(backend::headless::Headless::new()?),
    };

    let (jobs, job_source) = channel::channel::<worker::Job>();
    event_loop
        .handle()
        .insert_source(job_source, |event, _, state| {
            if let channel::Event::Msg(job) = event {
                let _beat = state.isle.heartbeat.beat("worker-job");
                job(state);
            }
        })
        .map_err(|e| e.error)?;
    let (events, _) = broadcast::channel(64);
    let store = std::sync::Arc::new(tokio::sync::Mutex::new(store));
    let to_loop = worker::ToLoop::new(jobs);
    let runtime = if greeter {
        worker::spawn_greeter(to_loop.clone(), events.clone(), store.clone())
    } else {
        worker::spawn(to_loop.clone(), events.clone(), store.clone())
    };

    // The greeter never reads a user's file (choice 11).
    let tokens_loaded = if greeter {
        Ok((isle_tokens::Source::shipped(), String::new()))
    } else {
        tokens::load(&tokens::tokens_path())
    };
    let (token_source, token_text, token_error) = match tokens_loaded {
        Ok((source, text)) => (source, text, None),
        Err(err) => {
            warn!("tokens.kdl rejected, the shipped tokens stand: {err}");
            (isle_tokens::Source::shipped(), String::new(), Some(err))
        }
    };
    let theme = tokens::theme(&token_source, &initial);
    let mut isle = Isle::new(
        display,
        event_loop.handle(),
        event_loop.get_signal(),
        heartbeat,
        events,
        initial.clone(),
        backend.seat_name(),
        theme,
    );
    isle.tokens = token_source;
    isle.tokens_text = token_text;
    isle.tokens_error = token_error;
    isle.keyboards.set_tables(keyboard::load_tables(&keyboard::tables_path()));
    isle.keyboards.system = isle_keys::keymap::Layouts::system();
    isle.worker = Some(runtime.clone());
    isle.to_loop = Some(to_loop.clone());
    isle.settings_store = Some(store);
    if greeter {
        isle.start_locked();
        let mut state = State { backend, isle };
        state.apply_settings(initial, None);
        match (winit_events, session_events) {
            (Some(events), _) => backend::winit::setup(&mut state, events)?,
            (_, Some(notifier)) => backend::udev::setup(&mut state, notifier)?,
            _ => backend::headless::setup(&mut state)?,
        }
        state.locked_at_start();
        state.arm_idle();
        state.greeter_start();
        return run_loop(event_loop, state, None);
    }
    isle.apps_theme.enabled = true;
    isle.render_apps_theme();
    isle.load_places(&runtime);
    isle.load_pip(&runtime);
    isle.load_osk(&runtime);
    isle.load_usage(&runtime);
    isle.load_widgets(&runtime);
    isle.load_capture_state(&runtime);
    isle.load_desktops(&runtime);
    isle.wallpapers.load(&runtime);
    // Under the supervisor the start restores; a test holds it until it asks.
    let restore_start = if ready_fd.is_some() || std::env::var("ISLE_RESTORE").as_deref() == Ok("manual") {
        restore::Start::Deciding
    } else {
        restore::Start::Off
    };
    isle.load_restore(&runtime, restore_start);
    isle.safe_start = safe_start;
    if lock::marked() {
        isle.start_locked();
    }
    let mut state = State { backend, isle };
    state.apply_settings(initial, None);
    match (winit_events, session_events) {
        (Some(events), _) => backend::winit::setup(&mut state, events)?,
        (_, Some(notifier)) => backend::udev::setup(&mut state, notifier)?,
        _ => backend::headless::setup(&mut state)?,
    }
    state.sync_island();
    state.locked_at_start();
    state.arm_idle();
    state.pace_hidden_windows();
    state.start_night_light();
    state.timers_due();
    state.arm_timer_tick();

    // Children connect to Isle, not to the compositor this one may be nested in.
    child_env::set(
        "WAYLAND_DISPLAY",
        state.isle.socket_name.to_string_lossy().into_owned(),
    );
    // Qt asks once per process whether the registrar has an owner, so Isle owns it before
    // any app can start.
    let owned = runtime.block_on(async {
        let conn = zbus::Connection::session().await?;
        let owned = isle_menus::registrar::own(&conn).await?;
        zbus::Result::Ok((conn, owned))
    });
    match owned {
        Ok((conn, Ok(registrations))) => {
            state.isle.menus.conn = Some(conn);
            let watched = registrations.clone();
            let loop_ = to_loop.clone();
            runtime.spawn(async move {
                loop {
                    watched.registered().await;
                    loop_.post(|state| state.menus_registered());
                }
            });
            state.isle.menus.registrations = Some(registrations);
        }
        Ok((conn, Err(isle_menus::registrar::Taken(owner)))) => {
            state.isle.menus.conn = Some(conn);
            state.isle.menus.taken = Some(owner);
        }
        Err(err) => warn!("no menu registrar: {err}"),
    }
    // Apps that notify at start find a server, as they find the registrar.
    state.isle.load_focus(&runtime);
    state.isle.load_vpn(&runtime);
    state.game_hold_restore();
    state.focus_evaluate(focus_modes::Origin::Auto);
    let first_id = state.isle.load_notifications(&runtime);
    let served = runtime.block_on(async {
        let conn = zbus::Connection::session().await?;
        let loop_n = to_loop.clone();
        let served = isle_notifications::serve(&conn, first_id, move |incoming| {
            loop_n.post(move |state| state.notification_incoming(incoming));
        })
        .await?;
        Ok::<_, isle_bus::Error>((conn, served))
    });
    match served {
        Ok((conn, Ok(handle))) => {
            state.isle.notifications.server = Some(handle);
            std::mem::forget(conn);
            state.crash_note();
        }
        Ok((_, Err(isle_notifications::Taken))) => {
            warn!("another program serves notifications; Isle's banners will be empty")
        }
        Err(err) => warn!("no notification server: {err}"),
    }
    // Players, games and browsers ask it to hold the screen or the computer awake from their
    // start.
    let next = state.isle.idle.next_cookie.clone();
    let saver = runtime.block_on(async {
        let conn = zbus::Connection::session().await?;
        let owned = screensaver::own(&conn, to_loop.clone(), next).await?;
        Ok::<_, zbus::Error>((conn, owned))
    });
    match saver {
        Ok((conn, owned)) => {
            if !owned.screensaver {
                warn!("another program serves org.freedesktop.ScreenSaver");
            }
            if !owned.power_management {
                warn!("another program serves org.freedesktop.PowerManagement");
            }
            let (loop_s, events) = (to_loop.clone(), state.isle.events.clone());
            let pm = owned.power_management;
            runtime.spawn(worker::supervise("screensaver", move || {
                screensaver::follow(conn.clone(), loop_s.clone(), events.clone(), pm)
            }));
        }
        Err(err) => warn!("no ScreenSaver or PowerManagement interface: {err}"),
    }
    // gnome-keyring, gcr's SSH agent and pinentry ask Isle's prompter, never gcr's own.
    let keyring = runtime.block_on(async {
        let conn = zbus::Connection::session().await?;
        let owned = keyring::own(&conn, prompts::PromptClient(to_loop.clone())).await?;
        Ok::<_, zbus::Error>((conn, owned))
    });
    match keyring {
        Ok((conn, true)) => std::mem::forget(conn),
        Ok((_, false)) => warn!("another program serves the keyring's prompts"),
        Err(err) => warn!("no keyring prompter: {err}"),
    }
    // Apps look for the watcher once at start, as for the registrar.
    let tray = runtime.block_on(async {
        let conn = zbus::Connection::session().await?;
        let owned = isle_tray::own(&conn).await?;
        Ok::<_, isle_bus::Error>(owned.ok().map(|host| (conn, host)))
    });
    let tray = tray.unwrap_or_else(|err| {
        warn!("no tray watcher: {err}");
        None
    });
    state.isle.services.tray_kill = Some(services::tray::start(&runtime, &to_loop, tray));
    // The portal frontend reads a backend once at its start: Isle owns the name before the
    // session's apps can start the frontend.
    *state.isle.portal_appearance.lock().unwrap() = portal::appearance_of(state.isle.shell.theme());
    state.isle.portal = portal::own(&runtime, to_loop.clone(), state.isle.portal_appearance.clone());
    let mut ready_fd = ready_fd;
    if !start_clients(&mut state, &mut ready_fd) {
        info!("Xwayland and the session's apps wait for the GPU");
    }
    run_loop(event_loop, state, ready_fd)
}

fn run_loop(
    mut event_loop: EventLoop<'static, State>,
    mut state: State,
    mut ready_fd: Option<i32>,
) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.run(None, &mut state, |state| {
        if !state.isle.clients_started {
            start_clients(state, &mut ready_fd);
        }
        // The space learns which outputs each window overlaps in its refresh, and a
        // redraw reads that.
        state.isle.space.refresh();
        state.isle.popups.cleanup();
        state.switcher_after_dispatch();
        state.mission_after_dispatch();
        state.sync_foreign_toplevels();
        state.idle_after_dispatch();
        state.restore_after_dispatch();
        // Input this iteration reaches clients before a frame is drawn, not after.
        let _ = state.isle.display_handle.flush_clients();
        state.redraw_queued();
        let _ = state.isle.display_handle.flush_clients();
    })?;
    info!("exiting");
    if let backend::Backend::Udev(udev) = &mut state.backend {
        udev.restore_gamma();
    }
    match state.isle.exit_error.take() {
        Some(err) => Err(err.into()),
        None => Ok(()),
    }
}

/// Once the GPU serves dmabufs, starts Xwayland and tells the supervisor Isle is up, so the
/// session's apps start. Clients read linux-dmabuf and syncobj once, as they start: an
/// Xwayland started before them runs without glamor and draws every X11 window and game in
/// shared memory. Returns whether that has happened.
fn start_clients(state: &mut State, ready_fd: &mut Option<i32>) -> bool {
    if state.isle.clients_started {
        return true;
    }
    if !state.backend.renders() {
        return false;
    }
    state.isle.clients_started = true;
    state.warm_up();
    if greeter::on() {
        return true;
    }
    let display = xwayland::start(state, None);
    state.isle.xdisplay = display;
    if let Some(display) = display {
        child_env::set("DISPLAY", format!(":{display}"));
    }
    // Crash records are followed in a session, or from a test's file.
    if ready_fd.is_some() || std::env::var_os("ISLE_CRASH_JOURNAL").is_some() {
        state.watch_crashes();
    }
    if let Some(fd) = ready_fd.take() {
        report_ready(fd, &state.isle.socket_name, display);
        state.start_session_when_exported();
    }
    state.start_updates();
    true
}

/// Tells the supervisor the socket is up, on the fd it named in `ISLE_READY_FD`.
fn report_ready(fd: i32, socket: &std::ffi::OsStr, display: Option<u32>) {
    use std::{io::Write, os::fd::FromRawFd};
    // Safety: the supervisor opened this fd for us alone; it is closed here.
    let mut pipe = unsafe { std::fs::File::from_raw_fd(fd) };
    let _ = writeln!(pipe, "WAYLAND_DISPLAY={}", socket.to_string_lossy());
    if let Some(display) = display {
        let _ = writeln!(pipe, "DISPLAY=:{display}");
    }
    for key in ["XCURSOR_THEME", "XCURSOR_SIZE"] {
        if let Ok(value) = std::env::var(key) {
            let _ = writeln!(pipe, "{key}={value}");
        }
    }
}
