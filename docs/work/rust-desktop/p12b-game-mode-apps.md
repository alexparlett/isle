# P12b · Game Mode holds apps back

Planned 2026-12-07 and approved the same day. 12b.1's probes done
2026-12-07 (Findings 7–11); choices 3, 7–10 and 12 revised by them and
accepted by the user the same day.

While a game is in front, Isle already holds the performance profile, turns
night light off, holds banners and keeps the screen awake. Everything else
the user has open keeps running at full weight: a browser with forty tabs,
a chat client, a mail app. On a Mac nothing more is offered; on Linux each
app Isle starts already runs in a systemd scope of its own (B55), so Isle
can make an app step back with one call: lower its CPU weight, or freeze
it until the game is no longer in front.

P12b gives each app a setting for while a game is in front: Leave running
(the default), Run in the background, or Pause. It builds `gaming.md` Game
Mode rules 11 to 14, added 2026-12-06 from a read of NFUA OS, which does
this (`docs/research/rust-desktop/nfua-os.md`).

What it must get right: nothing the game needs is ever frozen or lowered;
a frozen app is never thrown off the display server or the bus because it
stopped reading; switching to a paused app never shows it hung; and a crash
of Isle never leaves an app frozen.

## What it answers to

- Decisions: B9 (nothing blocking on the loop), B10 (state over Isle's
  D-Bus interface), B11 (service crates), B27 (settings through the store),
  B30 (Game Mode is the Gaming Focus), B46 (a game is a flag on the window's
  record), B55 (apps known by their processes and scopes), B64 (Focus is
  one pure function).
- Intent: `gaming.md` Game Mode rules 4, 10 and 11–14 with their open
  points; `apps.md` Settings › Focus.
- P1: `p1/structure/focus.md` (Game Mode's page), `p1/structure/settings.md`
  (Focus), `p1/structure/switcher.md`.
- Earlier packets: P7 (the process registry and launched scopes), P8 (Game
  Mode as a Focus, its profile hold), P12 (game detection, launcher
  ancestry), P13 (Settings › Focus).
- v1: none; v1 never held apps back.
- Evidence: `nfua-os.md` §Game Mode tiers; this sheet's Findings.

## Findings

Read 2026-12-07 against the code and the host.

1. **Launched apps are scopes.** `launch.rs` starts every app, Login Item
   and restored app through `systemd-run --user --scope` as
   `app-isle-<app>-<n>.scope` under `app.slice`, and `processes.rs` keeps
   each scope's cgroup directory against its app. An app started by D-Bus
   activation, or from a terminal, has no scope of Isle's.
2. **A game runs in its launcher's scope.** Steam started by Isle is
   `app-isle-steam-….scope`, and every game it starts is a child in that
   cgroup. Freezing Steam's scope freezes the game.
3. **systemd 262 on the host serves `FreezeUnit`, `ThawUnit` and
   `SetUnitProperties`** on the user manager. The user manager is delegated
   `cpu memory pids`; `app.slice` enables only `memory pids` until a unit
   sets a CPU weight, which systemd then enables. The cgroup v2 freezer is
   not a controller and needs no delegation; `cgroup.events` says
   `frozen 1` once every process has stopped.
4. **A client that stops reading is disconnected.** wayland-backend 0.3.17
   writes events into a buffer capped at 4 KiB and flushes it to the
   socket; when the kernel's send buffer (212992 bytes by default here) is
   also full, `write_message` fails and the client is killed with
   `ConnectionClosed` (`rs/server_impl/client.rs` `send_event`). A frozen
   app is therefore safe only while Isle sends it less than about 200 KiB.
   Isle pings a client on activation and close, never on a timer
   (`wm/apps.rs`), so no ping is sent to a frozen app while it stays in the
   background.
5. **The host's processor is one CCD** (Ryzen 7 9800X3D, 8 cores, one
   96 MiB L3). Giving the game cores of its own, as NFUA does, buys nothing
   here.
6. **`isle-audio` lists each playing and recording stream with its pid**
   (`Stream.pid`), corked streams left out.

From 12b.1's probes in the VM (PipeWire 1.6.11, systemd 262), 2026-12-07:

