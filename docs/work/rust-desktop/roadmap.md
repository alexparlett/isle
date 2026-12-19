# Roadmap

The build order for the rust-desktop program. Each entry is a build
packet's brief: what it delivers, what it depends on, and the decisions and
intent documents it answers to. A packet is planned in detail, with its own
PRD and phases, by its own run of feature-plan when it starts, against the
code as it is then. Intent: `docs/design/` (compositor, shell, gaming,
apps, platform). Decisions: `docs/DECISIONS.md` (B1–B91).

Everything up to cut-over happened on `feature/rust-desktop` (B16); P21
moved `main` to it and removed v1, whose last state is the `v1` tag. Later
packets each go on a branch of their own off `main`.

## Before the first packet

- **The Freya fork at rc.8.** Done 2026-10-04: the user merged upstream
  v0.5.0-rc.8 into `alexparlett/freya`.

## Milestone M1: a desktop that runs in the VM

**P1 · Design.** Done 2026-10-03: `docs/DESIGN.md`, B31–B34, working files in `p1/`. A full design process for the new Isle (B3, B17), run as
its own packet with the user deciding at each gate; it is where every
presentation question in the intent docs is answered (each doc's "For the
design process" list, and B24). Its stages:

1. **Research.** macOS as it is today (macOS 27, Apple's HIG), the
   desktops worth learning from, v1's lessons about its own surfaces, and
   the user's taste and daily use, gathered by asking.
2. **Structure.** For every surface (island, menu bar, Control
   Centre, Notification Centre and widgets, Spotlight, switcher, Mission
   Control, lock and greeter, prompts, capture, title bars and app
   toolbars, OSDs): what it is for, its content, its states, what wins
   when things compete for the same place.
3. **Directions.** Two or three distinct visual directions as mock-ups of
   the same few surfaces; the user picks one or combines.
4. **System.** Principles, materials (glass, blur, depth), typography,
   colour, spacing, radii and motion as `tokens.kdl`; the component set
   the shell and the apps share.
5. **Surfaces.** Each surface designed in the chosen direction, with its
   states and motion; prototyped live in the Freya preview mode once P3
   provides it.
6. **Review.** Critique, accessibility (contrast, keyboard, reduced
   motion) and copy; `DESIGN.md` written as the record.

Runs beside P2 and P3. Surfaces are built from P4 onwards against its
output; a surface whose design is not done is built as structure only.
Intent: shell.md, apps.md, compositor.md, gaming.md.

**P2 · Compositor core.** Done 2026-10-04: `p2-compositor.md`, B35 and B36. The Cargo workspace; the pinned Smithay fork (B6);
udev/DRM and winit backends; libinput; outputs with hotplug, scale and the
KVM lessons; xdg-shell and layer-shell; the calloop loop, service worker,
watchdog and session supervisor (B9); the settings store and its D-Bus
interface (B10) with `settings.kdl`, per-app sections and writes refused
while it does not parse (B27), and the state store; the `isle` CLI and the
test interface; the NVIDIA VRAM profile. Ends booting in the VM with a
terminal open. Intent: compositor.md, platform.md.

**P3 · Shell runtime.** Done 2026-10-04: `p3-shell-runtime.md`, B37–B39. The Freya embedding from the spike, moved into the
fork as a crate: surface hosting on the compositor's GL context, input,
the accessibility tree, panic boundaries per surface, compositor-driven
transitions, the Skia cache cap, live `tokens.kdl`; and a preview mode that
runs a surface in `freya-winit` with hot reload, to win back design
iteration (B7's condition). Depends on the fork at rc.8. Intent: shell.md.

**P4 · Windows.** Done 2026-10-05: `p4-windows.md`, B40–B43. Stacking with snapping and the ultrawide zones (B8);
app-centric switching mechanics and hide-on-last-close policy, with Cmd+Q
quitting keep-running apps (B20, B30); minimise, maximise, full-screen
Spaces, window places; server-side title bars drawn in Freya (B25); the
Xwayland window manager with v1's X11 lessons (B5). Intent: compositor.md.

**P5 · Keyboard.** Done 2026-10-05: `p5-keyboard.md`, B44–B46. Per-device profiles and the Mac preset in the
compositor, with the Alt and Super swap on PC keyboards on by default
(B30); Cmd translation with per-app exceptions, off in games and under
shortcuts-inhibit (B21); the default shortcut set. Retires xremap. Intent:
compositor.md.

**P6 · Island and menus.** Done 2026-10-07, its host run waived:
`p6-island-and-menus.md`, B47–B52. The island on every screen (B18): the clock,
the status glyphs, live activity as P1 designs it (B24), and Control
Centre's panel opening from it, whose modules and tray fill in with P8.
The menu bar on demand from the top edge and Ctrl+F2, with the three menu
sources and the registrar owned from session start, the fallback app menu
and menu search. The wallpaper. Intent: shell.md, platform.md,
compositor.md.

**P7 · Switcher and launching.** Done 2026-10-07: `p7-switcher.md`, B53–B57. Cmd+Tab and Cmd+` (B20), the switcher's
cards carrying what a Dock would (B19): badges, progress, attention, and
hidden, minimised and background marks. Launching from Spotlight's Apps
grid with its favourites row is built with Spotlight in P10. Intent:
shell.md.

**P8 · Services, notifications and Control Centre.** Done 2026-10-07:
`p8-services.md`, B60–B65, B11 revised. The zbus service
crates (B11): network, Bluetooth, power, audio through pipewire-pulse,
media, disks; the notification server and tray (B12); notification
banners, OSDs and Control Centre as P1 designs them (B24); Focus modes
(B30), Game Mode among them with its chord and the profile hold;
Notification Centre's notifications, moved from P17 at P8's review, its
agenda waiting for calendars. Intent:
platform.md, shell.md.

**P9 · Lock and prompts.** Done 2026-10-09: `p9-lock-and-prompts.md`,
B66–B72, B12 revised. The compositor's own lock with PAM in a helper
process and v1's locker lessons, with no ext-session-lock served (B28); the
polkit agent, keyring prompter and NetworkManager secret agent (B12) and
the Bluetooth pairing agent (B28) with their dialogs, behind the Wi-Fi and
Bluetooth rows that fail in P8 for want of them; idle, dim and DPMS, with
idle and the lock among the holds on banners; the session's end and Force
Quit. Fingerprint waits for a reader.
Intent: shell.md, platform.md, compositor.md.

**P10 · Spotlight.** Done 2026-10-09: `p10-spotlight.md`, B73–B79. Launcher with apps, the Apps grid with its favourites
(B19), windows, settings, the front app's menu items (B18), actions and
v1's prefixes and sources. Games: the rest of `gaming.md`'s Game library on
P7's `isle-games` (Heroic, Lutris, gamescope's game, launching through the
launchers, B56), and badges on the Apps grid's tiles from `Windows1.Apps`.
Clipboard history and emoji, moved from P20 at P10's review; the vault stays
with the providers in P20.
Intent: shell.md, gaming.md, platform.md.

**P11 · Capture and portals.** Done 2026-10-09: `p11-capture.md`, B80–B85.
The screenshot tool with its freeze, toolbar, thumbnail, colour pick and
recording through `isle-record`; PipeWire streams from the compositor;
`isle-portal` with ScreenCast and its picker, Screenshot, Access, Settings and
Inhibit; ext-image-copy-capture with ext-foreign-toplevel-list; the picker a
sheet on the asking window through xdg-foreign. Brief: `xdg-desktop-portal-isle` (B13), a bus name
on the compositor's service worker (B26): ScreenCast and Screenshot with
PipeWire streams from the compositor and the shell's picker, the screenshot
tool, ext-image-copy-capture; FileChooser follows in P15. A capture of a
locked screen shows the lock and a window share holds its last frame; the
portal's Inhibit joins idle's holds (from P9). Intent: platform.md,
shell.md.

**P12 · Gaming.** Done 2026-12-03, built 2026-10-10: `p12-gaming.md`,
B86–B91. The async page flip patch on the Smithay fork and tearing
control tested on the RTX 5070 Ti (B6); VRR on while a full-screen app is
in front, with its setting (B30), and direct scanout for games; game
detection, Game Mode as the automatic Gaming Focus and the escape set of
chords over a game (B30); Steam, its Big Picture as a full-screen game
(B22), and nested gamescope. Game Mode as the Gaming Focus came in P8
(B64); P12 refines game detection. Night light, the colour transform on each
output (GAMMA_LUT or a shader), with Control Centre's Night Light module
and Game Mode turning it off (given here at P8's review). Intent:
gaming.md, compositor.md.

**P13 · Settings, core.** Done 2026-12-03, built 2026-10-17:
`p13-settings.md`, B94–B99. Every Isle app's platform in `isle-app`;
Settings' 21 panes on the gated rows, the compositor's lights over the app,
display changes held and reverted by the compositor, the blur behind a
window, the hot-corner engine, View › Show Changed Settings. Brief:
Settings › Privacy & Security lists and revokes
the permission store's `screenshot` and `screencast` entries, as `isle portal
permissions` does since P11. The Settings app on the app conventions: displays,
sound, network, Bluetooth, keyboard and shortcuts, appearance, desktop and
hot corners, notifications, Control Centre, Focus and Game Mode, over the
settings P8 added; the modules' "Settings…" links open them. Measures an app's memory on the GPU before
B26's default is final. A display mode change reverts unless confirmed in
the Displays pane (moved from P2). Settings ships the row index Spotlight
reads (`data/settings/index.kdl`, empty since P10) and opens at a pane and
row from `isle-settings://<pane>/<row>`; Settings › Spotlight edits the
`spotlight` section (favourites, file folders, clipboard exclusions, the
web search). Settings › Displays draws each output's VRR and tearing and the
`night-light` section (schedule, from and to, warmth); Focus › Game Mode or
Windows marks an app a game or never one, as `isle windows game` does since
P12. Intent: apps.md.

## Installed beside v1

**P14a · Installed, beside Hyprland.** Done 2026-12-03, built 2026-10-19:
`p14a-session.md`, B100–B103.
P14 split at the user's choice: Isle installed and chosen at sign-in before
the parity packets, the switch after them (P14b, then split into the
greeter, P14b, and the switch, P14c). The package (`isle-git`,
a PKGBUILD from git, B29) with the six binaries, Settings in software
(B26), the session entry, `isle.portal` and `isle-portals.conf`, Settings'
desktop entry and D-Bus service file, `/usr/lib/pam.d/isle`, the NVIDIA
profile and an i2c `uaccess` rule; the binaries carrying their data and
their helpers pinned to the running build. tuigreet as greetd's greeter
until P14b, listing Hyprland and Isle. Isle beside v1: the user's
`portals.conf` (preferring Hyprland's backend, and outranking the packaged
file) becomes `hyprland-portals.conf`; xremap.service, wanted by
graphical-session.target, runs only outside Isle; the supervisor unsets
only the session variables still holding its values; the lock marker per
logind session; Isle's logs out of the path v1 writes (both found in P4's
host run). Login Items' engine over XDG autostart, launched into the
session scope. `isle setup` with check, apply and undo, and P14a's steps.
The dev loop that replaces `isle-dev-sync` for the new Isle: the checkout's
HEAD packaged and installed. Ends with the host signing into Isle from
tuigreet, and P12's and P13's host runs made on the installed build.
Intent: platform.md, compositor.md.

**P14b · The greeter.** Done 2026-12-03, built 2026-11-02:
`p14b-greeter.md`, B140–B143. Split from the switch at the user's choice
(2026-11-01) and built before the parity packets end. The compositor's
greeter mode under greetd (B26): the lock's face with its user list and
session menu, drawing the look the user's session publishes for it (where:
`session-2026.md` §1), replacing tuigreet, Hyprland still on the session
menu; greetd's PAM service as Isle's own file. The lock's field takes the
editing chords a password field takes on macOS. Intent: platform.md
Session start and greeter, compositor.md.

## Parity

**P15 · Files.** Done 2026-12-03, built 2026-10-21: `p15-files.md`. The capture thumbnail's click opens Quick Look with Markup,
and its menu gains Show in Files and Markup; FileChooser joins `isle-portal`
(both left out in P11). Finder-shaped Files with v1's browsing-engine lessons; the
Open and Save panels, handed FileChooser by the portal backend, and Quick
Look as a D-Bus service Spotlight calls, all in the Files process (B26).
Files owns `org.freedesktop.FileManager1`, which Spotlight's Show in Files and
Cmd+Return on a file already call (P10), and a search that Spotlight's "Show
all in Files" and Cmd+Y on a file reach. Intent: apps.md, platform.md.

**P16 · Mission Control.** Done 2026-12-03, built 2026-10-26:
`p16-mission-control.md`, B112–B118.
Mission Control on every screen with its Spaces bar, spread and tray, App
Exposé, Show Desktop, Mission Control's actions in the hot corners (the
engine, its four actions and Settings' Hot Corners… sheet came in P13,
B99) with mouse buttons as routes, Split View; Stage Manager as a layout
module, off by default (B25), last and cuttable to a packet of its own.
Trackpad gestures and Settings' Trackpad pane moved to the Trackpad packet
at P16's review, since the host has no trackpad. Intent: shell.md,
compositor.md.

