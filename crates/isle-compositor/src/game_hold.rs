//! Game Mode holding apps back: the listed apps paused or slowed down through their systemd
//! scopes while a game is in front, the guards, and the record replayed at start
//! (`p12b-game-mode-apps.md` choices 6–14).

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use isle_state::{Domain, Loaded, StateDir};
use smithay::reexports::calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};
use tracing::{info, warn};

use smithay::{
    input::pointer::MotionEvent,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    focus::Focus,
    state::{Isle, State},
};

/// systemd's "not set" for a weight.
const UNSET: u64 = u64::MAX;
/// What `CPUWeight=idle` is over D-Bus.
const IDLE: u64 = 0;
/// The longest a systemd call may take before it counts as failed.
const CALL: Duration = Duration::from_secs(5);
/// How long a frozen scope's `cgroup.events` may take to say so after `FreezeUnit`.
const SETTLE: Duration = Duration::from_secs(1);

/// Work held until every scope is thawed (choice 11).
type Waiting = Box<dyn FnOnce(&mut State)>;

/// One scope held: what was done to it and the weight it had before.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct HeldScope {
    pub unit: String,
    pub app: String,
    pub frozen: bool,
    pub slowed: bool,
    pub weight: u64,
}

/// Every scope held, written before the first systemd call and cleared after the last.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Record(pub Vec<HeldScope>);

impl Domain for Record {
    const NAME: &'static str = "held";
    const VERSION: u32 = 1;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Pause,
    SlowDown,
}

#[derive(Clone, Debug)]
enum Step {
    Freeze,
    SlowDown,
    Release(HeldScope),
}

#[derive(Default)]
pub struct GameHold {
    /// The scopes held now, as the record has them.
    pub held: Vec<HeldScope>,
    timer: Option<RegistrationToken>,
    /// A game has been in front for the delay, and still is.
    armed: bool,
    /// A batch of systemd calls is out.
    busy: bool,
    /// A check came while a batch was out.
    again: bool,
    /// The pids playing or recording sound when last looked.
    sound: Vec<i32>,
    /// The processes in frozen scopes, from before the freeze until the thaw has answered.
    pub frozen: HashSet<i32>,
    /// Run once the release under way has answered.
    waiting: Vec<Waiting>,
    /// Counts focus requests, so a deferred one gives way to any made after it.
    pub focus_asked: u64,
}

impl GameHold {
    /// Some scope is frozen, or a freeze is under way.
    pub fn any_frozen(&self) -> bool {
        !self.frozen.is_empty() || self.held.iter().any(|h| h.frozen)
    }
}

/// A scope under `app.slice`: its unit name, directory and processes.
struct Scope {
    unit: String,
    pids: Vec<i32>,
}

/// The user manager's `app.slice`, or the test's stand-in in `ISLE_APP_SLICE`. Found from the
/// user's slice, which holds both a login's `session-N.scope` and `user@UID.service`.
fn app_slice() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("ISLE_APP_SLICE") {
        return Some(dir.into());
    }
    // Safety: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    app_slice_of(&crate::processes::cgroup_of(std::process::id())?, uid)
}

fn app_slice_of(own: &Path, uid: u32) -> Option<PathBuf> {
    let user = format!("user-{uid}.slice");
    let slice = own
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == user.as_str()))?;
    Some(slice.join(format!("user@{uid}.service")).join("app.slice"))
}

fn procs(scope: &Path) -> Vec<i32> {
    std::fs::read_to_string(scope.join("cgroup.procs"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .collect()
}

fn scopes_in(slice: &Path) -> Vec<Scope> {
    let Ok(entries) = std::fs::read_dir(slice) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let unit = e.file_name().into_string().ok()?;
            unit.ends_with(".scope").then(|| Scope {
                pids: procs(&e.path()),
                unit,
            })
        })
        .collect()
}

fn frozen_pids(held: &[HeldScope]) -> HashSet<i32> {
    let slice = app_slice();
    held.iter()
        .filter(|h| h.frozen)
        .filter_map(|h| slice.as_ref().map(|s| procs(&s.join(&h.unit))))
        .flatten()
        .collect()
}