7. **A frozen app is sent nothing.** Firefox and Chromium frozen for
   thirty-three minutes behind a game in front, with the pointer moving
   every ten seconds, a notification every two minutes, the clipboard
   changed every three and Spotlight opened and closed every five: the
   unread bytes on each one's Wayland socket stayed at 0 in every sample
   (`ss -x`, every ten seconds), both stayed connected, and both drew and
   answered pings at once when thawed. Choice 12 has nothing to hold back
   today; it stays as a guard with a test.
8. **Chromium and Electron move their main process out of Isle's scope.**
   At start the browser process asks systemd for a scope of its own,
   `app-org.chromium.Chromium-<pid>.scope`, and moves itself into it; its
   renderers, GPU process and crash handlers stay in Isle's
   `app-isle-chromium-….scope`. On the host Claude (`app-com.anthropic.Claude-<pid>.scope`)
   and Proton Mail (`app-proton\x2dmail-<pid>.scope`) do the same. Freezing
   Isle's scope alone froze the renderers and left the process that holds
   the Wayland connection running. So an app is held back by every scope
   holding one of its processes: Isle's, and the one it made for itself,
   found by the process registry (`app_of_tree`) and the pid's cgroup.
9. **Freezing a sound app stalls only its own stream.** Two `pw-cat`
   streams and a `pacat` stream playing; one frozen for fifteen seconds:
   its node counted errors (352, then 1008 when thawed), the other stream
   and the output device counted none, and the frozen stream played again
   once thawed. A frozen PulseAudio client's stream drained without
   errors. Choice 9's rejected reason does not hold; what remains is the
   user's own sound stopping.
10. **The weight round-trips over D-Bus.** `SetUnitProperties(runtime,
    CPUWeight=0)` gives `CPUWeight=idle`, `cpu.idle` 1, and enables the
    `cpu` controller on `app.slice`; `CPUWeight=2^64-1` gives back
    `[not set]` and systemd disables the controller again. Launched scopes
    start `[not set]`.
11. **A frozen app's bus names hang their callers.** A `GetAll` on frozen
    nm-applet's tray item ran to the caller's 30 s timeout. `isle-tray`
    and `isle-media` read every item and player one after another with
    zbus's default 25 s timeout and no limit of their own, so one frozen
    tray item or player holds back every other item's update for as long
    as it is frozen. The calls are on the worker, so no frame waits.

## Choices this plan makes

### Scope

1. **A packet of its own, P12b,** after P12 in the roadmap. Instant replay,
   the other addition of 2026-12-06, waits for its own packet.
2. **P12b holds:** the per-app setting and its two actions; the guards;
   the record and the thaw at start; Settings' rows; Game Mode's D-Bus
   state and `isle focus` listing what is held back.
3. **Left out:** giving the game cores of its own (Finding 5); IO weight,
   since `io` is not delegated to the user manager; holding back an app
   with no scope of Isle's (Finding 1), which Settings shows but cannot
   choose; SIGSTOP for processes outside a scope. An app's own scopes,
   the ones Chromium and Electron make for their main process (Finding 8),
   are in: they are held back with Isle's scope or the hold does nothing.

### The setting

4. **Three choices per app, two lists in settings.**
   `focus.game-mode-background` and `focus.game-mode-pause`, app ids, both
   empty by default. An app in neither is Leave running. An app is in at
   most one; writing it to one removes it from the other.
5. **The picker refuses what cannot be held back:** apps marked as games
   (`windows.games`), Steam, Heroic, Lutris and gamescope, Isle's own
   helpers, and apps with no `.desktop` entry. Apps Isle did not launch
   into a scope stay listed but are greyed with "Open {app} from Isle to
   hold it back." while it runs outside one.

### Acting

6. **When.** Held-back apps act once a game window has been in front for
   a token's time (`game-mode.hold-delay`, a few seconds) and only while a
   game window is in front; a manual Gaming Focus with no game holds
   nothing back. They are released at once when no game window is in
   front, Game Mode off by hand over the game included. A Cmd+Tab out and
   back within the delay never freezes.
7. **Run in the background** sets `CPUWeight=idle` on each of the app's
   scopes through `SetUnitProperties(runtime)`; releasing sets the weight
   back to what it was read as before, `2^64-1` for a scope that had none
   (Finding 10). An app's scopes are Isle's `app-isle-*.scope` and every
   other scope under `app.slice` holding a process the registry gives to
   the app (Finding 8).