**P15b · Files, finished.** Done 2026-12-03, planned 2026-10-26:
`p15b-files.md`. P15 was called built with Files crashing, multi-select
and Columns' Back broken and no context menus; an audit against P1's
sheets and a VM pass with real input found about 110 gaps. P15b builds
what the sheets already say, in four tiers: breaking bugs and data loss;
selection, keys, tabs, Go to Folder and context menus; the sidebar, views,
panels and jobs; the low items, cuttable to P20. Proved by real input in
the VM and a day of use on the host, closed by a walk of the sheet's
Keyboard, Pointer, Acting, States and Copy sections. Before P17. Intent:
apps.md.

**P17 · Widgets.** Done 2026-12-03, built 2026-10-28: `p17-widgets.md`,
B124–B130.
The dashboard with its twelve built-ins (the registry's QML widgets among
them), the grid editor and the gallery; `isle-providers`, one runner for
every kind, sandboxed by bubblewrap with a bus proxy and a filtering network
proxy; sources through gitoxide, Isle's index (`providers.json`) beside
v1's until P21; `isle-sysinfo`, which Monitor reuses in P19. Calendar's data
waits for P20 and System's click for P19. Brief: Notification Centre moved to P8 at its review. Widgets
where P1 places them, with the grid editor and the gallery (B24); the provider contract (B14), sandboxed with granted
permissions (B28); the isle-widgets registry as providers. Intent:
shell.md, platform.md.