impl Isle {
    /// Every scope holding one of `app`'s processes (choice 7).
    fn app_scopes<'a>(&self, app: &str, scopes: &'a [Scope]) -> Vec<&'a Scope> {
        let pids: HashSet<i32> = self.processes.pids(app).into_iter().collect();
        scopes
            .iter()
            .filter(|s| s.pids.iter().any(|p| pids.contains(p)))
            .collect()
    }

    /// The apps held back now and how, `pause` or `slow-down`, by app id (choice 17).
    pub fn held_back(&self) -> Vec<(String, &'static str)> {
        let mut out: Vec<(String, &'static str)> = Vec::new();
        for h in &self.game_hold.held {
            let how = if h.frozen { "pause" } else { "slow-down" };
            match out.iter_mut().find(|(app, _)| *app == h.app) {
                Some(entry) if h.frozen => entry.1 = how,
                Some(_) => {}
                None => out.push((h.app.clone(), how)),
            }
        }
        out.sort();
        out
    }

    /// `app` or the process `pid` is frozen, or a freeze of it is under way.
    pub fn app_frozen(&self, app: &str, pid: Option<i32>) -> bool {
        let hold = &self.game_hold;
        if !hold.any_frozen() {
            return false;
        }
        pid.is_some_and(|p| hold.frozen.contains(&p))
            || hold.held.iter().any(|h| h.frozen && h.app == app)
            || self
                .processes
                .pids(app)
                .iter()
                .any(|p| hold.frozen.contains(p))
    }

    /// The listed apps running with no scope of Isle's, which cannot be held back (choice 5).
    pub fn held_outside(&self) -> Vec<String> {
        let focus = &self.settings.focus;
        let scopes = app_slice().map(|s| scopes_in(&s)).unwrap_or_default();
        let mut out: Vec<String> = focus
            .game_mode_pause
            .iter()
            .chain(&focus.game_mode_slow_down)
            .filter(|app| !self.processes.pids(app).is_empty())
            .filter(|app| {
                !self
                    .app_scopes(app, &scopes)
                    .iter()
                    .any(|s| s.unit.starts_with("app-isle-"))
            })
            .cloned()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The surface under `pos` that the pointer may reach: none of a frozen app's, whose
    /// socket would fill with motion it cannot read (choice 12, Finding 12).
    pub fn pointer_under(&self, pos: Point<f64, Logical>) -> Option<(Focus, Point<f64, Logical>)> {
        let under = self.surface_under(pos)?;
        if self.game_hold.frozen.is_empty() {
            return Some(under);
        }
        let pid = match &under.0 {
            Focus::Surface(surface) => self
                .display_handle
                .get_client(surface.id())
                .ok()
                .and_then(|c| c.get_credentials(&self.display_handle).ok())
                .map(|c| c.pid),
            Focus::X11 { window, .. } => window.pid().and_then(|p| i32::try_from(p).ok()),
            Focus::Edge { window, .. } => self
                .wm
                .records
                .iter()
                .find(|r| r.id == *window)
                .and_then(|r| r.pid),
            Focus::Shell(_) => None,
        };
        (!pid.is_some_and(|p| self.game_hold.frozen.contains(&p))).then_some(under)
    }
}

fn parent_of(pid: i32) -> Option<i32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// `pid` and every ancestor of it below init.
fn with_ancestors(pid: i32, into: &mut HashSet<i32>) {
    let mut at = Some(pid);
    for _ in 0..64 {
        let Some(p) = at.filter(|p| *p > 1) else {
            break;
        };
        if !into.insert(p) {
            break;
        }
        at = parent_of(p);
    }
}

impl State {
    /// Replays a record a crash left: every scope in it thawed and its weight put back.
    pub fn game_hold_restore(&mut self) {
        let dir = StateDir::new(StateDir::default_dir());
        let (record, loaded) = dir.load::<Record>();
        if !matches!(loaded, Loaded::Read | Loaded::Missing) {
            warn!(?loaded, "held");
        }
        if record.0.is_empty() {
            return;
        }
        info!(scopes = record.0.len(), "thawing what a crash left held");
        let steps = record
            .0
            .iter()
            .map(|h| (h.unit.clone(), Step::Release(h.clone())))
            .collect();
        self.isle.game_hold.held = record.0.clone();
        self.game_hold_run(record.0, Vec::new(), steps);
    }

    /// Ends the hold and runs `then` once every held scope is released (choice 11); at once
    /// when nothing is frozen. The hold starts again after the delay if a game is still in
    /// front.
    pub fn game_hold_release_then(&mut self, then: impl FnOnce(&mut State) + 'static) {
        if !self.isle.game_hold.any_frozen() {
            return then(self);
        }
        info!("releasing what Game Mode holds first");
        self.isle.game_hold.armed = false;
        self.isle.game_hold.waiting.push(Box::new(then));
        self.game_hold_check();
    }

    /// Runs what waited on a release, once no batch of calls is out.
    fn game_hold_settle(&mut self) {
        if self.isle.game_hold.busy {
            return;
        }
        for then in std::mem::take(&mut self.isle.game_hold.waiting) {
            then(self);
        }
    }

    /// Looks again at what should be held, after the front, Focus, sound or settings change.
    /// Mission Control, the lock and the session's end hold nothing back.
    pub fn game_hold_check(&mut self) {
        let front = self.front();
        let wanted = front.game
            && self.isle.game_mode_active()
            && self.isle.mission.is_none()
            && !self.isle.lock.locked
            && self.isle.session.ending.is_none();
        let hold = &mut self.isle.game_hold;
        if !wanted {
            hold.armed = false;
            if let Some(token) = hold.timer.take() {
                self.isle.loop_handle.remove(token);
            }
        } else if !hold.armed && hold.timer.is_none() {
            let ms = self.isle.shell.theme().tokens.timing_game_hold_ms;
            self.isle.game_hold.timer = self
                .isle
                .loop_handle
                .insert_source(
                    Timer::from_duration(Duration::from_millis(ms.into())),
                    |_, _, state| {
                        state.isle.game_hold.timer = None;
                        state.isle.game_hold.armed = true;
                        state.game_hold_check();
                        TimeoutAction::Drop
                    },
                )
                .ok();
        }
        if self.isle.game_hold.held.is_empty() && !self.isle.game_hold.armed {
            return self.game_hold_settle();
        }
        if self.isle.game_hold.busy {
            self.isle.game_hold.again = true;
            return;
        }
        let desired = if self.isle.game_hold.armed {
            self.game_hold_desired(front.app.as_deref())
        } else {
            HashMap::new()
        };
        self.game_hold_apply(desired);
        self.game_hold_settle();
    }

    /// Sound started or stopped somewhere: a check if the set of pids changed.
    pub fn game_hold_sound(&mut self) {
        let audio = &self.isle.services.audio.state;
        let mut pids: Vec<i32> = audio
            .playing
            .iter()
            .chain(audio.recording.iter())
            .filter_map(|s| s.pid)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        if pids != self.isle.game_hold.sound {
            self.isle.game_hold.sound = pids;
            self.game_hold_check();
        }
    }

    /// Tells the services and the pointer which processes are frozen. The pointer is moved
    /// on the spot, so it leaves a window before the freeze and enters it once thawed.
    fn game_hold_frozen(&mut self, pids: HashSet<i32>) {
        if pids == self.isle.game_hold.frozen {
            return;
        }
        isle_bus::set_frozen(pids.iter().filter_map(|p| u32::try_from(*p).ok()).collect());
        self.isle.game_hold.frozen = pids;
        let Some(pointer) = self.isle.seat.get_pointer() else {
            return;
        };
        if pointer.is_grabbed()
            || self.isle.lock.locked
            || self.picking()
            || self.mission_reads_input()
        {
            return;
        }
        let location = pointer.current_location();
        let under = self.isle.pointer_under(location);
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        pointer.frame(self);
    }

    /// Each scope to hold, its app and how, by the lists and the guards (choice 10).
    fn game_hold_desired(&self, focused: Option<&str>) -> HashMap<String, (String, How)> {
        let mut out = HashMap::new();
        let Some(slice) = app_slice() else {
            return out;
        };
        let scopes = scopes_in(&slice);
        let mut protected = HashSet::new();
        with_ancestors(std::process::id() as i32, &mut protected);
        for r in self.isle.wm.records.iter().filter(|r| r.game) {
            if let Some(pid) = r.pid {
                with_ancestors(pid, &mut protected);
            }
        }
        let focus = &self.isle.settings.focus;
        let listed = focus
            .game_mode_pause
            .iter()
            .map(|a| (a, How::Pause))
            .chain(focus.game_mode_slow_down.iter().map(|a| (a, How::SlowDown)));
        let mut seen = HashSet::new();
        for (app, how) in listed {
            if !seen.insert(app.clone()) || Some(app.as_str()) == focused {
                continue;
            }
            let mine = self.isle.app_scopes(app, &scopes);
            if !mine.iter().any(|s| s.unit.starts_with("app-isle-")) {
                continue;
            }
            if mine
                .iter()
                .any(|s| s.pids.iter().any(|p| protected.contains(p)))
            {
                info!(app, "not held: it holds a game or Isle");
                continue;
            }
            let all: HashSet<i32> = mine.iter().flat_map(|s| s.pids.iter().copied()).collect();
            let sounding = self.isle.game_hold.sound.iter().any(|p| {
                all.contains(p) || self.isle.processes.app_of_tree(*p).as_deref() == Some(app)
            });
            let how = if how == How::Pause && sounding {
                How::SlowDown
            } else {
                how
            };
            for s in mine {
                out.insert(s.unit.clone(), (app.clone(), how));
            }
        }
        out
    }

    fn game_hold_apply(&mut self, desired: HashMap<String, (String, How)>) {
        let held = self.isle.game_hold.held.clone();
        let mut steps = Vec::new();
        let mut after = Vec::new();
        for h in &held {
            match desired.get(&h.unit) {
                None => steps.push((h.unit.clone(), Step::Release(h.clone()))),
                Some((_, How::Pause)) if !h.frozen => {
                    steps.push((h.unit.clone(), Step::Freeze));
                    after.push(HeldScope {
                        frozen: true,
                        ..h.clone()
                    });
                }
                Some(_) => after.push(h.clone()),
            }
        }
        let mut units: Vec<&String> = desired.keys().collect();
        units.sort();
        for unit in units {
            if held.iter().any(|h| &h.unit == unit) {
                continue;
            }
            let (app, how) = &desired[unit];
            let pause = *how == How::Pause;
            steps.push((
                unit.clone(),
                if pause { Step::Freeze } else { Step::SlowDown },
            ));
            after.push(HeldScope {
                unit: unit.clone(),
                app: app.clone(),
                frozen: pause,
                slowed: !pause,
                weight: UNSET,
            });
        }
        if steps.is_empty() {
            return;
        }
        // While the calls run, the record holds both what is being released and what is new.
        let mut before = after.clone();
        before.extend(steps.iter().filter_map(|(_, s)| match s {
            Step::Release(h) => Some(h.clone()),
            _ => None,
        }));
        self.game_hold_run(before, after, steps);
    }

    /// Writes `before`, makes the calls on the worker, then writes what stands.
    fn game_hold_run(
        &mut self,
        before: Vec<HeldScope>,
        after: Vec<HeldScope>,
        steps: Vec<(String, Step)>,
    ) {
        let (Some(runtime), Some(to_loop)) = (self.isle.worker.clone(), self.isle.to_loop.clone())
        else {
            return;
        };
        self.isle.game_hold.busy = true;
        // Before the first freeze, and until the last thaw has answered.
        self.game_hold_frozen(frozen_pids(&before));
        runtime.spawn(async move {
            let stands = act(before, after, steps).await;
            to_loop.post(move |state| {
                state.game_hold_frozen(frozen_pids(&stands));
                let shown = state.isle.held_back();
                state.isle.game_hold.held = stands;
                if state.isle.held_back() != shown {
                    state.isle.notify(crate::worker::Event::FocusChanged);
                }
                state.isle.game_hold.busy = false;
                if std::mem::take(&mut state.isle.game_hold.again) {
                    state.game_hold_check();
                }
                state.game_hold_settle();
            });
        });
    }
}

async fn act(
    mut before: Vec<HeldScope>,
    mut after: Vec<HeldScope>,
    steps: Vec<(String, Step)>,
) -> Vec<HeldScope> {
    let dir = StateDir::new(StateDir::default_dir());
    let conn = match isle_bus::session().await {
        Ok(conn) => Some(conn),
        Err(err) => {
            warn!("no session bus for systemd: {err}");
            None
        }
    };
    // A slowed scope's weight is read first, so the record can put it back.
    if let Some(conn) = &conn {
        for (unit, step) in &steps {
            if matches!(step, Step::SlowDown) {
                let weight = read_weight(conn, unit).await.unwrap_or(UNSET);
                for h in before
                    .iter_mut()
                    .chain(after.iter_mut())
                    .filter(|h| &h.unit == unit)
                {
                    h.weight = weight;
                }
            }
        }
    }
    if let Err(err) = dir.save(&Record(before)) {
        warn!("could not write what Game Mode holds, holding nothing: {err}");
        return Vec::new();
    }
    let mut kept = Vec::new();
    for (unit, step) in steps {
        let Some(conn) = &conn else {
            if let Step::Release(h) = step {
                kept.push(h);
            }
            continue;
        };
        let result = match &step {
            Step::Freeze => freeze(conn, &unit).await,
            Step::SlowDown => set_weight(conn, &unit, IDLE).await,
            Step::Release(h) => {
                let mut r = Ok(());
                if h.frozen {
                    r = call(conn, "ThawUnit", &(unit.as_str(),)).await;
                }
                if h.slowed && r.is_ok() {
                    r = set_weight(conn, &unit, h.weight).await;
                }
                r
            }
        };
        match (&step, result) {
            (Step::Release(h), Err(err)) if !gone(&err) => {
                warn!(unit, "could not release, kept for the next try: {err}");
                kept.push(h.clone());
            }
            (Step::Release(_), _) => info!(unit, "released"),
            (_, Err(err)) => {
                warn!(unit, ?step, "could not hold back: {err}");
                for h in after.iter_mut().filter(|h| h.unit == unit) {
                    match step {
                        Step::Freeze => h.frozen = false,
                        _ => h.slowed = false,
                    }
                }
                after.retain(|h| h.frozen || h.slowed);
            }
            (_, Ok(())) => info!(unit, ?step, "held back"),
        }
    }
    after.extend(kept);
    if let Err(err) = dir.save(&Record(after.clone())) {
        warn!("could not write what Game Mode holds: {err}");
    }
    after
}

/// `FreezeUnit`, then the scope's `cgroup.events` read until it says `frozen 1`; a scope that
/// does not settle is thawed and counts as not held (choice 8).
async fn freeze(conn: &zbus::Connection, unit: &str) -> Result<(), isle_bus::Error> {
    call(conn, "FreezeUnit", &(unit,)).await?;
    let Some(events) = app_slice().map(|s| s.join(unit).join("cgroup.events")) else {
        return Ok(());
    };
    let until = tokio::time::Instant::now() + SETTLE;
    loop {
        // A scope whose file cannot be read is taken at systemd's word.
        let Ok(text) = tokio::fs::read_to_string(&events).await else {
            return Ok(());
        };
        if text.lines().any(|l| l.trim() == "frozen 1") {
            return Ok(());
        }
        if tokio::time::Instant::now() >= until {
            let _ = call(conn, "ThawUnit", &(unit,)).await;
            return Err(format!("{unit} did not freeze").into());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A unit that no longer exists has nothing left to release.
fn gone(err: &isle_bus::Error) -> bool {
    let text = err.to_string();
    text.contains("not loaded") || text.contains("NoSuchUnit")
}

async fn call<B>(conn: &zbus::Connection, method: &str, body: &B) -> Result<(), isle_bus::Error>
where
    B: serde::Serialize + zvariant::DynamicType,
{
    tokio::time::timeout(
        CALL,
        conn.call_method(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            method,
            body,
        ),
    )
    .await
    .map_err(|_| format!("{method} took too long"))??;
    Ok(())
}

async fn set_weight(
    conn: &zbus::Connection,
    unit: &str,
    weight: u64,
) -> Result<(), isle_bus::Error> {
    let props = vec![("CPUWeight", zvariant::Value::U64(weight))];
    call(conn, "SetUnitProperties", &(unit, true, props)).await
}

async fn read_weight(conn: &zbus::Connection, unit: &str) -> Result<u64, isle_bus::Error> {
    let reply = tokio::time::timeout(
        CALL,
        conn.call_method(
            Some("org.freedesktop.systemd1"),
            "/org/freedesktop/systemd1",
            Some("org.freedesktop.systemd1.Manager"),
            "GetUnit",
            &(unit,),
        ),
    )
    .await
    .map_err(|_| "GetUnit took too long")??;
    let path: zvariant::OwnedObjectPath = reply.body().deserialize()?;
    let reply = tokio::time::timeout(
        CALL,
        conn.call_method(
            Some("org.freedesktop.systemd1"),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.systemd1.Scope", "CPUWeight"),
        ),
    )
    .await
    .map_err(|_| "reading CPUWeight took too long")??;
    let value: zvariant::OwnedValue = reply.body().deserialize()?;
    Ok(u64::try_from(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_slice_is_found_from_a_login_session_and_from_the_user_manager() {
        let want = Path::new("/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/app.slice");
        let session = Path::new("/sys/fs/cgroup/user.slice/user-1000.slice/session-66.scope");
        assert_eq!(app_slice_of(session, 1000).as_deref(), Some(want));
        let unit = want.join("app-isle-kitty-1.scope");
        assert_eq!(app_slice_of(&unit, 1000).as_deref(), Some(want));
        assert_eq!(app_slice_of(Path::new("/sys/fs/cgroup/system.slice/x.service"), 1000), None);
    }
}