8. **Pause** calls `FreezeUnit` on each of the app's scopes and checks
   `cgroup.events` for `frozen 1`; releasing calls `ThawUnit`.
9. **Pause stands down while sound plays or records.** An app with a
   stream in `isle-audio`'s `playing` or `recording` is lowered as Run in
   the background instead, and frozen when the stream ends if the game is
   still in front. Rejected: freezing it anyway, since the user's music or
   call would stop. Freezing does not disturb other streams (Finding 9).
10. **Never touched, whatever the lists say:** a scope holding the process
    of any game window or an ancestor of one (Finding 2), the scope of the
    app with keyboard focus, Isle's own processes and Xwayland, and any
    unit outside `app.slice` or not one of the app's scopes (choice 7).
    The check runs against the live cgroups at the moment of acting, not
    against the lists.
11. **Thaw comes first.** Anything that ends the hold (a switch to a paused
    app, Mission Control, a notification's action, Force Quit on it, the
    session's end, the lock) releases every held app and waits for
    `ThawUnit` to answer before the focus change or the ping it brought.
    Force Quit of a paused app thaws it, then sends SIGKILL as today.
12. **Isle sends a paused app as little as it can.** Nothing reached a
    frozen app in thirty-three minutes (Finding 7); a test keeps it so:
    while an app is frozen Isle sends it no configures, frame callbacks or
    output changes for windows not shown, and sends them once when it is
    thawed. Pings, selection offers and keyboard focus never reach it,
    since it is not in front (Finding 4).
12a. **No service waits on a held app.** `isle-tray` and `isle-media` give
    each read a limit of their own, as `isle-menus` does, and skip the bus
    names whose process Game Mode holds, reading them again when released
    (Finding 11).

### The record

13. **Written before acting.** An `isle-state` domain, `held.json`, lists
    each scope held and its previous CPU weight; it is saved before the
    first systemd call and cleared after the last release.
14. **Restored at start.** On compositor start, before Login Items, each
    scope in `held.json` that still exists is thawed and its weight put
    back, then the record is cleared. The supervisor restarting the
    compositor after a crash is such a start.

### Shown

15. **Settings › Focus › Game Mode gains "While playing"**: a list of apps
    with + and −, each row's popup choosing Run in the background or Pause,
    with the footnote "Paused apps stop until you switch to them or the
    game is no longer in front." P1's Focus page is the model; the board
    (12b.2) draws it.
16. **A paused app is not marked** in the switcher or Mission Control; its
    windows show their last frame, and choosing one releases it (choice
    11). The board shows this, and a "Paused" caption as the alternative,
    for the user's choice.
17. **Game Mode's state over D-Bus** (rule 10) gains `HeldBack`, the apps
    held and how; `isle focus` prints it.

### Proof

18. **Headless tests** in `isle-compositor` against a systemd fake in
    `isle-fakes` (the Manager's `FreezeUnit`, `ThawUnit`,
    `SetUnitProperties` and a unit's `CPUWeight`): the delay and the
    release; a game in Steam's scope never frozen; the focused app never
    frozen; a playing app lowered instead and frozen when its stream ends;
    thaw before focus; `held.json` written first and replayed at start;
    lists exclusive; a scope gone while held.
19. **Bars.** Release finishes before the switched-to window takes focus.
    A frozen app is still connected after thirty minutes of play with its
    windows on another Space. No game frame waits on a systemd call (the
    calls run on the worker, B9).
20. **The VM walk** with real input: Firefox paused with a video tab
    paused, a game (the test client marked as a game) in front for thirty
    minutes, then Cmd+Tab to Firefox, which is live at once; Firefox
    playing audio lowered and not frozen, frozen when the audio stops;
    Steam's scope never frozen with a game running in it; the compositor
    killed while Firefox is frozen and Firefox thawed when it comes back;
    `pw-top` showing no errors on other streams throughout.

## The workspace

- `isle-compositor`: `game_hold.rs` (the hold: delay, guards, actions,
  release, the record); `focus_modes.rs` calls it on Game Mode's changes;
  `wm/apps.rs` and `force_quit.rs` release before focus and before kill;
  `processes.rs` gives an app's scopes and the scope of a pid; `dbus.rs`
  `HeldBack`.
- `isle-state`: the `held` domain.
- `isle-settings`: `focus.game-mode-background`, `focus.game-mode-pause`.
- `isle-tokens`: `game-mode.hold-delay`.
- `isle-system-settings`: While playing on Focus › Game Mode.
- `isle-cli`: `isle focus` prints what is held back.
- `isle-tray`, `isle-media`: a limit per read; held names skipped.
- `isle-fakes`: a systemd Manager with units, freeze and properties.

## Phases

### 12b.0 · The note and the record

`gaming.md` Game Mode rules 11–14 revised to this sheet's choices and its
open points answered; `apps.md` Focus; `nfua-os.md` cited; the roadmap,
`state.md`, `progress.md`, README.

### 12b.1 · The probes

In the VM, before anything is built, each answer recorded in this sheet's
Findings: Firefox and an Electron app frozen for thirty minutes behind a
game with `ss -x` showing the compositor's send queue to each (choice 12
is kept or extended); a frozen app with a corked stream and with a live
one, `pw-top` on the others (choice 9); `SetUnitProperties` with
`CPUWeight` idle and back over D-Bus, read in `cpu.weight` and
`cpu.idle`; a frozen app's MPRIS and tray calls from Isle timing out on
the worker without holding anything else up. A result that breaks a choice
goes back to the user.

Done 2026-12-07: Findings 7–11. Choices that change, for the user: 3,
8 and 10 act on an app's own scopes as well (Finding 8); 9 stays for the
user's sound, not PipeWire (Finding 9); 7 resets the weight with
`2^64-1` (Finding 10); `isle-tray` and `isle-media` give each read a
limit and skip names a held app owns (Finding 11).

### 12b.2 · The board

While playing on Settings › Focus › Game Mode, its popup and footnote, a
greyed row; the switcher with a paused app unmarked and with a caption;
drawn from the tokens and published for the user's choice.

Published 2026-12-07 as `p12b/board-1.html`, waiting on the user. It
proposes naming the gentler action "Slow down", since the switcher already
marks an app with no windows "Running in background".

### 12b.3 · The hold

The systemd fake; `game_hold.rs`, the delay, guards, both actions,
release and thaw first; the record and the start. Tests.

### 12b.4 · Quiet while frozen

Choice 12's guard and its test; choice 12a in `isle-tray` and
`isle-media`. Tests.

### 12b.5 · Settings and the CLI

The two lists, the picker's refusals, the rows as the board draws them;
`HeldBack` and `isle focus`. Tests.

### 12b.6 · The bars and the walk

Choice 19's bars; choice 20's walk in the VM, the journal read after each
step.

### 12b.7 · The host and close

Package and install. With the user: a real game through Steam with
Firefox paused and the chat app in the background; Cmd+Tab to each and
back; a voice call left running; the compositor restarted from a VT with
an app paused. Then the decisions from the next free number,
ARCHITECTURE's How Focus decides extended, this sheet's outcome.

## Not in P12b

Cores of the game's own. IO weight. Apps without a scope of Isle's.
Holding apps back under a manual Gaming Focus with no game. A per-game
setting. Instant replay.

## Depends on, and feeds

- Needs P7 (the process registry, launched scopes), P8 (Game Mode as a
  Focus), P12 (game windows and launcher ancestry), P13 (Settings › Focus).
- Feeds Instant replay (`isle-record` must never be held back) and P20g
  (the audit).

## Done when

- `cargo test` passes headless for choice 18.
- Choice 19's bars hold.
- Choice 20's walk passes in the VM.
- The host run passes with the user.

## Risks

- A frozen app that receives enough events to fill its socket is
  disconnected and its windows close (Finding 4). Choice 12 and the
  thirty-minute bar are the guard; if 12b.1 shows a steady trickle Isle
  cannot hold back, Pause becomes Run in the background for Wayland apps.
- An app frozen while it owns the clipboard leaves a paste from it hanging
  until thawed; the game is in front, so the paste comes from the game.
- A frozen app's D-Bus names answer nothing until thawed: notifications'
  actions, MPRIS and tray menus time out. Those calls run on the worker
  (B9); Control Centre's media module may show a stale player meanwhile.
- A systemd call that never answers would leave a hold unreleased; each
  call has a timeout, and a release that fails is retried at the next
  focus change and at start.