**P18 · Controllers.** Planned 2026-10-29, set aside unreviewed:
`p18-controllers.md`. `isle-pads` on `evdev`, read on the service worker:
a pad is `BTN_GAMEPAD` and an axis, grouped by its HID parent, named by
BlueZ's alias or the kernel's name, virtual pads by P1's names; presence
by udev; pad input as activity at most once a second, drift and the lock
excluded; pad names on UPower's batteries, the Puck's battery through
hidraw if a probe allows (cuttable); a pad's touchpad no pointer;
Settings › Game Controllers behind a board gate, read-only, live only while
shown. Brief: pad detection and naming, batteries in Control Centre,
Settings › Controllers, idle held off by pad play (a hold on P9's idle
policy). Intent: gaming.md, apps.md.

**P19 · Monitor, Keychain, Cleaner.** Split 2026-10-29 at the user's
choice into three packets, each planned, walked and closed before the
next: Monitor first, on `isle-sysinfo`; Cleaner on `isle-fs`; Keychain
last. Research for all three in `apps-2026.md`. P18 was set aside before
it.

**P19a · Monitor.** Done 2026-12-03: `p19a-monitor.md`, B181–B184.
Activity Monitor's table by six resources over `isle-sysinfo`'s new
readers: processes keyed by pid and start time, memory as footprint,
disks, both GPUs (NVML, and DRM fdinfo with sysfs), TCP per process
through sock_diag with UDP's absence said, hwmon sensors, power without
root, Energy impact as a relative number, sleep holds from logind and the
compositor. Sampling only while shown, the compositor marking a covered or
locked window suspended and `isle_titlebar_v1` telling the app. Signals
through pidfds, another user's process through a pkexec helper under
Isle's own policy, priority with the app scope's `CPUWeight`. Inspect, the
Sensors window (cuttable), a table and a graph shared in `isle-ui`; the
`monitor` shortcut and the System widget's click. Intent: apps.md
Monitor.

**P19p · Compositor performance.** Done 2026-12-03, built 2026-10-30:
`p19p-performance.md`, evidence in `p19p-performance.md` under research.
Before P19b. The file index's watch stops rescanning itself on its own
opens; one element list per frame, with glass blurred only when its
footprint is damaged; island refreshes that redraw only on a change; the
session and its apps out of greetd's nice 16, with an ananicy rule for the
compositor; glibc's arenas capped and trimmed, Mesa's EGL vendor kept out,
the shell's image caches bounded. `Displays1.Perf` and `isle perf` keep it
measured, with bars for idle, a client at 144 Hz and an hour's memory.
Intent: compositor.md, platform.md.

**P19b · Cleaner.** Built 2026-10-31 to 11-01, the host run done:
`p19b-cleaner.md`.
`isle-scan`, a crate P20's Storage page reuses: a walk hand-rolled on
`rustix` (folders kept, allocated blocks, links once, mounts crossed by the
mount table, never `.snapshots`), v1's kinds, the rules as KDL with v1's
groups recut to P1's cards and Steam's libraries from `isle-games`,
duplicates by size, ends and BLAKE3 on idle I/O with FIEMAP's sharing.
The basket through `isle-fs`'s jobs, checked again before moving, with
one undo; the system's share through `isle-clean-helper`'s four fixed
subcommands under Isle's own policy; Untouched honest on `noatime`
disks; P19a's table, the treemap Cleaner's own. Intent: apps.md Cleaner.

**P19c · Keychain.** Done 2026-12-03: `p19c-keychain.md`, B185–B188.
`isle-secrets`, a crate P20's vault and Spotlight's `*` scope reuse: the
Secret Service through `oo7::dbus` on an encrypted session, lists without
secrets and one fetch per click, kinds by schema in code, Wi-Fi from
NetworkManager's saved networks by where each keeps its password, SSH keys
by `ssh-key` with the agent read past gcr's proxy and keys added in
process, the generator. The reveal gate is Isle's own polkit action at
`auth_self`, its grant held by Keychain and ended by idle and the lock.
Copies are marked, withdrawn and kept alive past ⌘Q until withdrawn;
Shell1 gains `Copied` for the island. A Secret Service fake with tests
that nothing is fetched and no canary leaks. Logins built as P1 draws
them though the host's keyring holds app secrets only. Intent: apps.md
Keychain.

**P20 · The rest of v1.** Split 2026-11-04 at the user's choice into
seven packets, each planned, walked and closed before the next; P20b first
at the user's word. P20h, power, added 2026-11-11 and built at once, ahead of 20b.9. P20i, X11 programs' tray icons, added 2026-12-07. P20j, installing AppImages from the Store, added 2026-12-14. General's Software Update moved to P14c, with the
update path. Intent: all.

**P20a · Windows.** Done 2026-12-03: `p20a-windows.md`, B154–B159.
The dropdown terminal declined (the user, 2026-11-04). Keep on top on
every desktop with its shortcut; picture-in-picture by title or tag,
placed at map in its corner, kept in aspect, snapping; focus by direction;
Isle's menus outside their window, drawn by the shell from the app's
DBusMenu tree (20a.1's spike chose it over windows of their own), with the
compositor's grab, so they pass the window's edge; P15b's compositor cuts
(Quick Look full screen over its caller, a panel clamped to a narrower
parent, `x11:` parents, Escape and ⌘Tab during a drag). Intent:
compositor.md, shell.md.

**P20b · Session.** Done 2026-12-03: `p20b-session.md`, B168–B171.
Restore by app and desktop at each compositor start, a crash's included,
after Login Items and never twice; the session dialog's "Reopen windows
when logging back in"; Isle's apps honouring "Close windows when quitting
an application"; "{app} quit unexpectedly." from `systemd-coredump`'s
records with Reopen and Report…; Settings › General › Login Items, Desktop's
two rows and the Apps grid's Open at login. Intent: platform.md Login Items
and session restore, compositor.md Session.

**P20c · Passwords and AutoFill.** Built 2026-12-17, the host run the
user's: `p20c-passwords.md`, B208–B212. Replaces the providers plan of 2026-12-11: at the
user's word, passwords, VPN, the phone and snapshots are Isle's own
features (P20c, P20k, P20l, P20m), and providers stay for widgets. One
vault over the keyring and Proton Pass (`pass-cli`); AutoFill as an icon
on a password or email field that speaks `text-input-v3`, its list open
under it and toggled by it (the field placed through AT-SPI), Electron
included through its IME flags, and by ⌘\, typed into any window; Proton
Pass in Keychain; Spotlight's `*`; Settings › General › Passwords.
Intent: apps.md Keychain, shell.md Spotlight.

**P20d · Calendars.** Subscriptions by link or file with their cache;
Notification Centre's agenda; the Calendar widget's data; an event's start
as a notification; Focus's "Until the end of this event"; the Calendars
pane. Intent: platform.md Calendars, shell.md.

**P20e · System panes.** Storage on `isle-scan`, Date & Time, Language &
Region, Users & Groups (with automatic login and fingerprint sign-in as
`isle setup` steps its rows call, from P14c), Login Password, Printers,
TCP/IP and DNS editing; General's provider row and bars 11 and 12 of P13.
Intent: apps.md Settings.

**P20f · On-screen keyboard.** Done 2026-12-11: `p20f-keyboard.md`,
B201–B205. A keyboard device of the engine's own on the Mac
profile, so chords and Cmd translation act as on the Mac keyboard, with
the Sticky Keys latch shared; a glass panel fitted to its keys, never
taking focus or counting as a click outside, dragged where the user wants
it with nothing reflowing; suggestions
from a shipped ranked English list, none for a password; ⌥⌘F5, Control
Centre, Spotlight and Accessibility's rows; the lock's and the greeter's
own; Sticky Keys' latched modifiers shown while it is closed, at a board.
Not shown by itself on a text field. Intent: shell.md On-screen keyboard.

**P20g · The audit.** P15b's remaining Files cuts; then a walk of
`isle-v1-inventory.md` that nothing of v1 is left, each line built, cut or
declined. P18 stays set aside and is listed, not taken in. Intent: all.

**P20h · Power.** Done 2026-12-03: `p20h-power.md`, B172–B175, sleep's
time revised by B151. `org.freedesktop.PowerManagement` served,
so Chromium's and Electron's keep-awake reach Isle; display holds and
sleep holds; sleep as idle's fourth step behind "Prevent automatic
sleeping when the display is off"; Keep Awake in Control Centre and the
island, with the display kept on or not, and `isle awake`; apps the user
lists keeping the display on; Energy's rows for wake for network access and
the power button, and what keeps the computer awake, behind a board.
Intent: compositor.md Idle, DPMS and sleep, apps.md Settings.

**P12b · Game Mode holds apps back.** Done 2026-12-10, B199 and B200, the
host run the user's own: `p12b-game-mode-apps.md`. Added
2026-12-06 from a read of NFUA OS. Each app Isle launched gets a setting
for while a game is in front: Leave running, Slow down (`CPUWeight=idle`)
or Pause (systemd's freezer), on Isle's scope and any the app made for
itself, acting after a short delay and released at once, thawed before any
focus change; never a scope holding a game or its launcher, the focused
app, or a paused app while it plays sound; a record in state thawed at
start; tray and media reads limited and held apps skipped; While playing
on Settings › Focus › Game Mode. Intent: gaming.md Game Mode 11–14,
apps.md.

**P20i · Tray icons from X11 programs.** Done 2026-12-07, the host run done:
`p20i-xembed-tray.md`, B198. Wine and Proton dock tray icons only through XEmbed
and, finding no tray, draw one of their own as a window (Battle.net on the
host). A bridge, `isle-xembed`, owns `_NET_SYSTEM_TRAY_S0` on Isle's X
display, embeds each icon out of sight and publishes it to `isle-tray` as a
StatusNotifierItem; clicks go back as X events at the item, and Wine's
own tray window is not drawn. B61 revised. Intent: platform.md the tray,
shell.md Control Centre.

**P20j · AppImages install from the Store.** Added 2026-12-14 after a
downloaded AppImage would not open; built and walked in the VM:
`p20j-appimage-install.md`, B207. The Store is the app for AppImage files:
a page read from the file without running it, Get into `~/Applications`,
Update over an older version with the old file to the Trash; an installed
image runs from Files. Intent: apps.md Files 18 and 20, Store 4.

**P20k · VPN.** Planned 2026-12-17, approved as written 2026-12-19; built and walked in the VM: `p20k-vpn.md`, B214–B219. Proton VPN
as a VPN service of `isle-network` through its CLI, its tunnel's state from
NetworkManager; Control Centre's page with countries, the island, Settings ›
VPN with Proton's options; WireGuard and OpenVPN files imported;
Spotlight's VPN actions; connecting on untrusted networks (cuttable).
Intent: shell.md Control Centre, apps.md Settings.

**P20l · Phone.** Planned 2026-12-17, for review: `p20l-phone.md`. The
phone over `kdeconnectd`'s D-Bus: its notifications with Reply, one
clipboard bridged by Isle, "Send to {phone}" in Files and files received,
its battery in Batteries, Ring, pairing in Settings › Phone, Control
Centre's Phone module; `ufw`'s profile through `isle setup`. Intent:
shell.md Control Centre, apps.md Settings.

**P20m · Snapshots.** Planned 2026-12-17, for review:
`p20m-snapshots.md`. Snapper through `snapperd` and a polkit helper: the
root's snapshots and snap-pac's pairs in Settings › General › Snapshots,
Undo Update by `snapper undochange`, the home folder kept on a timeline
with earlier versions in Files. No boot into a snapshot (systemd-boot pins
`@`). Intent: apps.md Settings, Files.

## Milestone M2: Isle replaces v1 on the host

Reached before P21 was planned: the host had been signing in to Isle daily
for weeks, P14c's switch unbuilt. P21 made it so in the repository.

**P14d · Updates.** Split from P14c at the user's word (2026-11-12). Done
2026-12-03: `p14d-updates.md`, B176–B178, revised by B149 and B150. The check on the compositor's
worker (`checkupdates`, no AUR), Isle as a paru PKGBUILD
repository so a new commit is an update; the run as `pacman -Syu` in a
transient user unit with one password, its progress in a file; Stop until
pacman starts; restart owed from the kernel, the NVIDIA module and Isle's
binaries; Control Centre's Updates module, the island's glyph, the system
menu's count and restart line, the notifications, Settings › General ›
Software Update behind a board, and `isle update`. Intent: platform.md
Updates, apps.md Settings 12.

**P14e · Store.** Done 2026-12-03: `p14e-store.md`, B147–B150, B179 and
B180. Settings › Software Update becomes the system (CachyOS
with its kernel, driver, Mesa and tools; Isle); a new app, Store, on
CachyOS Package Installer 2.0's storefront, holds apps from CachyOS,
Flathub, the AUR and AppImages, each catalogue named where you look, with
updates by catalogue and what an install brings or a removal takes said
first. Intent: platform.md Updates, apps.md.

**P21 · Cut-over.** Done 2026-12-11: `p21-cutover.md`, B16 done, B27
revised.
The host already runs the new Isle daily, so P21 goes ahead of P14c, whose
remainder moves after it with the v1 import dropped. v1's tree, greeter,
tools and units removed; `main` tagged `v1` and fast-forwarded to this
branch; `CLAUDE.md`, the README and the docs about the new Isle alone,
pointing at the tag for v1's record; the host's leftovers a checklist.

## After cut-over

**P14c · Theming and the rest of setup.** Split from P14b at the user's
choice (2026-11-01); moved after cut-over and trimmed by P21; planned
and approved 2026-12-11: `p14c-setup.md`. Installed apps themed from tokens
by a new `isle-theme` crate on the worker, live where the target allows:
GTK 4 through `gtk.css` media blocks, GTK 3 through two Isle themes over
adw-gtk3, Qt through the portal platform theme so its file dialogs reach
Files' panels, `kdeglobals`, kitty, btop, zathura, fonts, cursor and the
flags files; v1's frozen renders taken over. `isle setup` enables the gcr
SSH agent; the bootstrap command was cut by the user at the build, its
proof needing a fresh guest (the Bootstrap entry below). Autologin and fingerprint
sign-in move to P20e's Users & Groups; the keyring lines were already
shipped; no group is needed. Intent: platform.md, compositor.md.

**Bootstrap.** Started when Isle is to go on a second machine; cut from
P14c at its build. `tools/bootstrap.sh`: paru, `isle-git` from the
PKGBUILD, `isle setup` with one authorisation, proved on a freshly
provisioned guest (platform.md Packaging and setup 6, bar 12; P14c choice
16). Intent: platform.md.

**Second GPU.** Started if a screen is ever on the iGPU; from P14c at its
planning, none being. Scan-out of a second GPU's connectors (moved from
P2; `session-2026.md` §2). Intent: compositor.md.

**Trackpad.** Started when a trackpad is used; from P16 at its review.
libinput's swipe, pinch and hold events claimed or forwarded through
pointer-gestures; the desktop switch and Mission Control's opening held by
the fingers and committed by projected end (`mission-control-2026.md` §2,
§4); swipes between desktops with three or four fingers, App Exposé, Show
Desktop and the Apps view by pinch; Settings' Trackpad pane with the
touchpad's tap and scroll-method rows. The edge swipe for Notification
Centre stays out: libinput's gestures carry no position. Intent: shell.md
Mission Control 9, compositor.md Pointer 6–7.

**P22 · HDR.** Done 2026-12-03, built ahead of P14c, P20 and P21 (the
user's choice): `p22-hdr.md`, B162–B167, B23 and B91 revised, evidence in `docs/research/rust-desktop/hdr-2026.md`. Shots, streams and the colour pick from HDR outputs (P11's
are 8-bit sRGB). Night light shares the CRTC's colour pipeline with HDR
(P12 writes `GAMMA_LUT` alone). Colour management from the community Smithay fork's work
(B23): the colour-management protocol, HDR metadata to the output, SDR
content composited beside HDR, the NVIDIA colour pipeline, HDR through
nested gamescope; tested on the host's driver first. Intent:
compositor.md, gaming.md.
