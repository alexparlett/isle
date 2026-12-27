# Decisions

The record of why Isle is built the way it is. Entries are numbered B1
onwards, the numbers they were locked under in the rust-desktop program's
brainstorm (`docs/work/rust-desktop/brainstorm.md` while that program is
open). Isle v1's decisions (Hyprland and Quickshell, D1 to D91) are at
the `v1` tag in `docs/DECISIONS.md` and are cited as "v1 D55"; their lessons are
carried as requirements in `docs/design/`. Evidence for these entries is in
`docs/research/rust-desktop/`.

**B1 · Own compositor on Smithay, not a fork of an existing compositor.**
This is a project for fun and for a desktop built to its own design. A niri
fork would inherit its layout model, config, IPC and render pipeline.
Rejected: forking niri (locked into its choices), staying on Hyprland
(its crashes and churn are outside our control; see the inventory's
crash notes), keeping Quickshell as the shell (477 MB RSS measured on the
host, 2026-10-02; the user does not want it).

**B2 · v1 parity, re-planned (revised).** Every capability v1 has is in
scope; none is dropped. Each is re-designed against the north star (B17)
rather than ported, and the roadmap decides only the order. The inventory
(`isle-v1-inventory.md`) is the checklist and keeps v1's lessons. This
replaces the first answer, "clean slate", given before the north star was
stated.

**B3 · Fresh visual design.** v1's look (DESIGN.md, docs/canvas) is not
carried over; both are at the `v1` tag for reference.

**B4 · Docs as a feature-plan program.** Evidence in `docs/research/`,
intent docs in `docs/design/`, brainstorm and roadmap in
`docs/work/rust-desktop/`; ARCHITECTURE, DESIGN and DECISIONS are rebuilt
as the spine once decisions land. Rejected: the three-doc spine alone.

**B5 · Smithay's built-in X11 window manager for Xwayland.** Steam and most
games are X11; v1's hardest bugs were X11 behaviour (Motif hints,
`_NET_WM_MOVERESIZE`, untitled Steam popups) and owning the WM puts those in
our hands. It is what cosmic-comp, Otto and Pinnacle use. Rejected:
xwayland-satellite (open Steam popup and menu bugs, one on CachyOS + niri
in September 2026; X11 quirks out of our hands).

**B6 · Our own Smithay fork, pinned, carrying the async page flip PR.**
Smithay has not released since 0.7.0 (2025-06-24); every serious
compositor builds from git. Tearing (smithay#1948 async flip,
#1325 tearing-control) is not upstream; the gaming packet lands it as a
patch on the fork and tests it on the RTX 5070 Ti, with VRR (48–144 Hz on
the host monitor) covering the gap until then. Smithay's `AI.md`
discourages LLM-written contributions, so patches stay on the fork.
Rejected: upstream git with VRR only.

**B7 · Freya, through the `alexparlett/freya` fork, draws the shell and
the apps.** The shell's always-on surfaces are Freya trees drawn by Skia on
the compositor's own EGL context into textures the compositor composites;
the separate apps are Freya apps. Evidence: `shell-ui-spike.md`. On the GPU
Freya's cost barely grows with area (about 0.25 ms on the island, 1.2 ms
p95 animating a 3440×1440 launcher); it has colour emoji, font features,
transforms and group opacity. The fork (also under strata and cairn)
answers Freya's single-maintainer risk: fixes land there, and the spike's
platform glue (events, accessibility tree, futures, animation ticking, GL
state handover) becomes a crate in it rather than copied code. The fork
must first take upstream to v0.5.0-rc.8 (the spike's API; the fork is at
rc.4). Conditions: open and close transitions are animated by the
compositor, not the toolkit; Skia's resource cache is capped; a way back
to live iteration on surfaces (running one in `freya-winit` with its hot
reload) is tried early. Rejected: Slint's software renderer (best-in-class
live reload and stable, but one CPU core redraws a full-output animation at
10–20 ms a frame, and no transforms, group fades, colour emoji or font
features); an own scene graph on Skia (Otto's way: the toolkit becomes the
project); CPU-drawn textures with iced or Pango (the same area problem as
Slint).

**B8 · Stacking with snapping, layout as a per-workspace module.** Windows
float by default and open at their remembered place; drag or keys snap
them to zones designed for 3440×1440 (halves, thirds, a centred 60%, and
the space beside an existing window), with a preview while dragging.
Minimise and maximise are real states, including for X11 clients that ask
for them; picture-in-picture and the dropdown terminal are part of the
model, not rules. This is what v1 converged on through its `isle-windows`
plugin and float-everything rules (inventory §3.4: D40, D57, D91), built in
rather than patched onto a tiling compositor. Layout sits behind a trait
chosen per workspace, so other layouts (tiled, scrollable) can be added
later without touching the rest. Rejected: dynamic
tiling (v1 turned it off in practice), scrollable columns as the default
(good for terminals on an ultrawide, fights games, Steam and dialogs).

**B9 · One event loop, blocking work on a service worker.** The main thread
runs one calloop loop for Wayland, input, the Xwayland WM, every shell
surface's Freya runner and rendering, without locks (niri's model). D-Bus,
PipeWire, the app index, icon loading and file search run on a worker
thread with its own async runtime and reach the loop through calloop
channels; nothing that can block runs on the main thread. Separate apps
are separate processes. Containment: each shell surface's event handling
and drawing sits behind a panic boundary and is rebuilt if it panics; a
panicking service is restarted on the worker; a compositor-core panic ends
the session, so a small session supervisor restarts it and keeps the
crash; a watchdog logs any main-loop stall over a frame's budget.
Rejected: a render thread per output with shell state behind locks
(cosmic-comp's model), which pays off on several mixed-refresh outputs, not
on one main monitor.

**B10 · The compositor owns settings; KDL on disk; tokens reload live.**
The compositor is the one writer: a D-Bus settings interface serves the
Settings app, a CLI and the shell; it validates, applies live and writes
the file. The file is also watched, so hand edits apply live; a parse
error is shown in the shell and the last good config stays in force.
Three stores: `settings.kdl` (the user's choices, hand-editable, watched),
state (window places, launch counts, session restore: machine-written,
atomic, never watched) and `tokens.kdl` (design tokens: colour, radius,
motion, blur; watched, applied as state so every Freya surface re-renders,
which gives back live tuning of the look that B7 gives up for layout).
Installed apps are themed from the same tokens through templates, as v1
did; the template set is decided in its packet. KDL because nested binds,
rules and per-device blocks read best in it (niri's precedent). Open for
the config packet: which crate maps KDL to types and writes it back
preserving comments (`kdl` 6.7 is KDL v2 and format-preserving; `knus`
3.4, the maintained fork of niri's `knuffel`, derives types). Evidence:
`ui-and-services.md` §4. Rejected: file-only ownership (the app and the
watcher race and echo), TOML (sound, but KDL suits the nesting), RON
(unpleasant to hand-edit).

**B11 · Services are shared crates on zbus; audio through pipewire-pulse
(revised).** Service logic (NetworkManager, BlueZ, UPower, logind, MPRIS,
UDisks2, power profiles, GameMode, audio) is a set of library crates used
by the compositor's service worker (B9) and by the separate apps, which
talk to the system daemons directly. What only the desktop knows
(settings, window places, mode) comes from the compositor's D-Bus
interface. One D-Bus stack, zbus 5: proxies written for what Isle calls,
COSMIC's `dbus-settings-bindings` read as a reference; `bluer` and `mpris`
are out (libdbus). Volume, mute, default devices, streams and sounds go
over the Pulse native protocol to pipewire-pulse, spoken in Rust on the
worker through the `pulseaudio` crate's protocol layer, so volumes follow
WirePlumber's routes as pavucontrol's do; `pipewire-rs` reads the camera's
users from PipeWire's graph, with `module.rt` and `support.dbus` off. Built
in P8. This replaces `libpulse-binding`, the first answer, after Arch's
libpulse was found to link libdbus; it stays the fallback, on a thread of
its own. Isle links and loads no libdbus itself; the NVIDIA EGL driver
dlopens it, which the rule cannot cover (`services-2026.md`). Evidence:
`ui-and-services.md` §3. Rejected: a separate desktop daemon owning all
services (one more process and protocol between apps and the system),
PipeWire for volumes (a node's `channelVolumes` is not what WirePlumber's
routes do).

**B12 · The desktop takes the system's prompt and tray roles, and locks
itself (revised).** On the service worker, with every dialog drawn by the
shell: the notification server (`org.freedesktop.Notifications`, written by
hand, no crate serves it); the tray (`org.kde.StatusNotifierWatcher` and
host); the polkit agent through `/run/polkit/agent-helper.socket` (polkit
127's helper is not setuid on the host); the keyring prompter
(`org.gnome.keyring.SystemPrompter`, which gnome-keyring 50 and oo7-daemon
both call, with its `sx-aes-1` exchange); the NetworkManager secret agent
for Wi-Fi, 802.1X and VPN passwords, VPN plugins asked in their external-UI
mode; BlueZ's pairing agent, made the default. The lock screen is the
compositor's own, with PAM conversations in a helper process (B67); v1's
locker-death lessons (D15, D43) carry over as requirements. Built in P9.

**B13 · Our own portal backend; the shell draws the picker.**
`xdg-desktop-portal-isle` implements ScreenCast, Screenshot and
FileChooser as zbus interfaces (xdg-desktop-portal-cosmic's and Otto's
pattern); the compositor produces the PipeWire streams and the shell draws
the source picker. The compositor also implements ext-image-copy-capture
and ext-foreign-toplevel-list (both in Smithay) so standard capture tools
work. Window previews in the switcher and overview are drawn by the
compositor and need no capture protocol. v1's rule carries over: capture a
source only while it is visible (D55; capturing a disappearing output
crashed Hyprland). It also serves the Settings portal, listed ahead of
xdg-desktop-portal-gtk (`Settings=isle;gtk`): GTK's backend gives apps
the colour scheme and contrast but not the accent colour or reduced
motion, which Isle's adds (P1, `system/theming.md`). Rejected: mimicking
GNOME's D-Bus screencast API for
xdg-desktop-portal-gnome (its GTK picker, against B3), xdg-desktop-portal-
wlr (an external picker).

**B14 · Built-in widgets, extended by data providers.** Dashboard widgets
are Freya components compiled into the shell. Extension is v1's provider
contract: a provider is a program in any language that emits JSON into
built-in templates (card, list, graph and the like), sandboxed by being a
separate process. The isle-widgets registry carries providers instead of
QML widgets. Rejected: WASM plugins (needs a UI description protocol; a
large build for an uncertain need), built-in only (loses the registry).

**B15 · The name stays Isle.**

**B16 · Built in this repository on `feature/rust-desktop`.** The Rust
workspace grows here beside v1, which stays the daily desktop on `main`
until the new one reaches parity; v1's tree is removed when it does.
Rejected: a new repository. *Done in P21:* v1's tree removed, its last
state tagged `v1`, and `main` moved to this branch.

**B17 · North star: a macOS-style desktop on Arch (CachyOS).** Where a
choice is open, the answer is the one a Mac user expects, built for this
machine, which is used mostly for gaming and coding. B18–B21 are its first consequences.

**B18 · The island at rest, the global menu on demand (revised).** At
rest each screen shows the wallpaper and the island: v1's pill at top
centre with the clock, and a status glyph only while its state is not the
normal one (Wi-Fi only on Wi-Fi, Bluetooth only with a device connected,
sound only when muted, a VPN, Focus, a restart owed, shortcuts inhibited, a
configuration error), each settable to always or never. Hovering the island
opens Control Centre from it, as v1's panel opened, with live activities
first and other programs' tray items under its modules; a click on the
clock opens Notification Centre. Windows keep a strip along the top clear
for the island. The front app's menu bar (the system menu, the app menu,
the app's menus, Window, and Help with menu search) is macOS's
automatically hidden bar: it slides down over windows when the pointer
pushes the top edge outside the island's zone, or on Ctrl+F2, carries menus
on the left and nothing on the right, and leaves with the pointer. Menu
items are also searchable from Spotlight. Menus are collected three ways,
all of which Isle serves from session start (`macos-model.md` §1):
`com.canonical.AppMenu.Registrar` with DBusMenu (Qt, Chromium, Electron,
LibreOffice and Firefox export only while the name is owned, and Qt checks
once per process); KDE's `org_kde_kwin_appmenu` Wayland protocol (Qt 6.9+
and Chromium 137+ use it unprompted; only KWin implements it today); and
GTK's `gtk_shell1` with `org.gtk.Menus`/`org.gtk.Actions` (GtkApplication
menubars in GTK 3 and 4; libadwaita apps have none). No Rust crate reads
GTK menus, so Isle writes that client; `system-tray` covers DBusMenu.
`gtk_shell1`'s menu-bar capability makes GTK hide the in-window menubar, so
it is advertised only once the reader works. Electron on Wayland
registers a wrong window id when the KDE protocol is present (fix
unmerged), so menus are also matched to windows by the D-Bus sender's PID.
Firefox exports only with two prefs set, and Steam, Wine and games export
nothing, so the fallback app menu (About, Hide, Quit, the window list) is
the common case and gets designed as such. Structure:
`docs/work/rust-desktop/p1/structure/revision-1.md`, `island.md`,
`menu-bar.md`. Rejected: a menu bar always shown, with status items,
Control Centre and the clock on the right and the island in the notch, as
drawn for P1's gate 2 (the user preferred v1's minimal desktop, and since
most Linux apps export no menus, a bar always shown would mostly show
fallback menus); the island with no app menus at all (v1). This replaces
the first answer, that permanent menu bar.

**B19 · No Dock (revised).** Nothing at rest takes its place; each of its
duties moves to a surface that opens on demand. Launching is Spotlight and
its Apps grid, which keeps a row of favourites in the user's order;
switching is Cmd+Tab, Cmd+` and Mission Control. The switcher's cards
carry what the Dock's icons did: badges and progress (LauncherEntry),
attention (also an island event), hidden and minimised marks, and apps
running in the background after quit, which Q there stops. Minimised
windows are in App Exposé and Mission Control, and minimise shrinks the
window toward the island. The bottom edge belongs to windows. The default
hot corners are bottom left Mission Control and bottom right the Apps
grid, so the pointer alone can switch and launch. Duty by duty:
`docs/work/rust-desktop/p1/structure/dock.md`. Rejected: a Dock of pinned
and running apps with indicators, badges, progress, minimised windows,
magnification and auto-hide (Otto's `otto-dock-v1` shows the client
side), as drawn for P1's gate 2, where the user preferred v1's minimal
desktop. This replaces the first answer, "a Dock".

**B20 · App-centric windows.** Cmd+Tab switches apps, Cmd+` cycles the
front app's windows; the menu bar and switcher speak in apps; Cmd+Q
quits. An app that exits when its last window closes cannot be made to
stay (GTK and Qt apps decide that themselves), so Cmd+W on an app's last
window hides it where the app allows, and v1's "keep running" list
(inventory §3.6) becomes the per-app policy for which apps get that.
Evidence: `macos-model.md` §3. Rejected: window-centric (v1).

**B21 · Cmd everywhere.** Super acts as Cmd across the system: in
Smithay's keyboard filter the compositor translates Cmd shortcuts (copy,
paste, undo, close, quit, new tab, find and the rest) into the focused
app's own shortcuts, with per-app exceptions for terminals, browsers,
IDEs and file managers; Ctrl stays Ctrl and Option is Alt. Because the
compositor knows the physical keys it needs none of Toshy's Ctrl-to-Super
swapping, and it can withhold a translated Alt so menus do not open on
it. The exception tables are written for Isle: Toshy (GPL-3.0) and Kinto
(GPL-2.0) are the record of what apps need, not text to copy; keyd and
xremap are MIT. Translation is off in game windows and while
keyboard-shortcuts-inhibit is active (VMs, remote desktops); Isle's own
injected keys are a separate source and never translated; modifiers still
held are released before focus moves mid-chord. Tiling chords avoid Fn,
which most keyboards do not report. The per-device keyboard profiles from
v1 (the Mac preset, D7, D61) move into the compositor, which sees every key
with its device, so xremap and its silent wrong-device failure (D58) go.
Open for its packet: synthetic modifier events agreeing with the mask
(Xwayland), and text-input-v3 as a "text field focused" signal for
Cmd+arrow. Evidence: `macos-model.md` §2. Rejected: Super for desktop
actions only (v1).

**B22 · No console mode of Isle's own.** Isle's Big Picture mode is
dropped: its home, the quick menu and Guide-button handling, the pad
bridge to keys, and Isle's entries inside Steam (`shortcuts.vdf`). Steam's
Big Picture is the console experience; Isle handles it as a full-screen
game (gaming.md) and keeps controller naming, battery and the Controllers
page. An exception to B2's parity, by the user's choice.

**B23 · HDR is in scope (revised).** The host monitor (AOC U34G2G4R3)
takes HDR10 at 10 bpc, with a reported maximum content luminance of about
302 cd/m² (`smithay-and-gaming.md`). Smithay has no colour management
(PR #1143, draft since 2023); a community fork (`dividebysandwich/smithay`,
`ds-hdr-master`) carries it and is ported onto Isle's fork. Built in P22,
ahead of Isle replacing v1, since Isle already ran the host's desktop
(P14a, P14b): colour management served, HDR metadata to the output, SDR
windows and the shell composited correctly beside HDR content, nested
gamescope passing HDR through (B162–B167). NVIDIA's DRM colour pipeline is
not used (B163). NVIDIA HDR crashed KDE on a 5070 Ti with driver 595, so
P22 began with a spike on the host's driver. Revised from "after Isle
replaces v1".

**B24 · How attention is presented is the design process's call.** What
the island shows, where banners appear, the order of anything that
competes for the same place, and where v1's dashboard widgets live are
decided by the design-language packet (P1), not here. The intent docs say
only what must be possible: live activity is shown, privacy indicators
always show, notifications can be read later, widgets can be placed and
edited (v1's grid editor and gallery, v1 D24, D28–D30, D35, are kept as
capabilities). The brainstorm's proposals go to P1 as starting points:
the island for live activities and OSDs, banners top right, widgets in
Notification Centre and on the desktop with a "Show widgets" chord.

**B25 · Window chrome (revised).** Isle's own apps draw a unified toolbar
and the compositor draws the traffic lights over it, at the inset the app
names (B95). The compositor draws Mac-style server-side title bars, in
Freya, for apps that accept server-side decorations. Stage Manager comes
later as a layout module (B8), off by default; built in P16 (B116). This replaces apps drawing
their own lights, changed by the user during P13.

**B26 · Where things run (revised).** The portal backend (B13) is a bus name owned by
the compositor's service worker, as v1 owned its FileChooser (v1 D67); it
hands FileChooser to Files. The Open and Save panels and Quick Look run in
the Files process, Quick Look as a D-Bus service that Spotlight also
calls, so nothing file-browsing loads into the compositor. The greeter is
the compositor in a greeter mode under greetd, reusing the lock screen.
Apps render in software by default, Freya's GPU renderers left out of the
build: Settings idle measured 59.5 MB PSS in software and 151.6 MB on GL (debug, headless,
`p13-settings.md`), and only software passes `apps.md`'s 80 MB bar. A
`gpu` build keeps the GPU renderers behind `FREYA_RENDERER`, and no app
is planned to need it. The cost a GPU app adds is mostly its driver's
libraries, which PSS charges to the few processes that map them; its
private memory is the fairer measure of what it adds, and `apps.md` bar 2
reports both. The host's release measure confirms or reverses this. Revised in P13 from "on the GPU
by default".

**B27 · Settings in practice.** App preferences are per-app sections of
`settings.kdl`, written through the compositor (B10's one writer). A write
that arrives while `settings.kdl` does not parse is refused with a pointer
to the parse error, so a hand edit is never overwritten. *Revised in
P21:* v1's prefs, window places and launch counts are not imported. The
user had lived on the new Isle for weeks before the cut-over, so an import
would only overwrite choices made since.

**B28 · Roles and protocols, completed.** A Bluetooth pairing agent
(`org.bluez.Agent1`) joins B12's roles. `ext-session-lock` is not served:
the lock is Isle's. Layer-shell is served for other programs' overlays and
tools. Providers (B14) run sandboxed (bubblewrap or Landlock) with
declared permissions the user grants, carrying v1's trust model (v1
D28–D31).

**B29 · Delivery.** Isle ships as a PKGBUILD in this repository that builds
from git, installed with paru and updated through pacman.

**B30 · Keys and games, completed.** Cmd+Q quits, keep-running apps
included. On a PC-layout keyboard, a per-device setting swaps Alt and Super
so Cmd sits beside the space bar; it is on by default and suspended while a
game window has focus, so games get the keys as labelled. A Mac-layout
keyboard needs no swap: Cmd is Super and Option is Alt everywhere, games
included, as on macOS. While a game is in
front a fixed escape set still works (Cmd+Q, Cmd+Tab, Mission Control,
Force Quit, lock, screenshot, and ⌘\ since B211) and every other chord goes to the game; Cmd+Q
was added after the P12 host run, where a game took it and could not be
quit, and Force Quit so a game that ignores Cmd+Q's request to close can
still be ended. Focus
modes work as on macOS, with a Gaming Focus that turns on for any detected game in front,
windowed or not. VRR is on while a full-screen app is in front, with a
setting to change it.


**B31 · Frost, as data.** Isle's look is the Frost direction (P1 gate 3):
macOS 27's frosted glass in neutral cool greys, Inter, soft depth, medium
corners, critically damped motion, dark first with light fully designed.
It lives entirely in `tokens.kdl` with its schema
(`docs/work/rust-desktop/p1/system/`), checked by a contrast script that
must pass in both appearances and under Increase Contrast before a change
lands. Symbols are Phosphor, app icons Papirus, the cursor Bibata.
Rejected: Slate (solid, hairline-drawn, Geist) and Dusk (deeper glass,
warm, Figtree), drawn beside it at gate 3.

**B32 · Attention, presented.** This answers B24. The island carries live
activity in one queue (a waiting prompt, recording and sharing, a call, a
timer, media), privacy marks always and outside the queue, and every OSD;
it never shows a notification. Banners sit at the top right under the
island's strip, three at most. Notification Centre unfolds from the
island's clock with the date, month and agenda and no widgets. Widgets
live on one full-screen dashboard per screen (Ctrl+Option+Cmd+W), never on
the desktop at rest. Rejected: OSDs as macOS's capsule under a Sound item
(there is no status area to hang it from), banners at top centre (they
would cover the window in use and fight the island), widgets on the
desktop (against calm at rest).

**B33 · Glass, and where it may go.** Glass is only on the shell's
floating surfaces: the island's panels, the revealed menu bar and the
shell's menus, banners, Spotlight, the switcher and Mission Control's
bars. Windows are opaque; menus inside an app's window are its raised
surface; menus over a glass panel are solid, so glass never sits on glass.
Colour on the translucent island sits in solid wells. Every glass surface
has a solid form for Reduce Transparency and Game Mode, and the compositor
keeps a contrast floor under text-bearing glass at every Glass setting.

**B34 · Readings of the principles.** Recorded so later packets keep them:
Control Centre's modules fill with the accent when on, as "active" (P6);
title bars use their own roles rather than an app's body colour, which a
third-party app does not report; control edges and unfocused selections
sit at the Mac's contrast by default and reach 3:1 under Increase
Contrast, a deliberate departure from WCAG 1.4.11 (P1, P3); the text size
goes to 1.5× and the compositor's Zoom serves beyond.

**B35 · The compositor core's shape.** Built in P2 and kept by later
packets. Three binaries: `isle-session` (the supervisor), `isle-compositor`
(fifteen characters, so `pkill -x` and the NVIDIA application profile
match it whole) and `isle` (the CLI). One bus name,
`io.github.alexparlett.Isle`, with an object per interface family and
versioned interfaces; Isle owns no domain, and a reverse-DNS name on the
GitHub account is Flatpak's convention. The worker is a tokio runtime on its
own thread; it reaches the loop only by jobs, which fail after a second,
and services on it restart with a backoff. Frames are drawn only for
change, in niri's per-output redraw states, with frame callbacks at the
estimated vblank. The watchdog ends a dispatch stuck for ten seconds by
aborting the main thread, so the core dump holds its stack and the
supervisor starts a fresh session. State is one versioned JSON file per
domain. The supervisor exports the session through `isle-session.target`,
since `graphical-session.target` refuses a manual start. Clients draw their
own frames until P4's title bars. Rejected: one multi-call `isle` binary
(the CLI would link Smithay), `org.isle.Desktop` (a domain Isle does not
own), logging a hang without ending it (a hung desktop is no use, and the
abort keeps the evidence).

**B36 · Settings are written into the file's own text.** A Set changes
`settings.kdl` by splicing the new value's text at the old value's span,
adding a missing node inside its block at the block's indent; `kdl` 6.7
only parses. Its printer drops whitespace on a round trip (kdl-rs #178,
#179, #193; found in P2), and `knus` reads only KDL v1, which `tokens.kdl`
is not. Every byte not changed stays as the user typed it, and the result
is parsed again before it is written. Rejected: printing the parsed
document, a derive-based KDL crate.

**B37 · A shell surface is a definition hosted by the compositor.** Built
in P3 and kept by every surface after it. A surface is a `SurfaceDef` in
`isle-shell`: a name, a layer (below windows; over windows and
layer-shell's top layer; over everything a client can show), a scope (one
instance per output, or one on the main screen), whether it takes the
keyboard, its box for an output, and a tree that holds the state which
must outlive it. Each instance is a Freya tree driven through the fork's
`freya-embed`, drawn by one shared Skia context into a texture on the
compositor's context; its waker pings the loop, so nothing runs on a
timer. A closed surface mounts no content and holds no texture. Open and
close are compositor springs on the texture, and a closing surface keeps
its last frame until its exit ends. A surface that takes keys takes the
keyboard and gives it back before its actions run. Every call into a
tree sits behind a panic boundary that rebuilds it with the same id; the
sixth panic in a minute turns it off until `isle shell restart`. Rejected:
shell surfaces as layer-shell clients (B7), a Runner kept across a panic
(Freya's cells may be left borrowed), surfaces ticked on a timer (the
spike's 50 ms poll broke idle).

**B38 · Tokens are typed from the shipped file.** `isle-tokens`' build
script types every token of `data/tokens/tokens.kdl` as a field, by the
units rules in `schema.md`, so no token is declared twice and a shipped
token cannot be missing. The user's `tokens.kdl` lies over the shipped file
by path; a token the shipped file lacks is ignored with a warning, and a
file that does not parse, has a value of the wrong kind or a newer version
is refused with its place while the last good tokens stay. The loop
resolves a theme for the `appearance` settings and hands it to every tree
as context; Isle's apps read the same crate. Rejected: a hand-written token
struct (written twice, drifting from the file), tokens looked up by string
(errors only when drawn).

**B39 · Glass is the compositor's.** A surface draws no glass: `isle-ui`'s
`Glass` reports its box and the compositor draws behind it what lies
behind the surface's layer again, through a damage tracker of its own so
the blur runs only when that changed; dual Kawase passes as wide as
`material-blur`, saturation, the tint and the rounded clip, in one shader.
The glass floor reads a reduction of the blur back a frame late and moves
the tint toward `glass-tinted` until `text-2` holds 4.5:1. The preview,
with no compositor, draws the plain tint. Rejected: reading the frame
being drawn back behind the glass (it ties glass to the damage of the
frame), blurring in Skia per surface (each surface would draw the desktop
behind it).

**B40 · One window registry; Smithay's `Space` is its view.** Built in P4
and kept by every packet that reads windows. `isle-compositor`'s `wm`
keeps a record for every toplevel, Wayland or X11, from creation to
destruction: its id, app (resolved from desktop entries by `isle-apps`),
PID, parent, desktop, mode and boxes. A mode is floating, tiled (a zone
and the box it came from), filled (maximised) or full screen (on a desktop
of its own, with its origin); minimised and hidden are two flags beside it,
so a window minimised inside a hidden app comes back minimised. The
`Space` holds only what is shown now, in the registry's stacking order;
everything that places a window works on its frame, the bar included.
Each output has a row of desktops by its identity. A main window's frame
is remembered per app and output identity and applied in its first
configure. Rejected: Smithay's `Space` as the model (it forgets what is
not mapped), one parked state for minimise and hide (a hidden app's
minimised windows would come back), places keyed by output set (an
ultrawide alone and with a second screen would keep two places for one
habit).

**B41 · Title bars and menus by windows are shell surfaces.** Built in
P4. B37 gains two scopes: attached, an instance the compositor makes,
places and removes for a window and draws in that window's place in the
stack (the title bar, a Freya tree per decorated window, 0.27 MB and 0.47
MiB each); and placed, one instance opened at a box the compositor gives,
in its layer (the zoom menu, the pointer panel). A layout both draw from
and hit-test with is a plain function, so the compositor reads the zone
grid during a drag, when the pointer is grabbed and the tree sees nothing.
Rejected: one tree drawing every bar into an atlas (the cost of a tree
per bar was measured and is small), bars drawn by a shader (text and
accessibility are Freya's).

**B42 · Isle's X11 policy.** Built in P4 on Smithay's window manager (B5).
Xwayland starts with the compositor, its display reported with
`WAYLAND_DISPLAY` and kept across restarts, each after a doubling pause.
Override-redirect and untitled X11 windows are left alone: drawn where
they ask, over windows, never placed, focused, decorated, shadowed or
animated (D40). Every other X11 window is a record like a Wayland one;
Motif hints decide its bar, its state requests act as their Wayland twins
(a minimise request is only ever a minimise), `_NET_WM_MOVERESIZE` starts
Isle's own grabs, `_NET_ACTIVE_WINDOW` is granted to the app in front and
otherwise marks attention. X11 clients draw at scale 1. Rejected: the
untitled rule only for override-redirect windows (Steam's menus are
untitled normal windows), granting every activation request (games steal
focus).

**B43 · Who draws a window's frame follows each protocol.** Built in P4.
On Wayland a client that negotiates (xdg-decoration, KDE server-decoration)
gets what it asks for, server side when it asks for nothing, while Isle
draws bars; with bars off every such client is told to draw its own, and a
client that never negotiates draws its own, as the protocol says. An X11
window wears Isle's bar when its EWMH type is normal, dialog or utility,
its Motif hints ask for a title (ALL means all but the bits listed), it sets
no `_GTK_FRAME_EXTENTS`, it has no bounding shape and it is not full screen.
A shaped window gets no bar, shadow or corner clip and is drawn blended,
since Xwayland leaves its buffer transparent outside the shape while the
surface claims to be opaque. Smithay's window manager had no SHAPE support;
Isle's Smithay fork adds it and keeps it, and Isle's patches are not offered
upstream, whose contribution policy does not accept this work. Rejected: a
second X connection beside Smithay's to ask about shapes (it races the
window manager on window lifetimes), telling clients server side with bars
off (they and Isle would both draw nothing).

**B44 · The seat sees only what Isle sends.** Built in P5 and kept by every
packet that touches keys. Physical keys go to `isle-keys`' engine, which
decides what the focused client is sent; only those keys are fed to
Smithay's keyboard, so its modifier state, and every client's, is built
from them. Cmd and Option are withheld until the next key or click decides
them; a lone tap sends nothing. A desktop chord matches the physical keys
before anything is sent. A translated chord is sent with exactly its
modifiers and the held ones are put back after. Keyboard focus moves only
through one function, which releases what the old focus holds first.
Checked with `xev`: X11 state agrees with the keys sent, so no synthetic
modifier events are needed. Rejected: Smithay's filter forwarding the
physical keys with a rewritten modifier mask (Xwayland derives state from
key events), a uinput remapper below the compositor (xremap's wrong-device
and stuck-modifier failures, v1 D58).

**B45 · Translation tables are a shipped data file.** Built in P5.
`data/keys/translation.kdl` holds shared rule sets, groups of apps and
single apps, each a Mac chord and what is sent instead, and the app's own
chord for the desktop's close and quit, which Cmd+W and Cmd+Q send to a
main window in its place. The user's file lies over it by scope and chord,
read live, refused with its place while the last good tables stay, as
`tokens.kdl` is (B38). `settings.kdl` keeps only whether to translate and
which apps not to. The tables are written for Isle; Toshy and Kinto (GPL)
are a record of what apps need, not a source. Rejected: tables in
`settings.kdl` (nested rule lists the settings derive is not shaped for),
copying Toshy's config.

**B46 · A game is a flag on the window's record.** Built in P5, refined by
P12. A window is a game when Steam labels it (`STEAM_GAME` on X11 windows,
read by the fork's window manager; a `steam_app_` or gamescope class;
`SteamGameId` in its process), Feral GameMode has registered its process,
its X11 class is a Windows `.exe`, or `windows.games` names it, unless
`windows.not-games` does. Over a game keys go raw, unswapped, and only the
escape set acts, through any inhibitor the game holds. GameMode is asked
only while it runs, since asking would start it. Neither KWin nor CachyOS
detects games for the desktop. Rejected: full screen as a sign (a video is
not a game; B30 follows games windowed or not), ananicy's process-name list
for now (distro data, names only; P12 may use it as a fallback).

**B47 · The island's model is the one place sources post.** Built in P6
and kept by every packet that shows something on the island (P8, P9, P11,
P17). `isle-shell`'s `island::model` is pure: glyph states with their
tiers, privacy marks, live activities ranked one per kind, and events with
their forms, durations, replacement and pre-emption by OSDs, waiting while
a panel is open and dropped past their time. It takes a clock and answers
what each output's island shows and when that next changes; the loop arms
one timer for that. A source never draws on the island or holds a timer
of its own. Rejected: each source owning a piece of the pill (two sources
would race for the space), a tick to re-evaluate the queue (acceptance
bar 2).

**B48 · The island's shape is the compositor's.** Built in P6. The
compositor springs the island's width and height, draws its fill, shadow
and glass and clips the tree to it; the tree draws content only and reads
the morph's progress, fading the outgoing form by 1 − 2p and the incoming
by 2p − 1, so the pill's row, in both, stays put. The texture is the larger
form's size while a spring runs. Measured at about eighty draws an open and
close, inside 2 ms at p95. Rejected: a crossfade of snapshots (the shared
row would vanish at the midpoint), springing the shape inside the tree
(every frame would lay out the panel at a new size).

**B49 · One top-layer panel at a time.** Built in P6. Control Centre is the
island grown into a panel on one output, and the bar's menus are in the
bar's surface. Revealing the bar closes Control Centre and pinning Control
Centre hides the bar; a peek leaves a revealed bar alone. Opening either on
another output closes it where it was. The island's events wait while its
panel is open. The bar's surface covers
its output while revealed, about 40 MiB of VRAM at 3440×1440, given back on
hiding. Rejected: a placed surface per menu (Help's search and moving
between titles need one layout), Control Centre as a surface of its own
(the morph from the pill is one shape).

**B50 · Menus are one tree from four sources, the registrar owned first.**
Built in P6. `isle-menus` reads DBusMenu (Qt, Chromium, Electron) and
GMenuModel (GTK) into one tree on the worker, with a 2 s limit on every
call. A window's menu is found by its surface's own address
(`org_kde_kwin_appmenu` v2, `gtk_shell1` v5), then for X11 the registrar's
entry by window id and the window's KDE and GTK properties, then a
registration from the window's process (Electron on Wayland), else the
fallback built from the desktop entry and the translation tables' labels;
the app id never selects a menu. A window is looked up as it takes focus
and again when a registration arrives after it maps; a dialog with no
menus shows its parent's, else its app's. A source is watched while the
app's menus are empty, as LibreOffice's are until its document is up, and
a GMenu watch keeps its subscription, since GTK signals only subscribers.
Items are found again by label path, since Electron renumbers its tree. Isle owns
`com.canonical.AppMenu.Registrar` without queueing before it announces
its socket, because Qt asks once per process whether it has an owner.
`gtk_shell1`'s title-bar gesture is served with the capability, so a
libadwaita header bar's double click and right click keep working.
Rejected: `system-tray`'s DBusMenu proxy (it replaces the whole tree on a
submenu's update and stops watching after a timeout), version 4 of
`gtk_shell1` (no window menu from header bars), `xdg_dbus_annotation_v1`
(unmerged, no exporter).

**B51 · The main screen follows focus.** Built in P6. Events, faces and
Isle's panels show on the focused window's output, else the pointer's;
`shell.main-screen` pins it to an output by identity. Every output's island
keeps its clock, glyphs and privacy marks. Rejected: the primary output
(Isle has none; the ultrawide and a laptop panel trade places).

**B52 · One launch path.** Built in P6 and used by Spotlight (P10) and
every later packet that starts something. `launch` takes an entry, an
entry action or a link (the default handler from `mimeapps.list`), expands
`Exec`'s field codes, and starts it in a transient systemd user scope named
by the xdg convention with an xdg-activation token, so the new window takes
focus and the app is its own unit; without systemd it spawns directly.
Rejected: spawning as a child of the compositor (an app would die with it
and share its cgroup), `gtk-launch` (no token, no scope).

**B53 · The switcher reads keys; it never takes focus.** Built in P7. While
Cmd+Tab's chord is held the compositor takes the switcher's keys before the
keyboard engine and eats the rest, and the window in front keeps the seat's
keyboard until the commit on release. A game keeps its pointer lock and its
solid, still Game Mode; none of the bound Cmd chords or Cmd's translation
for a focused shell surface stand in the way; focus moves once per press.
Shift only picks the direction. Rejected: a shell surface with the keyboard,
which needs each of those undone.

**B54 · Previews are compositor drawings that trees draw (revised).** Built
in P7; Mission Control's miniatures and tray thumbnails take this path, its
spread does not (B112). The compositor draws a window's pieces
into a texture at the size the tree shows it, and the shell copies it on the
GPU into an image Skia owns, so a tree can put marks and icons over it and
the image outlives the texture. Previews exist only while a surface shows
them (v1 D55); parked windows show their last buffer and are not woken;
windows that draw while shown are drawn again a few at a time. Rejected:
drawing previews over the tree's texture (over its marks), borrowing the
compositor's texture into Skia (it could be freed under a draw).

**B55 · Background apps are known by their processes.** Built in P7. The
compositor watches every pid a window has had with a pidfd, and the cgroup of
every scope it launched an app in; an app that has had a window, has none
now and still runs is running in the background, listed last in the
switcher, where Q sends the polite signal. A pid is its last window's app's.
An app started elsewhere is known only once it has had a window. Rejected:
the tray as the only sign (macOS's answer, `switcher.md` For the user 3).

**B56 · Games are named from their launchers' libraries in one crate.**
Built in P7 for Steam: `isle-games` reads `libraryfolders.vdf`, the app
manifests' names and the library cache's portrait cover in both of Steam's
layouts, on the worker, again when the manifests change, and writes none of
it. A `steam_app_<id>` window takes the game's name and cover wherever an app
is named. Heroic, Lutris, gamescope and launching through the launchers join
it in P10.

**B57 · Centre surfaces close the menu-bar surfaces.** Built in P7. Opening
the switcher, and later Spotlight, Mission Control, the capture tool, the
session dialog, Force Quit and the dashboard, closes the bar and its menus,
Control Centre, the window menu, About and the zoom menu, and the other centre
surface. The rule is a compositor function, not the shell's: Control Centre
and the bar are states of surfaces that never close. Rejected: exclusive
groups in `Shell`, which would need those states to become surfaces.

**B58 · Glass is as clear as its text allows.** Taken after P7, when the
user found the switcher, then the island, menus and Control Centre, neither
glassy nor frosted. The Glass setting's default is its clear end
(`glass-clear`); the floor (B39) still raises glass under text toward
`glass-tinted` only as far as secondary text needs to hold 4.5:1, so glass
is clear over a dark or quiet backdrop and darkens over a light one. Glass
with no text on it is never raised; text on such glass sits on a strip of
glass drawn over it, which the floor governs: the switcher's panel and its
name. The island's pill is its own `colour-island` over the blur, with the
glass's tint coming in only as it opens into Control Centre, as the board
draws it; the two tints had stacked to about 0.94. Increase Contrast and
Reduce Transparency still take glass to their forms. Rejected: relaxing the
floor to the Mac's levels (it revises DESIGN.md's contrast rule), a
separate clear material per surface.

**B59 · The switcher shows icons; the window row shows windows.** Taken after
P7, revising gate 2's answer to `switcher.md` For the user 1 from (a) to (b),
when the user saw both drawn in the VM with the same apps. Each app is its
128-point icon on a plate, the selected one filled with its name under it, as
macOS draws it; badges, the window count, progress and marks sit on the
icon. Live previews (B54) are in the window row only, where they tell one
app's windows apart. Previews at card size showed little an icon did not,
covered most of the panel's glass, and cost a render on every Cmd+Tab.
Rejected: icons in the window row too (it loses the pictures where they help).

**B60 · A service is a crate that publishes whole snapshots.** Built in P8.
Each daemon family is its own crate (`isle-power`, `isle-audio`,
`isle-brightness`, `isle-network`, `isle-bluetooth`, `isle-media`,
`isle-disks`, `isle-tray`) with one shape: a `watch` that reads the daemon
whole into one state value and publishes it as a snapshot with an
`available` flag, reading again after any signal under its paths with a
burst read once, and async commands that return the daemon's error.
`isle-bus` holds what they share. On the worker each runs under the
supervisor and reaches the loop at most once a frame; the island's glyphs,
Control Centre and the OSDs are derived from the last snapshot in one
place, so a glyph and its module never disagree. Work only a page needs
(the input meter, a Wi-Fi scan, Bluetooth discovery) runs while it shows.
Rejected: one `isle-services` crate with features (PipeWire's FFI in every
build of it), applying each signal as a delta (a missed or reordered signal
leaves the state wrong until restart), proxies from COSMIC as a git
dependency.

**B61 · The tray is Isle's own watcher and host (revised).** Built in P8.
`isle-tray` owns `org.kde.StatusNotifierWatcher` before the socket is
announced, keeps items registered by path or by well-known name until
their owner leaves the bus, and owns the name again when its connection is
lost, so items register again. Icons are found by name in the item's theme
folder and then the icon theme's status and panel icons, else its pixmaps
are written to the cache as PNG. Items sit in Control Centre in the user's
order (`control-centre.tray`, written by Cmd+drag); their menus are
`isle-menus`' DBusMenu client (B50), drawn as panel pages. XEmbed-only
programs reach it through `isle-xembed` (B198). Rejected: `system-tray` as host (the DBusMenu proxy
B50 rejected, and the watcher on its terms).

**B62 · OSDs come from the change, not the key.** Built in P8. A level
OSD is raised when the default output's or input's volume or mute, a
screen's brightness or the keyboard backlight changes, whoever changed it:
the keys, an app, `pactl`, a headset. A change Control Centre made itself
is marked beforehand and raises none; the first snapshot and a change of
the default device raise none. Rejected: OSDs raised by the keys (a change
from anywhere else would go unseen, and a key with no effect would still
show one).

**B63 · Isle is the notification server; banners are one pure model.**
Built in P8. `isle-notifications` owns `org.freedesktop.Notifications`
before the socket is announced, as the registrar is (B50), and hands the
loop each arrival with its picture already decoded into the cache. On the
loop each is decided once, against the holds in force (a Focus, a game or
full-screen window, the user away, a screen shared) and the app's
settings: a banner, held for the summary, quiet into Notification Centre,
or a transient one shown or dropped. Records are a state domain, ids never
reused across restarts. `isle-shell`'s `banners::model` is pure and takes
a clock, as the island's model does (B47): one card per app with its
count, three at most, lives from the tokens, paused under the pointer; the
`banners` surface draws it at the top right of the main screen.
Notification Centre is the island's second panel (B49). Rejected: a
notification daemon of Isle's own (a process and a protocol between the
server and the shell), deciding in the server (Focus, full screen and the
panels are known on the loop).

**B64 · Focus is one pure function, and Game Mode is a Focus.** Built in
P8. `isle-focus` answers from the settings, what the user turned on or
off, the app in front and a zoned clock which Focus is in force, why,
until when, and when that next changes: Game Mode while a detected game is
in front unless turned off for that game, then one turned on by hand until
off or its end, then the latest automatic start; a scheduled one turned off
stays off until its next start. Game Mode, however it came on, holds
banners, holds the performance profile through power-profiles-daemon
until the user picks another, and draws the shell solid and still; when the
last silencer ends what waited is summarised in one banner. This replaces
P6's game-in-front stand-in. Rejected: Game Mode as a separate switch
beside Focus (two switches for one thing, `structure/focus.md`).

**B65 · Brightness over DDC/CI is written by Isle.** Built in P8. The
host's monitors have no backlight. `isle-brightness` speaks DDC/CI's
brightness feature over `/dev/i2c-N` itself, with ddcutil's retries and
sleeps as reference: each output is matched to its bus by the connector's
`ddc` link, else by its EDID read at 0x50; reads are cached, writes
debounced and serialised per bus, and the slider shows the requested value
at once. A laptop panel goes through logind's `SetBrightness`, a keyboard
backlight through UPower. Access is ddcutil's `uaccess` rule until Isle's
package ships its own. Rejected: `ddcutil-service` (a daemon Isle would
start), `ddc-hi` (unmaintained since 2021).

**B66 · The lock is a state of the core, drawn by its own path.** Built in
P9. Locking writes `$XDG_RUNTIME_DIR/isle/locked` before anything else, and
a compositor that finds it starts locked, so a crash or a restarted session
never opens the desktop; with tty1's autologin that includes a session
restarted from a locked one. While locked, every frame comes from
`render_locked`, which draws the softened wallpaper, the wash, the lock's
own surfaces, the island and the dim and nothing of any client, and input
reaches only the lock's surfaces. The password never leaves the
compositor's zeroizing buffer except to the helper. logind's `Lock` and
`Unlock` are honoured; the sleep delay is given back only once every lit
screen has presented a locked frame. Rejected: ext-session-lock with a
separate locker client (its death is v1's D15 and D43 again), and a lock
that is a shell surface over the normal path (one missed element shows a
window).

**B67 · PAM runs in a helper process.** Built in P9, replacing the PAM
thread. `isle-auth` speaks a line protocol on its pipes (`attempt`, then
`info`, `error`, `ok`, `fail` or `broken`), calls libpam through its own
small binding with `pam_start_confdir` for the tests, and reads faillock's
messages under `LC_ALL=C`. It runs Isle's PAM service, auth and account
only, whose `pam_gnome_keyring` unlocks the login keyring. A module that
blocks or crashes takes the helper, not the compositor; the loop is told
`broken` and starts another on the next attempt. Rejected: a thread in the
compositor (a module's crash or hang is the session's), `pam-client2`
(no confdir).

**B68 · The minimal lock at the second panic.** Built in P9. The face is a
shell surface behind a panic boundary; a first panic rebuilds it, a second
within a minute replaces it on every screen with the minimal lock (no
picture, plates or glass, window roles throughout, nothing moving) until
unlock. The locked path
draws the lock either way, so a failing face never shows the desktop.

**B69 · Idle is one pure policy with holds.** Built in P9. `due` gives the
next step (dim, lock, display off) from the settings and the time since the
last input; `passed_over` keeps a step from firing twice; one timer waits
for the next. An idle-inhibit on a shown surface, a ScreenSaver cookie,
logind's `idle` block and a game in front hold the clock, and the count
starts again when the last hold ends. The dim is a compositor element;
display off clears the DRM compositor and the first frame after it is
composited. Rejected: a timer per step, and swayidle-style rules (each
hold would need a rule).

**B70 · Prompts are one queue over a compositor scrim.** Built in P9. Every
agent's question becomes an `Ask` on the loop's queue, which decides the one
on screen: the user's own requests first but never ahead of the prompt
showing, waiting behind the lock, behind a full-screen window or game unless
its app asked, and once set aside with Cmd+Tab, as the island's activity.
The scrim is drawn by the compositor above every window and surface but the
island, no client takes focus while a prompt shows, and an armed moment
keeps a key meant for a window from answering. The asker is the nearest
process with a window above the asking pid. Rejected: a prompt per agent
with its own window (they would stack and fight for focus).

**B71 · The agents keep no secrets.** Built in P9. A password typed into a
prompt goes in a zeroizing buffer to its agent's reply and nowhere else.
The agent-owned secrets NetworkManager hands back to save go only to the
keyring, under nm-applet's schema, saved and looked up with no D-Bus
activation so a desktop without a keyring daemon is not given one. The keyring prompter's secret
travels in the `sx-aes-1` exchange (1024-bit MODP, HKDF-SHA256, AES-128-CBC).
Rejected: caching a secret for a retry (the requester asks again).

**B72 · Ending the session is one engine.** Built in P9. `end_session` asks
every app to quit as Cmd+Q does, signals those with no window, and once all
are gone logs out (the compositor ends cleanly, which ends the session) or
calls logind's `Reboot` or `PowerOff`. An app still open after the wait
stops it with Show {app}; one that missed its ping stops it with Force Quit
{app}, after which it goes on; another program's block inhibitor on
shutdown is named. The chooser, the confirmation, log out with no
confirmation and the lock's power row all use it. Force Quit sends `SIGKILL`
to every process of the app; close on a frozen window offers it directly.

**B73 · The compositor owns Spotlight's model and its keys.** Built in P10.
The pure `Spotlight` model is made at the press of Cmd+Space and given
Spotlight's keys before the keyboard engine while Spotlight holds the
keyboard; the surface draws a frame built from it. A key typed with the
chord reaches the model whether or not the surface has drawn, so nothing is
buffered, and every rule (the top hit, the calculation row, slow answers
never landing above a moved selection) is tested without a tree. Rejected:
a text field in the tree with keys buffered until it has focus (the plan's
choice 2), which would hold the rules in Freya's input handling.

**B74 · Spotlight's sources are one trait in `isle-search`.** Built in P10.
Each source holds what it searches, handed over when Spotlight opens, and
answers a query with rows; fast ones answer in the keystroke's frame on the
loop, slow ones (files, contents, the calculator) on the worker, giving up
when a newer query comes. Rejected: sources reaching into the compositor's
state (untestable alone), every source on the worker (the fast ones would
miss the frame).

**B75 · Results rank by tier, then use, then name.** Built in P10. A match's
tier comes first (the name starts with the query, a word does, initials,
inside, fuzzy at 18 a character or better); within a tier, use that halves
every 30 days with a bonus over the week after; a shell action wins a tie
with an app. Help's menu search ranks the same way. Rejected: one fuzzy
score for everything (a near miss outranks a real start), v1's counts that
never decay, `frizbee`'s typo tolerance.

**B76 · File search is Isle's own index; contents are searched on demand.**
Built in P10. Home and the folders added are walked with the `ignore` crate
without hidden folders, what `.gitignore` files exclude and the folders
excluded, kept live by one inotify watch per folder and walked again when a
watch overflows; names are matched against a lower-cased copy. Contents are
searched with ripgrep's engine, plain text, twenty files at most, after a
pause in typing. Rejected: plocate (readable only through its setgid binary,
a day old at best, and its update had failed on the host), localsearch (a
GNOME stack that skips Git repositories), a content index.

**B77 · Games start through their launchers' desktop entries.** Built in
P10. A library game is the launcher's entry given the game's link
(`steam://rungameid/`, `heroic://launch/<runner>/<app>`,
`lutris:rungameid/`), through the one launch path, so it has a token and a
scope. A launcher's own entry for a game folds into the game; where Steam is
installed it alone says which Steam games are, Lutris's imports of them
left out. Rejected: running a game's binary (D38), `xdg-open` of the link
alone (no scope).

**B78 · Clipboard history is the compositor's.** Built in P10. Every
clipboard copy, Wayland's or an X11 app's through Xwayland, is read off the
loop and kept under `~/.local/state/isle/clipboard/`: 200 unpinned items or
30 days, 8 MB an item at most, pins never evicted, images surviving a
reboot. An offer marked `x-kde-passwordManagerHint`, or made while an app on
`spotlight.clipboard-exclude` is in front, is not kept. No data-control
protocol is served. Every selection the Wayland side sets is handed to the
X11 window manager, and one Isle offers is written by Isle itself. Rejected:
cliphist through `wl-paste` (v1; it kept passwords), serving
`ext-data-control` (it hands every copy to any client that binds it).

**B79 · Every pick is pasted.** Built in P10. An emoji, a symbol or a
clipboard item reaches a window as Isle's selection and the app's paste
chord through P5's tables; for an emoji the clipboard as it was comes back
once the app has read the pick, or after a second. Rejected: typing through
a keymap carrying the characters (Xwayland applies a changed keymap late),
serving text-input-v3 as an input method (it reaches few of the apps that
matter). An app with no paste chord, such as xterm by default, takes no
pick.

**B80 · Every capture is the compositor's own render.** Built in P11. A
shot, a frozen frame, a stream frame and an ext-image-copy-capture frame are
renders of the compositor's element list, so a locked screen gives the lock
and the capture tool's surfaces, left out by name, never appear. A window is
its own pieces, refused while locked. The freeze holds textures of each
screen and each shown window. Rejected: reading the scanout buffer (the
tool's veil would be in it), pausing clients for the freeze.

**B81 · Streams are produced on the loop.** Built in P11. PipeWire's loop is
a calloop source; its context loads neither the realtime module nor D-Bus
support (B11, and no call to a Realtime portal Isle may be serving). Streams
drive themselves, offer dmabufs by tested modifier with LINEAR first and
shared memory last, render with damage at the negotiated rate, queue after
the render's fence, and stream a window only while it is shown. Any stream
shows the screen mark and holds banners. Rejected: a PipeWire thread with a
second GL context (more to keep in step for no measured need: 1.7 ms of the
loop a frame at p50), Mutter's D-Bus API for xdg-desktop-portal-gnome (B13).

**B82 · Recording is a helper process with ffmpeg.** Built in P11.
`isle-record` reads the compositor's own stream and the output's monitor and
microphone, and writes H.264 through NVENC when it opens, x264 when not, with
AAC, into a fragmented MP4 flushed every frame, which is kept as the file:
its index leads it and a recording cut short plays. Built without
libavdevice, it links neither libdbus nor libpulse. Rejected: GStreamer
(no MP4 muxer without gst-plugins-good; `pipewiresrc` loads the realtime
module), encoding in the compositor (CUDA and an encoder's threads in the
process that must not fall), rewriting the file with its index first on stop.

**B83 · Isle's portal backend is its own zbus on the worker.** Built in P11.
`isle-portal` holds the impl interfaces by hand; only the frontend's owner
may call them; the name is taken before Isle reports ready and the frontend
restarted if it runs, since it reads a backend's versions once. Isle answers
Access, so the frontend's own permission store decides non-interactive
screenshots, asking once through a P9 prompt. Rejected: `ashpd`'s backend
module (unstable, no Inhibit), a separate portal process (B26).

**B84 · A share comes back by what the user saw.** Built in P11. Restore data
is `("Isle", 1, [specs])`: a screen by its identity, a window by its app and
title, a portion by both; data that no longer resolves opens the picker. The
same app's second ask within ten seconds of a granted share is answered with
it, for Chromium's preview-then-capture. The picker's tiles are live while
it is open, and never show the picker.

**B85 · Standard capture tools through ext protocols only.** Built in P11.
ext-foreign-toplevel-list, ext-image-capture-source and ext-image-copy-capture
are served; frames are copied once per redraw after the first, and a session
taking more than one shows the screen mark. wlr-screencopy is not served: its
users here, wf-recorder and hyprpicker, are replaced by Isle's recorder and
colour pick.

**B86 · Scanout is Smithay's, proved by a trace; presentation is the
display's.** Built in P12. Isle adds per-surface dmabuf feedback with a
primary-plane scanout tranche and a plane trace per output (`isle displays
trace`), and feeds wp-presentation the vblank's hardware time and sequence.
It serves linux-drm-syncobj, wp-fifo, wp-commit-timing, wp-content-type,
pointer constraints and relative pointer, and holds a commit until its
buffer is readable. Rejected: overlay planes on NVIDIA (every other
compositor keeps them off), the time Isle handled the vblank as its time.

**B87 · VRR is decided per frame, and the pointer waits for the game.**
Built in P12. The output's setting, its connector's capability and whether
its full-screen window has the keyboard decide VRR before each frame;
`use_vrr` is asked only on a change, never with a modeset on demand (HDMI,
which Smithay says needs one, gets only Always). A pointer-only frame under
VRR waits up to the panel's slowest refresh (EDID, plus 2 Hz, at most 33 ms),
KWin's answer. An output with no mode set takes its preferred size's fastest
rate. Rejected: cosmic-comp's 30 fps condition, skipping pointer frames
unbounded (niri's flag freezes the pointer).

**B88 · Tearing only for a full-screen game that asks, where allowed, and
only a scanned-out buffer.** Built in P12. `output.tearing` (off by default)
and the front full-screen window's wp-tearing-control hint render a frame
async; the fork's `ASYNC_SCANOUT_ONLY` presents it with vsync when Isle
composited it, and Smithay #1948's own rules keep it on vsync when anything
but the primary plane changed. Rejected: tearing a game that does not ask
(v1's `immediate`: games ask when their vsync is off), tearing composited
frames.

**B89 · Games are known by what started them and what they say.** Built in
P12. Beside P5's labels: a process descending from Steam, Heroic or Lutris
that is not the launcher's own UI, an ancestor GameMode registered, a
surface whose content type is game, `steam_proton`; corrected with `isle
windows game`. A game is never given or recorded a place, Game Mode holds
window motion, and a game out of view is paced at 30 Hz, other hidden
windows once a second. Rejected: GameMode alone (Steam does not use it by
default), stopping hidden games.

**B90 · Steam is an app with three rules.** Built in P12. Quit asks Steam to
exit (`steam -shutdown`); its toasts are unmanaged; Big Picture is marked
once by class and title, takes a full-screen desktop, counts as closed when
Steam minimises it, and Steam's main window returns to its desktop when it
reappears within ten seconds. Its exact title and hints are the host run's to
confirm.

**B91 · Night light is the CRTC's gamma ramp (revised).** Built in P12;
HDR screens in P22. `GAMMA_LUT`,
else the legacy ramp, written outside `DrmCompositor`'s commits and put back
when the session leaves; a blackbody white point from Kim et al.'s
Planckian fit, normalised at 6500 K; a schedule from the time zone's
coordinates in tzdata (`isle-sun`), which appearance Auto shares; Game Mode
turns it off at once. On an HDR screen the same gains are applied in the
PQ pass (B163) and the ramp is held at identity, since that screen already
pays for the pass and loses scan-out; a scanned-out HDR10 frame is not
tried while night light warms. Rejected: the CTM (NVIDIA applies it per
plane before blending), a shader pass on SDR screens (no direct scanout,
and a whole extra pass a frame in Smithay's renderer), KWin's table (GPL
code), a location service.

**B92 · Clients wait for the GPU.** Built after P12's host run. Xwayland
is started, and the supervisor told Isle is ready, only once linux-dmabuf
is served, which on the console is when the session first becomes active.
On the host an Xwayland started 0.3 s before the GPU opened ran without
glamor: every X11 window in shared memory, games presented by CPU copy, no
scanout. A render GPU that fails to open or is removed ends Isle for the
supervisor rather than leaving a blank session. Rejected: a timeout before
starting Xwayland anyway (a slow session start leaves it without glamor for
good), restarting Xwayland when the GPU appears (its clients would die),
niri's start on the first X client (needs xwayland-satellite).

**B93 · The bar's open menu is a surface of its own.** The bar is a band
the height of the bar and its shadow; the open menu is a placed surface
under its title, sized from its entries and widest submenu (Help's search
to the screen's foot), and takes the keyboard while open. The bar was a
full-screen surface with the menu inside it, so each hover redrew and
recomposited the whole screen.

**B94 · Every app stands on `isle-app`.** Built in P13 with Settings. One
instance per app through `org.freedesktop.Application` on its reverse-DNS
id; the theme and every setting read from the compositor and followed;
writes through `Settings1`; one command table exported as DBusMenu and
matched in the window; the protocols winit lacks bound on a second queue
against winit's display and the window's surface; D-Bus and the daemons on
a worker thread; menus, pop-ups and sheets drawn inside the window, since
winit has no `xdg_popup`. Rejected: a GTK or Qt app layer (two toolkits),
GApplication-style single instance over a socket (the desktop entry's
D-Bus activation needs the bus name anyway).

**B95 · The lights are the compositor's, over an Isle app.** Built in P13.
An Isle app keeps server-side decorations with no title bar of its own
drawn: its content runs to the window's top and it names the lights'
inset with the private `isle_titlebar_v1`, as a Mac app with a full-size
content view and a traffic-light inset. The compositor draws, hits and
animates the lights as it does on other windows; `gtk_shell1`'s titlebar
gesture hands the toolbar's clicks over. Rejected: the app drawing the
lights (two drawings of one control, B25's first answer), xdg-decoration
or KDE's decoration protocol alone (they choose a side, not an inset).

**B96 · The compositor owns a display change and its revert.** Built in
P13. `Displays1.Configure` applies a mode, rotation, scale, place or on
and off at once, relighting only the connector that needs it, and holds
what it replaced; `Keep` writes the change to `settings.kdl`; its own
deadline (`timing.display-revert-ms`), `Revert` or the asking client
leaving the bus puts it back. The last screen on cannot be turned off. The
app counts down but is never the guard. Rejected: the app writing and
reverting (a crashed or frozen app leaves a dark screen), Redetect for
every change (blanks every screen).

**B97 · Settings follows the daemons only while asked, and the panes are
its record.** Built in P13. A pane follows a daemon or the compositor once
it is first shown, and the state is kept for the app's life; a change is an
act on the worker through the service crates (B11). Each pane declares its
rows with their ids, labels, keywords, keys and the sheet they are on;
search, Show Changed Settings and the Spotlight index generated from them
read that record, and a link opens a row by id. Rejected: a hand-kept
index (it drifts), following every daemon at launch (wakes Bluetooth and
scans Wi-Fi for a Settings opened to Appearance).

**B98 · The blur behind a window is ext-background-effect-v1.** Built in
P13. The compositor serves it: a still window's blur region, cut to the
window and grown under its content where it stops short of an edge, is
drawn from what lies below it with the shell's glass pass, untinted, the
client drawing its material over it, and dropped under Reduce
Transparency. An app draws in software into premultiplied ARGB buffers
and declares the rest of its window opaque, as Qt Widgets apps do on
KWin; Settings idles at 59.8 MB PSS with its sidebar glass, against 151.6
MB on GL. Rejected: a private protocol (the staging one carries what is
needed), blurring in the app (it cannot see what is behind it), keeping
the blur to a GPU build (its driver costs about 90 MB a process).

**B99 · Hot corners fire on rest, once a visit (revised).** Built in P13;
the rest lengthened in P16. A corner where no other screen meets fires its
action after the pointer rests there for `timing.corner-dwell-ms` (250),
once until it leaves, only with exactly
its modifiers held, and never with a button down, the pointer grabbed or
constrained, the menu bar open, the screen locked or a full-screen game in
front. Firing it again while what it opened is open closes it. Rejected:
firing on contact (every fling to the corner fires), the 120 ms hover dwell
once Mission Control took the bottom-left corner (a stray pass on the
ultrawide cost a screen-wide motion).

**B100 · One package, named by its commit, whose binaries carry their data.**
Built in P14a. `isle-git` from `pkg/arch/PKGBUILD` holds every binary and
data file, since the binaries talk to each other and must come from one
commit; its version is `r<count>.g<hash>`, the hash `isle version`
reports. Tokens, tables, glyphs and Settings' row index are compiled in,
so no binary reads a path at run time but the user's overrides. The
compositor holds `isle-auth` and `isle-record` open from its start and
runs them through those descriptors, so a package installed under a
running session cannot hand it another build's helper. Settings is built
apart, so its features are its own and no GPU renderer is linked into it
(B26). Rejected: split packages (nothing installs alone), data under
`/usr/share/isle` (nothing needs to change it without a build).

**B101 · Isle is installed beside v1 before it replaces it.** Built in P14a
at the user's choice: P14 split at the switch, so host runs are evenings in
an installed Isle while the parity packets are built. tuigreet chooses the
session until Isle's greeter mode (P14b). Where Isle and v1 meet, each
keeps its own: the portal backend file names both desktops' interfaces and
each desktop's `<desktop>-portals.conf` chooses, the user's `portals.conf`
becoming `hyprland-portals.conf`; xremap runs only where
`XDG_CURRENT_DESKTOP` is not Isle; the lock marker is named for the logind
session; Isle's log is in `logs/`; and the supervisor unsets the user
manager's variables only while the manager still names its display, and
only those still holding its values. Rejected: switching at once (Files,
Mission Control and widgets are P15 to P17), a session choice in v1's
greeter (P21 deletes it), refusing a second session as niri and
gnome-session do (isle-tty runs beside Hyprland by design).

**B102 · Login Items are started by Isle.** Built in P14a. The XDG
autostart entries are read by systemd's generator's rules and started
through the launch path at every compositor start, once the user manager
names Isle's display and its graphical target is up; after a restart an
item whose scope still has processes, or whose bus name is owned, is left.
Rejected: the generator and `xdg-desktop-autostart.target` (once per
target, not per compositor; dead after a crash with `Restart=no`; a new
item needs a reload).

**B103 · `isle setup` is a table of reversible steps.** Built in P14a. Each
step checks, applies and undoes, and records what it changed (root's in
`/var/lib/isle`, the user's in their state); `--check` asks nothing,
`isle setup` runs root's steps in one sudo or pkexec, and `--undo`
reverses only what was recorded, leaving a file edited by hand since.

**B104 · Files' engine is `isle-fs`, streamed and changed by rows.** Built
in P15. A listing streams batches from `getdents` and `statx`, never
mounting or waking a server; a tab's model merges batches and takes single
entries by path, so nothing on screen is rebuilt; one inotify watcher serves
the process; mounts are probed with deadlines. The crate has no UI, so the
Cleaner shares it. Rejected: GIO (its mounts and monitors are the daemons
v1 spent lessons on), a model rebuilt per change (the selection and scroll
jump, v1 1b50dce).

**B105 · Thumbnails are made by a helper process into the shared cache.**
Built in P15. `isle-thumbnail` reads asks on standard input and writes the
freedesktop cache with four threads, through `image`, resvg, hayro and the
system's `.thumbnailer` entries; it also renders PDF pages and video frames
for Quick Look. A file that crashes a decoder costs a restart of the
helper, never Files. Rejected: decoding in Files (one bad file takes the
window), a cache of Isle's own (other apps' thumbnails go unused).

**B106 · File jobs replace nothing before the replacement is in place.**
Built in P15. Copies write part files and rename in with
`RENAME_NOREPLACE`, replacements exchange and trash the old, and each job
records the steps its undo takes back; the Trash is Isle's own, by the
spec, per volume. A job asks through a channel and its window answers in a
sheet. Rejected: the `trash` crate (no per-volume topdirs, no put back),
removing before writing (v1's D70).

**B107 · Opening a file is resolved by Isle, everywhere.** Built in P15.
`isle-apps` reads the MIME apps lists, `isle-mimeapps.list` first, over the
entries' types and the type's parents, and the compositor's launch path and
Files use it alike; a program or script is never run by opening it, and a
file nothing opens asks in Files' Open With. Rejected: `xdg-open` (it
hands Isle's choice to whatever desktop it guesses), GIO's resolution.

**B108 · FileChooser is handed to Files over a private interface.** Built
in P15. The portal backend calls `Files1.Choose`, starting Files by D-Bus
activation as a service with no window, and waits for one `Answered`
signal, the Request's Close (`Cancel`), or Files leaving the bus. `Files1`
takes calls only from the backend's owner. Rejected: a held method reply (a
D-Bus timeout would answer for the user), browsing in the compositor (B26).

**B109 · A panel is a modal child of the asking window, under its app.**
Built in P15. Files imports the request's `wayland:` handle with
xdg-foreign v2 and marks the window modal with xdg-dialog before its first
commit; the compositor hangs it as a sheet and counts a dialog on another
app's window under that app in the switcher. An X11 parent's panel is a
window of its own, since an Xwayland surface cannot be an xdg-foreign
parent. Rejected: a private parenting protocol (the standard pair serves
every Wayland caller), the panel as a window of Files' own in the switcher.

**B110 · Quick Look floats over its caller through `isle_float_v1`.**
Built in P15. `isle_titlebar_v1` version 2 gives a toplevel a float object
naming its caller (an xdg-foreign handle, or `isle:` and a shell surface);
the compositor parents it, never focuses it as it maps or on a click below
its top band, and draws a float over a shell surface above the shell's
overlays. Rejected: an xdg-dialog child (it takes the keyboard and dims the
caller), a layer-shell surface (no title bar, no window management).

**B111 · Markup and Trim write beside the original and trash it.** Built in
P15. Marks are a vector layer in the image's pixels, rendered at full
resolution with resvg on Done; Trim re-encodes the kept range with ffmpeg
(NVENC, else x264, with AAC) so the cut is exact. The new file is written
beside the original, the original moved to the Trash and the new renamed
into its place, so Put Back recovers it. Rejected: a stream copy (it cuts
at keyframes, seconds off the handles), editing in place.

**B112 · Mission Control's windows are drawn by the compositor.** Built in
P16. The spread's tiles are the windows' own pieces placed from their real
frames to their tiles by the opening's progress, in the compositor's pass,
between two shell surfaces per screen: the bar, tray and header behind, the
icons, rings, titles and badges in front, over a veil. Rejected: the
switcher's path for the tiles (B54: twenty windows copied or re-rendered at
every size of the opening would miss bar 5), one surface over the windows
(the bar's glass would sit over the tiles it labels).

**B113 · Mission Control's model is pure, its input the compositor's.**
Built in P16. `isle_shell::mission::model` lays out every screen and turns
keys, the pointer and drags into effects, as the switcher's model does
(B53); the compositor feeds it the registry and desktops and carries the
effects out. While it is open no window sees the pointer or a key. Rejected:
the trees reading the pointer (the tiles are not theirs), a model in the
compositor (untestable without one).

**B114 · Show Desktop moves the windows.** Built in P16. Each window of the
output's desktop goes to its nearest side or foot edge, keeping its size,
a `size-sliver` of it on screen, its frame kept; the chord again, a click
on a sliver, any activation or a new window puts them back. Rejected:
offsetting the drawing (input and X11's stacking would disagree with what
is seen).

**B115 · Split View is a full-screen desktop of two tiled panes.** Built in
P16. A `Split` desktop holds two windows, each full screen with its origin
so every full-screen rule holds, but configured to its half with the tiled
states, not the full-screen one, so it keeps its chrome. The chooser is a
Mission Control mode over the free half; the divider is the compositor's.
A pane leaving or closing leaves the other full screen alone. Rejected: two
tiles on a plain desktop (no desktop of their own, the bar and island over
them), telling panes they are full screen (they would drop their chrome).

**B116 · A desktop's layout is a trait; Stage Manager parks sets.** Built in
P16, B8's trait made real. `wm::layout::Layout` answers a desktop's work
area, parked windows and sets; stacking answers as before and Stage
Manager keeps the front set on the stage, parks the others (unmapped and
suspended) and keeps the column's width clear while it shows. Which
desktops it arranges is saved. Rejected: Stage Manager as rules on
stacking (every window rule would branch on it).

**B117 · Trackpad gestures wait for a trackpad.** Decided at P16's review.
The host is a desktop with no trackpad, so the gestures, pointer-gestures
for clients and the Trackpad pane moved to a Trackpad packet after
cut-over; the switch and Mission Control's opening are each one progress
on one spring, so following the fingers is a change in one place. Rejected:
building them in P16 (code never run here, proved only through a fake
touchpad, and a finger-held switch that moved when the current desktop
changes).

**B118 · A mouse button is a shortcut's chord.** Built in P16. Back,
Forward and buttons 6 to 8, with modifiers, are written in an action's
chord list beside its keys (`Ctrl+Back`), refused when bound twice, run on
press and kept from windows; the left, right and middle buttons never are.
Rejected: a list of buttons apart from the keys (two places for one
action's routes).

**B119 · Files is Finder-shaped in what it says and when it asks.** Decided
in P15b at its board (`Files alerts and Copy`). Alerts take macOS 11's
compact form, the app icon over centred words, in every Isle app, as
`window-chrome.md` had them and the build had not. ⌘Q never asks about
work in flight: the windows close, the work finishes and the app quits;
work that would be lost, as an unsaved document, still asks. A job with no
Files window is shown, asked and reported in the Copy window, Finder's,
not in a titled alert window. Files' strings are Finder's, failures reading
"The operation can't be completed because …"; two deviations: a name
clash defaults to Keep Both, never overwriting on Return, and a name
beginning with a dot is allowed after asking. Rejected: asking before
quitting (built in 15b.3 and taken out: it stopped work Finder would
finish), and an alert as a window of its own with a title bar and lights.


**B120 · Finder's keys and sheet win over v1's where they meet.** Decided
by the user at P15b's walk (2026-10-28). v1's Ctrl+1, 2 and 3 are not
kept: the compositor's Ctrl+1…9 go to desktops, as macOS's do. v1's Alt
with the arrows is not kept: Files' table gives ⌥↑ and ⌥↓ to first and
last and List's ⌥→ to opening every folder under it, as Finder;
Backspace stands in for ⌘↑ and ⌘[ ⌘] stay. Open With's Other… opens on
the type's apps with every app one tick away, as Finder's Recommended and
All Applications, rather than on every app. v1's other keys are kept as
second chords (`isle_app::Command::also`). Rejected: Alt arrows in Icons
only (one key meaning two things by view), and Ctrl+digits taken back from
the desktops while Files is in front.

**B121 · The media keys are not input.** Decided by the user at its board
(`Isle Media Keys`, 2026-10-28), after volume did nothing over a game.
The dedicated volume, mute, microphone, brightness and play, next and
previous keys act on Isle wherever focus is: over a game with or without
its grab, over a window holding the keys, locked and with an overlay open.
They act whatever modifiers are held, so Shift or Ctrl held in a game does
not stop them, and never reach a window. Option+Shift moves a level a
quarter step, as macOS; Option alone is ignored like the rest rather than
opening Sound settings, which would take focus from a game. A chord bound to a media action is a chord and follows B30
and B46; only the dedicated keys are exempt. The OSD shows over full
screen as built, at the cost of direct scanout while it shows. Narrows B30
and B46. Rejected: the keys going to a window holding the keys until
Cmd+Escape (macOS keeps them on the Mac under Screen Sharing and
Parallels), and every chord bound to a media action acting over a game (a
bound F-key would take a game's key).

**B122 · A screenshot opens in its own mode of Quick Look.** Decided by
the user at its board (`Screenshot Window`, 2026-10-28), after the
thumbnail's click opened Markup with the Arrow chosen, ⌘C going to the app
behind and minimise live. The thumbnail asks QuickLook1 for `shot`:
Markup's row with no tool chosen (a tool is chosen by a click and dropped
by another or by Escape), Move to Trash in the toolbar, and the window
takes the keyboard (`isle_float_v1` version 3's `normal`). Done, Escape
with no tool, ⌘W and the close light save and close without asking; other
images in Markup still ask. ⌘C copies an image in any Quick Look as a PNG
with its marks drawn in, and as its file when unchanged; there is no
island event, as an app has no way to post one. Every float has minimise
disabled, as `files.md` set for Quick Look. Narrows B110. Rejected: close
alone in the lights (no zoom for a wide shot), and asking before closing a
marked shot.

**B123 · An app's question during the session's end comes in front.**
Decided by the user (2026-10-28, "follow macOS"), after Claude's quit
question opened under the log out dialog's scrim, where no click reached
it and the keyboard went to it unseen. A window an app maps while the apps
quit is taken as its question: the session dialog closes without calling
the ending off, and the window takes focus as any new window; a portal
logout hold that already stopped the ending, as GTK sets with unsaved work,
gives way to it. While it is open nothing stops the ending for time or for
a portal hold; once it
closes the wait starts again, so Don't Save goes on to log out, restart or
shut down, and an app left open (its Cancel) stops it with "Couldn't
{action} because {app} didn't quit." as before. Narrows B72. Rejected:
letting windows draw above the scrim with the dialog still up (two things
asking at once), and stopping at once on the question with Show {app}
(a click more than macOS, and the ending called off).

**B124 · The widgets dashboard is the compositor's, drawn as the lock is.**
P17 choices 5–8. The compositor holds the dashboard's model (layout per
screen, edit mode, drags, menus, the form, the gallery, the consent panel)
and its keys, as B73 and B113 do for Spotlight and Mission Control; the
grid's arithmetic is a pure module in `isle-shell`. Two placed Overlay
surfaces: `dashboard-plates` behind, holding the plates and their shadows
(edit mode's cells under them on a third, B131), redrawn only as the
layout changes, and `dashboard` in
front with the content; the render pass draws the island over them, then
the lock's wash and the softened wallpaper, and nothing beneath once that
is opaque. Nothing samples, fetches or runs while it is closed but a
running timer. One overlay at a time is one function, `close_overlays`.
Rejected: one surface (a selection move redrew every shadow, over bar 5),
and the dashboard as a layer of windows moved aside (`structure/widgets.md`
answer 15).

**B125 · Providers run in bubblewrap with two proxies.** P17 choice 18,
settling B28's choice. Each run is `bwrap --unshare-all` with `/usr` read
only, `/usr/bin` holding only `sh`, `env`, python3 for a script and the
commands granted, the provider's folder read only and its own folder as
HOME; granted paths bound; Isle's own config, state and data never
granted and hidden inside any folder granted around them; bus names
through `xdg-dbus-proxy --filter --talk`; hosts through a filtering HTTP
and CONNECT proxy on a Unix socket, reached from the sandbox's loopback by
`isle-provider-init`, refused hosts named. A run has a time limit, an
answer cap and a data limit. Rejected: Landlock (it cannot name hosts, bus
names or commands), and the host fetching for providers (v1 D31), which
would make every provider speak a fetch protocol instead of using its own
client.

**B126 · The permissions are P1's five grant rows.** P17 choice 19. The
manifest declares `connect` (hosts, on 80 and 443), `read` and `change`
(paths from `/` or `~`, `~` being `ISLE_USER_HOME` inside), `bus` and
`system-bus` (names) and `run` (commands); grants are
`provider[<id>].granted` as `kind:target`, changed in Settings › Privacy &
Security › Providers and shown read only elsewhere. v1's service
permissions are gone: a provider reaches a service by its bus name.

**B127 · Providers are display only.** P17 choice 20. A provider fills one
of seven templates; a click on it does nothing, and its menu holds Try
Again, its settings, sizes and Remove. The built-ins are interactive as P1
drew them. Interactive providers wait for a packet that needs them.

**B128 · Widget sources are read through gitoxide, Isle's index beside
v1's.** P17 choices 22 and 23, gix the user's choice. A shallow bare clone
under `~/.cache/isle/widget-sources/`, fetched each time Browse opens, with
`providers.json` and each `widget.json` read from the fetched tree and an
install written from it through staging; reqwest 0.13 is shared with gix.
The registry keeps v1's `index.json` and QML widgets until P21, its six QML
widgets made built-ins (P17 choice 4). Yours' Tag release… commits and
tags an author's folder through gix as well, so Isle needs no `git`.
Rejected: the `git` CLI (the plan's first choice), and replacing v1's index
while v1 is the daily desktop.

**B129 · The layout and a widget's settings are settings.** P17 choice 9.
`dashboard-output[<identity>].widgets` holds a screen's layout (unset, the
default block); `widget[<instance>]` is an open section of any keys, which
the widget's manifest types and checks, for built-ins and providers alike;
the last data, timers and sources' fetches are the `widgets` state domain.

**B130 · Monitor's sampler is shared.** P17 choice 12. `isle-sysinfo`
samples CPU, memory, network, uptime, temperatures and the GPU (NVML
loaded at run time, or an amdgpu's sysfs) on the worker while something
shows them; P19's Monitor builds on it.

**B131 · The dashboard moves by the compositor's pieces of its textures.**
P1's Motion asks each plate to scale about its own centre on opening and
closing, and the soft push's neighbours to flow on `motion-move`. The
surfaces are drawn once at where things land; the compositor draws each
texture as pieces, one per widget with room for its shadow short of half
the way to a neighbour, plus the controls' row. Opening and closing, each
piece scales about its centre, taking in more of the texture as it
shrinks so no seam opens; the plates wait for the backdrop's halfway
point and are opaque by their own (`Style::plates`), and closing, the
backdrop waits for theirs. Flowing, a moving widget's piece is drawn away
from its place by its spring's offset and the rest of the screen in the
rectangles left. Edit mode's cells are a third surface, `dashboard-cells`,
under the plates, which draws the cells under moving widgets too while
they move, so a piece carries no cells and leaves no hole. The ghost and
a dropped widget landing, its lifted shadow easing out, are the front
surface's, which a drag redraws anyway. Rejected: Freya redrawing a
moving layout each frame (the plates' p95 2.27 ms flowing, over bar 5),
and moving widgets' plates to the front while they flow (the front's p95
2.8 ms, each carrying its shadow's blur).


**B132 · The file index hears only names.** P19p. The index watches its
folders through `isle-fs`'s rustix inotify with `CREATE`, `DELETE`,
`MOVED_FROM`, `MOVED_TO` and the folder's own removal, in an instance of
its own, so no read, open, write or attribute change is a change to it.
A hidden name is not read again; a `.gitignore` or `.ignore` changing
builds the index afresh. A folder is read under the read lock and applied
under the write lock. Rejected: notify with `Access` filtered out (its mask
keeps `IN_OPEN`, about 14,000 wakes a second on the host), and sharing the
process's Files watcher (its mask hears writes, and a second mask on the
same folder replaces the first).

**B133 · One list of the windows and below per frame.** P19p. The redraw
pass builds the windows and what lies under them once; glass over them
takes that list by reference with the few elements above the windows, and
the frame takes it after. While a window's backdrop is to be blurred, the
lock is up or the dashboard covers the screen, each builds its own as
before. A blur whose elements behind it have the same ids, commits,
geometry, source and alpha as at its last update returns before binding
its backdrop. Rejected: building the whole frame's list first and slicing it for
the glass (the shell's glass elements would carry their blur's state from
before it ran), and trimming the pass's other allocations (6 µs of a
190 µs frame in release).

**B134 · The session at nice 0, the compositor at ananicy's compositor
type.** P19p. `isle-session` sets itself back to nice 0 from greetd's 16;
apps and shortcut commands are put at 0 before exec. The package ships an
ananicy-cpp rule giving `isle-compositor` `LowLatency_RT` (nice −12), as
the stock rules give niri, kwin_wayland and sway. Rejected: real-time
scheduling through rtkit.

**B135 · Two malloc arenas, trimmed after large transient work.** P19p.
The compositor sets `M_ARENA_MAX` to 2 before any thread starts and trims
after the file index's build and a wallpaper's decode. mimalloc waits on
an hour's numbers on the host; huge pages are B137. Rejected: restricting
libglvnd to one EGL vendor (the render device is chosen after libglvnd loads, and the
pages are clean and shared).

**B136 · `isle perf` in every build.** P19p. `Displays1.Perf` reports, since
the start: frames, redraw passes and those with no damage, element lists,
glass blurred and skipped, commits by app, the file index's builds and
syncs, CPU by thread and memory, and the redraw phases' p50, p95 and
longest over the last frames. `isle perf` prints them as rates over a few
seconds.

**B137 · No transparent huge pages for the compositor; apps get them
back.** P19p 19p.8. Overnight on the host, 112 MB of the compositor's
169 MB of anonymous memory was huge pages filling sparse arenas. The
compositor sets `PR_SET_THP_DISABLE` at start. Every path that starts an
app (`launch.rs`, shortcut commands) clears it again before exec in
`child_env::as_an_app`, with the nice reset (B134). Apps that D-Bus or
systemd start are not the compositor's children. Helpers keep it off:
Xwayland, provider sandboxes, `isle-record`, `isle-auth`. A test checks a
launched app reads `THP_enabled: 1`; `isle perf` names any descendant
without huge pages. Rejected: mimalloc first (it reaches Rust's share of
the heap, not Skia's or the driver's), and starting apps as transient
user services so nothing is inherited (it changes how Isle tracks an
app's scope, for a later packet).

**B138 · An alert's action trails as its default, even one that cannot be
undone.** P19b's host run, the user's choice. Cancel leads and the action
(Empty Trash, Delete, Clear, Remove) trails as the blue default, as
Finder's Empty Trash does: Return confirms, Escape cancels. P1 had made
Cancel the default for actions that cannot be undone, which put Cancel at
the trailing edge and the action leading, as macOS's Delete Immediately
does; the user found the action on the left odd. Applies to Files' Empty
Trash and Delete Immediately, Cleaner's Empty Trash and System card, and
Keychain's Delete when it is built. Rejected: Cancel leading but still the
default, which no macOS alert does.

**B139 · Cleaner counts btrfs files at their bytes on disk.** P19b's host
run, the user's choice. `st_blocks`, and so `du`, counts a compressed
file's bytes before compression and a reflinked copy in full: on the host
the build folders showed 1.4 TB on a 1 TB disk and freed about 605 GB.
After a walk over a btrfs disk, Cleaner runs `isle-clean-helper extents`
through pkexec (its own action, `allow_active` yes: it reads extent sizes
and writes numbers by inode, no names or data). The helper searches every
subvolume's file extents with `BTRFS_IOC_TREE_SEARCH_V2`, as compsize does,
mounted subvolumes first, and gives each inode its compressed bytes, an
extent counted once for the first file met, so a snapshot or a reflinked
copy adds nothing. Cleaner walks again with those figures, keyed by the
mount's source, the subvolume (`statx`'s `STATX_SUBVOL`) and the inode,
and the views settle on them; "Measuring on disk…" shows meanwhile.
Checked against compsize on a compressed loop disk: equal to the byte.
Rejected: scaling each disk's figures by its used share (wrong per folder,
since build output and video compress differently) and labelling the
larger figures honestly (still larger than the disk).

**B140 · The greeter is the compositor's lock and nothing else.** Built in
P14b. greetd runs `isle-compositor --greeter` as its `greeter` user: the
lock's face with a list of users from AccountsService (passwd's people
when it does not answer) and a menu of `wayland-sessions` entries, started
locked and never unlocked, with no Wayland socket, no Xwayland, no session
bus, no state under a home and no shortcuts but the layout switch and the
console keys. Its worker runs logind, UPower and AccountsService alone.
The password goes to greetd over Isle's own client of greetd's IPC, run on
the worker one request at a time, each answer tagged with the user it was
asked about so a late one is dropped; greetd runs PAM under
`/usr/lib/pam.d/isle-greetd`, and the greeter's own session is
`isle-greeter`, greetd's own file left alone. Signed in, the greeter
starts the chosen session with its `DesktopNames` as
`XDG_CURRENT_DESKTOP`, remembers the user and their session, hides its face
and exits. Rejected: a separate greeter binary (two builds of the lock),
the `greetd_ipc` crate (GPL-3.0-only, for a few dozen lines), a cage or
sway host (a second compositor for one screen).

**B141 · The session publishes the greeter's look as a settings file.**
Built in P14b. Half a second after the last change, a session writes
`/var/lib/isle/greeter/<user>/look.kdl` in `settings.kdl`'s own form,
holding only the keys the greeter draws with (appearance but the glass,
the clock's hours, the keyboard and each keyboard's profile, the displays'
mode, scale, place and turn, the main screen, the wallpaper), and the main
screen's picture fitted to it as `wallpaper.png`. The greeter reads the
selected user's file through the settings store, takes those keys alone
and applies them as changed settings; a file that does not parse gives the
shipped look, and `tokens.kdl` and `settings.kdl` are never read.
`isle setup` makes the user's directory. Rejected: AccountsService's
extension properties, which cannot carry a picture; a root helper reading
each home, as cosmic-greeter's daemon does.

**B142 · A greeter that cannot draw gives way to tuigreet.** Built in
P14b. Each start that has not yet drawn its face is counted in the
greeter's state (`/var/lib/isle-greeter`); the third within a minute
execs tuigreet with P14a's arguments, and a drawn face clears the count.
A greeter started within ten seconds of handing greetd a session says the
session did not start. The console keys are the other way out: they act
with Ctrl and either Option or Cmd, so a PC keyboard whose Alt is read as
Cmd still switches with Ctrl+Alt+F-key (P5 had required Option, found in
P14b's VM run). Rejected: relying on the console keys alone, which a
greeter that dies before reading keys never takes.

**B143 · The lock's field edits as a macOS text field.** Built in P14b, on
the lock and the greeter alike, widened after the host run at the user's
asking. The field holds a caret and a selection (`isle_ui::edit`, its
capacity set once so an edit never leaves a copy behind). Its keys are read
from the physical chord before translation, which had turned them into
keys the field dropped: Left and Right, with Option by word and Cmd to the
ends, Up, Down, Home and End to the ends, Shift extending the selection;
Backspace and Delete by character, Option by word, Cmd to the end; Cmd+A,
and Ctrl+A, E, B, F, H, D and K as every macOS field takes them; Cmd+V
pasting the clipboard's text without its line breaks; Cmd+C and Cmd+X
doing nothing. A secure field goes by its whole text where a word move
would go, as `NSSecureTextField` does; the greeter's clear question goes by
words. Moves and deletions repeat while held at the keyboard's delay and
rate. Option still types its characters.

**B144 · A prompt's field edits as the lock's does.** `isle_ui::Field`,
the system prompts' field and the wiped one in Keychain and Files, had
taken only typing, Backspace and Return, and dropped every chord. It now
holds the lock's caret and selection (`isle_ui::edit`) and takes B143's
edits as the chords reach it: an app gets Cmd as Meta and Option as Alt,
and the Ctrl keys raw, so the field reads them itself; the shell's
surfaces are translated (B21), so Cmd arrives as Ctrl, Cmd+arrows as Home
and End, Option+arrows as Ctrl+arrows and the Ctrl keys as their motions.
Which it is follows Freya's `TargetPlatform`. Paste reads Freya's
clipboard in an app; the shell's trees have none, so a prompt asks the
compositor, which reads the selection and puts the text into the field.
Copy and cut stay refused. Rejected: leaving shell surfaces untranslated,
which would take Cmd from Freya's own `Input` in the banners' reply.

**B145 · Shift pressed five times toggles Sticky Keys only when asked to.**
Shift pressed five times had always toggled Sticky Keys, silently. On the
host it turned on during a game, where Shift is held and tapped to sprint,
and with nothing on screen a latched Shift and then a locked Ctrl read as
a broken keyboard and a hung desktop. The shortcut is now macOS's: a
setting, `keyboard.sticky-keys-shortcut`, off by default, shown in
Accessibility as "Press Shift five times to toggle Sticky Keys". A toggle
says so with a line OSD ("Sticky Keys On" or "Off"), which shows over full
screen, and the alert sound chosen in Sound. Rejected: Windows' question
before turning it on, which the user passed over for macOS's behaviour.
The latched modifiers' own display stays P20f's 20f.8.

**B146 · Sticky Keys' latched modifiers show in the island.** Chosen at
board 20f.1 (`p20f/sticky-keys.html`), built ahead of the rest of P20f.
Each latched modifier is a `size-island-well` capsule at the rest pill's
trailing end, before the privacy well, in macOS's order (⌃ ⌥ ⇧ ⌘), in the
on-screen keyboard's forms: `colour-accent` with the symbol in
`colour-on-accent` when latched, and a 12 by 2 bar under the symbol when
locked. Over a full-screen window the island keeps a pill of the wells
alone while anything is latched, since a latch over a game reads as a
broken keyboard; the lock, which has its own field, shows none. macOS's
"Beep when a modifier key is set" is a setting,
`keyboard.sticky-keys-beep`, off by default, which plays the alert sound
for each latch and lock. Rejected: macOS's plates in the top trailing
corner, where Isle's banners stand.

**B147 · Store stays beside CachyOS's Package Installer, and reads AUR scripts
first.** Chosen 2026-11-22 with Package Installer 2.0 installed beside it. The
two cover the same catalogues; Store is kept for Isle's look and for the split
it makes with Software Update (one password, the menu's counts, Update
Everything, its own notes), where CachyOS's is a Qt window with its own system
update. From CachyOS's it takes the review before an AUR build: Get's sheet
shows the PKGBUILD and the install script it names, fetched from the AUR, with
the lines that deserve a look marked and why (fetched or decoded code run, root
asked for, downloads outside the checked sources, setuid or world-writable
files, home folders, services started, plain http). A sheet with marked lines
says Install Anyway. Rejected: pointing "Store…" at CachyOS's installer. The
installer itself leaves the platform under B148.

**B148 · The platform is Arch with CachyOS's repositories; Isle owns what the
user sees.** Chosen 2026-11-23. CachyOS supplies packages and tuning: its
kernel with the prebuilt NVIDIA modules, the CPU-optimised repositories (mesa
moves with their LLVM, updates §For the plan), Proton-CachyOS and Wine-CachyOS,
the gaming meta package, `cachyos-settings` (sysctl, zram, udev, modprobe,
`game-performance`), the ananicy rules, hooks, snapper support, keyring and
mirrors. Isle owns every window and setting the user meets, so CachyOS's own
front ends leave: `cachyos-hello`, `cachyos-packageinstaller`,
`cachyos-kernel-manager`, the fish and zsh configs, the Plymouth animation,
the wallpapers and `cachyos-micro-settings`. Nothing installed depends on
them. Where Isle wants a tuning value of its own it adds to CachyOS's, as
B134's ananicy rule does, or overrides it with a drop-in; it does not take the
job over. Rejected: plain Arch with only CachyOS's kernel (DKMS NVIDIA builds,
and mesa and the rest no longer built together), and keeping the full install
with its front ends beside Isle's (two stores, two welcome and update windows).

**B149 · Store updates the system; Software Update is Isle's.** Chosen
2026-11-23, revising P14e's split. With the system in Settings and apps in
Store, an app from the repositories (Claude Desktop, say) appeared in Software
Update and not in Store, which installs and removes it. Store's Updates now
leads with a System section: everything pacman installs from Arch's and
CachyOS's repositories, the kernel, drivers and libraries in one row and each
app from them below it, "With the system", under one Update, since pacman
upgrades all or nothing. It is called System, not CachyOS: on this machine
more of it comes from Arch's `core`, `extra` and `multilib` than from
CachyOS's own repositories; the catalogue and its badge take the same name.
Update Everything runs the system first and the
AUR last. Store says a restart owed and offers Restart…, and its notes name
the system. Settings › Software Update keeps Isle's build, the restart owed and
automatic checks, and does not mention Store; its count in the system menu
is Isle's, Store's is the system's row, its apps and the other catalogues'.
Rejected: keeping the system in Settings (the store that installs an app
cannot update it), and an Update per repository app (a partial upgrade).

**B150 · Updates waiting show in the island, and Control Centre's Updates
opens them.** Chosen 2026-11-23, revising P14d choice 20 and P1's Updates
module. With waiting updates no glyph, nothing on screen said they were there
short of opening a menu. The island's Updates glyph now has a third form,
`download-simple`, while updates wait, beside `arrow-circle-up` while one runs
and `arrows-clockwise` while a restart is owed; like every island glyph it can
be set to always or never show. The Updates module has no page: a click opens
Store's Updates for anything but Isle's build, Settings › Software Update for
that, and the module keeps its state line and count. Rejected: the page with
"Install updates…", two clicks to reach the one thing it offered.

**B151 · Energy's Sleep after is a time of its own.** Chosen 2026-11-25,
revising P20h choices 7 and 8. "Prevent automatic sleeping when the display
is off" left the computer to sleep a minute after the screens went off, with
no say in when, and tied sleep to display off. Energy now has Sleep after,
`energy.sleep-after`, in minutes from the last input, with Lock Screen's
choices and Never by default. Sleep no longer waits for the screens to go off
and display off set to Never no longer stops it. A hold of either kind still
keeps it off; one that ends past its time, or a time set past the idle time,
leaves the `sleep-grace-ms` minute first. Waking from sleep counts as input.
Rejected: keeping the switch beside a time (two controls for one choice), and
counting from display off (a second clock to reason about).

**B152 · Keychron peripherals are read from their receivers, beside UPower.**
Chosen 2026-11-28. The kernel and UPower know nothing of a Keychron keyboard's
or mouse's battery through its 2.4 GHz receiver, and see each receiver as
several unnamed input nodes. `isle-keychron` opens Keychron's vendor hidraw
nodes (the user has them through `70-isle-hidraw.rules`) and reads what the
receivers and devices answer and push: the paired product, so the device has
its name and kind; a mouse's battery, charging, DPI stages and report rate on
the Ultra-Link 8K; a keyboard's battery, charging and default layer (its
Mac/Windows switch) where its firmware answers `a7 f0` and `a3`, which the
Q6 Max does with the patched firmware in `keychron-2026.md` §5. The compositor
adds the batteries to UPower's list, so Batteries, the island and the
Devices widget show them unchanged, and a keyboard's switch is its profile
while the profile is Automatic. A receiver's input nodes are the device it
paired: they take its name, under which Keyboard's and Mouse's settings are
kept, so a mouse's settings reach all its nodes; a mouse receiver's key node
is not listed as a keyboard, nor a keyboard receiver's pointer node as a
mouse; and Keyboard lists a name once however many nodes carry it. Evidence: `keychron-2026.md`. Rejected: the
out-of-tree `keychron-battery` kernel module (mouse only, and a module to
keep building for each kernel), and leaving it to Keychron's web Launcher.

**B153 · A mouse's own settings are shown, not set.** Chosen 2026-11-28 at
the Keychron devices gate (`docs/work/rust-desktop/keychron/devices-1.html`).
Settings › Mouse shows a Keychron mouse's battery beside its name and, under
Isle's pointer settings, its DPI as the stage table with the stage in use
marked and its report rate in Hz, each saying it is changed on the mouse;
asleep or away, the last values stay dimmed with when they were read. A
press of the mouse's DPI or rate button raises an OSD: the DPI with a pip per
stage, the rate as a line. Keyboard names a keyboard's battery and says when
Automatic follows its Mac/Windows switch. Rejected: setting DPI and rate
from Isle (the receivers' set commands are not decoded, and the mouse keeps
its own), and a Control Centre module for them (Batteries already carries
the battery, and the rest is set up once, not glanced at).

**B154 · A window's menus are drawn by the shell, outside the window.**
Built in P20a, route A of the 20a.1 spike (`p20a-menus.md`). An app
exports a context or pop-up menu over DBusMenu at a path and shows it
through `isle_menu_v1` (`isle_titlebar_v1` version 6) with a rectangle in
its own points, a side and whether the keyboard opened it; the compositor
reads the tree and draws it with `isle_ui::Menu` in the window menu's
placed surface, flipped and slid onto the screen, its submenus from the
same tree. The compositor holds the grab: the keyboard is the newest
menu's, a press anywhere else ends the chain and reaches nothing, focus
returns to the window in the same frame. The choice goes back as
DBusMenu's `clicked` before `closed`, so a `closed` alone is a dismissal.
`isle-app` shows every `isle_ui` menu host through it when the compositor
offers it and keeps the in-window overlay otherwise. In the VM it put a
Files context menu on screen 24.4 ms after the press at the median, where
the in-window menu took 38.3. Rejected: app-drawn menu windows (slower, and
a kept one needs parking), real `xdg_popup` surfaces (winit cannot make
them), and drawing into surfaces `isle-app` makes on its own connection
(Freya off a window, input routed by hand).

**B155 · Menus follow muda's model, in the bar and by a window.** Chosen
2026-11-30. An app's DBusMenu tree is its menu bar in its order, with
Isle's System menu before it; standard items carry an `isle-role` that Isle
runs (About, Hide, Quit, Minimise, Zoom, Close and the like) or labels
for the app (Settings, the edit items); top-level `app`, `window` and
`help` roles get Isle's title, window list and search field. A menu filled
only on asking is filled as the tree is read, and an empty one is not
drawn. An app that marks no roles (Electron, Qt, GTK) has its About,
Settings and Quit moved into Isle's app menu and its Window and Help menus
taken as those roles. A context menu's role items run as the bar's do.
Rejected: drawing an app's menus only as it gives them (an Electron app's
About and Quit would sit in File and Help, unlike every other app's).

**B156 · Keep on top is a window on every desktop, over the rest.** Built
in P20a. Keeping a window sets its record to desktop 0 (every desktop of
its output); unkeeping puts it on the desktop in view, or back on 0 for an
app assigned to all. Its layer is over windows and under picture in
picture, on full-screen and split Spaces too, and it is hidden on any
screen whose full-screen game is in view, whether or not the game has
focus (B30). Mission Control shows it on every desktop with no badge, as
macOS shows a window assigned to all desktops. Moving it to a desktop lets
it go; a switch focuses the desktop's own window first. `pin` toggles it
with no chord by default, and the flag is not saved. Rejected: a badge in
Mission Control, keeping the flag across launches.

**B157 · Picture in picture is placed and kept by the compositor.** Built
in P20a. A window titled "Picture in picture" (any case, hyphens as
spaces, as Firefox and Chromium write it) or tagged `picture-in-picture`
through `xdg_toplevel_tag` opens without focus in the corner it last used
on that screen at its last size, first in the bottom trailing corner at
480 points; a second takes the next free corner. It keeps its aspect
between 240 points and a third of the screen's width, the corner fixed
through any resize; a drag snaps to the nearest corner or the one it was
thrown toward, and a release with Cmd leaves it where dropped. It is over
kept windows on every desktop and full-screen app, hidden under a
full-screen game, and out of the switcher, Mission Control, Show Desktop,
places and restore; the `pip` domain keeps each screen's corner or place
and size. Rejected: recognising Document PiP windows (their title is the
page's), PiP for players without a PiP window (Keep on top serves them).

**B158 · Focus moves by direction to the nearest window in a 45° cone.**
Built in P20a. `focus-left`, `-right`, `-up` and `-down`, with no chord by
default, focus and raise the window whose centre is nearest the focused
window's (the screen's middle with none) within 45° of the direction,
among windows seen on every screen's current desktop, kept and PiP
included, dialogs, hidden and minimised ones not. Nothing found, nothing
moves. Rejected: a stacking-order walk (it ignores where windows are),
default chords (P5 leaves these unbound).

**B159 · Quick Look goes full screen in place, and panels follow any
parent.** Built in P20a for P15b's compositor cuts. A window over its
caller (`isle_float_v1`) may go full screen over its caller and every
window on its screen, not on a Space of its own, and back over its caller;
Files puts Quick Look there by ⌥⌘Y or its zoom. A dialog that resizes
itself keeps its middle and top and stays whole on its screen. The
portal's `x11:` parent handles resolve to the Xwayland window, so an Open
or Save panel from an X11 game floats over it. Escape cancels a drag at its
source; ⌘Tab carries one into the app brought forward. Rejected: a
full-screen Space for Quick Look (macOS keeps it over Finder).

**B160 · One way to edit text.** Text selection kept breaking one field at
a time, and each fix was a patch to that field. Isle had five editors with
four chord tables: Freya's editor under `TextField`, `SearchField` and the
banners' reply; `isle_ui::Field`; the lock's field; Spotlight's query; and
the widget gallery's search, which took typing and Backspace only. In
every app the Mac chords were dead: `isle-app` provided
`TargetPlatform::MacOs` in its frame's scope, and Freya reads the platform
from the window's root, so the editor ran as Linux and Cmd+A typed "a".
The tests passed because they provided it at the root. Now an app calls
`isle_ui::use_mac_editing`, which puts it at the root, and the test helper
calls the same function. Freya's editor (the fork) takes Control+A, E, B,
F, P, N, H, D and K as a Mac does and types nothing on a Cmd or Control
chord. `isle_ui::edit::read` is the one table for the fields Isle edits
itself, and Field, the lock, Spotlight and the gallery all read through
it; Spotlight and the gallery get a real selection, and `Field` the
pointer. `SearchField` and the banners' reply are `TextField`s. A focused
field had also kept every key from its window, so Cmd+Q, Cmd+W and Cmd+,
did nothing while one had focus; it now keeps only typing and the edits.
One conformance test runs every chord through each kind of field. Rejected:
fixing the Settings search alone, and making a sixth editor to replace
Freya's, which would lose its IME, undo and pointer handling.

**B161 · Freya 0.6, on winit 0.31 with its data device turned off.** Isle
follows the fork's `main` onto upstream 0.6 and winit 0.31.0-beta.4, and
Smithay's winit backend moves with it. winit 0.31 opens its own
`wl_data_device`, which Freya drives: it tells the compositor on every move
of a drag that the window takes nothing, and the compositor keeps one answer
per client, so Isle's own device lost every drop. Isle's apps build their
event loop with `with_data_transfer(false)`, added on the `alexparlett/winit`
fork, and keep their data device (⌥ and ⌘ choosing at the compositor, Copy or
Move offered together). Rejected: Isle's drops through Freya's drag API, which
takes one action per decision.

**B162 · HDR is a switch per screen, changed only by a modeset.** Built in
P22. A screen offers HDR10 when its EDID lists ST2084 and its connector has
`Colorspace` and `HDR_OUTPUT_METADATA`. Settings › Displays' High Dynamic
Range is off by default and goes through B96's Keep alert, so a screen left
black reverts by itself. Colour state (`Colorspace=BT2020_RGB`, the EDID's
own volume as the metadata) changes only in a modeset commit, so a switch
relights the screen, on a 10-bit swapchain (XB30, then AB30) or else 8-bit,
which Displays says. HDR never outlives the session: an HDR output is
turned off with its colour reset when the session leaves the console,
Smithay's disabling commit resets it at exit, the greeter is always SDR,
and an identity gamma ramp is loaded before an HDR modeset. A display's
kept change writes every `output` key that differs from the saved one, so
HDR survives the next settings write. Rejected: switching by itself for a
full-screen HDR client (every switch blanks the screen), colour state in a
commit of its own (it hung NVIDIA in the niri fork), a game's own metadata
sent to the monitor.

**B163 · SDR is blended as before, and encoded to PQ in a final pass.**
Built in P22. An HDR screen's frame is composited into an FP16 intermediate
in extended sRGB (BT.709, gamma 2.2 mirrored below zero, 1.0 the reference
white) with its own damage tracker, so window textures, the shell's Skia
surfaces, the wallpaper, glass and shadows draw unchanged, and an idle HDR
screen draws no frames. One pass then decodes 2.2, scales by SDR Brightness
(`sdr-white`, 203 cd/m² by default, 80 to the panel's peak, live without a
modeset), converts to BT.2020 through SDR Colour's matrix (B164), applies
night light, clips at the EDID's peak and encodes PQ. Glass blurs in half
floats, its saturation stopping at 1.0 or at an HDR texel's brightest
channel. The shell stays 8-bit sRGB. Rejected: KWin's space (10-bit
BT.2020 with 1.0 the peak, so every SDR path converts), linear FP16
(translucency and edges look different), blending in PQ (an
approximation), NVIDIA's plane colour pipeline (PQ curves only, stages that
cannot be bypassed, disabled in KWin), the PQ encode on the CRTC.

**B164 · SDR content is stretched to the panel's gamut by default.** Chosen
by the user at P22's host run: with HDR on, exact BT.709 looked washed out
beside SDR mode, where this panel stretches sRGB towards its near-P3 gamut.
SDR Colour (`sdr-colour`, 0 to 2, default 1) mixes the final pass's matrix:
0 is BT.709 exactly, 1 the panel's primaries from the EDID's base block, 2
BT.2020's. HDR surfaces are converted through its inverse, and the PQ
pointer widened alike, so HDR content stays exact. Rejected: exact BT.709
alone, and EDID colour primaries from libdisplay-info's default, which on
this monitor are sRGB's.

**B165 · HDR clients are converted by Isle, and colour management is served
on every screen.** Built in P22. wp-color-management-v1 version 3, ported
onto the Smithay fork (B6), advertises the features, transfer functions
and primaries that nested gamescope and Mesa's WSI check before offering
HDR and scRGB, never the deprecated `srgb`; no ICC and no colour
representation. Each screen's preferred description is BT.2020 PQ with SDR
Brightness as its reference and the EDID's peak as its target when HDR is
on, else sRGB primaries with gamma 2.2; `preferred_changed` follows a move
or a setting. A surface described otherwise is converted into the blend
space in the clip shader, or in its own element when unclipped: its
transfer decoded, its primaries converted by matrix, its reference scaled
to the screen's white, and BT.2390's EETF applied when its mastering peak
is above the screen's; Windows scRGB and BT.2100 are clamped, never
tone-mapped. Isle sets no HDR variables for games: proton-cachyos's
`PROTON_ENABLE_WAYLAND=1 PROTON_ENABLE_HDR=1` or nested `gamescope
--hdr-enabled` is each game's launch option. Rejected: the community
fork's GLES shader overrides (in the renderer file upstream changes most;
Isle's own maths moves to Vulkan when upstream has a renderer there).

**B166 · HDR10 is scanned out as it comes, or composited.** Built in P22.
With HDR on, the final pass ends scan-out, except for a full-screen window
described as BT.2020 PQ (Windows BT.2100 included), topmost but Isle's own
pointer, with night light not warming: it goes straight to the primary
plane, the pointer encoded in PQ at SDR Brightness for the cursor plane,
which has no colour pipeline, and async flips and VRR work as on SDR. If
Smithay composites such a frame instead, it is drawn again through the PQ
pass and the reason logged. SDR and scRGB games on an HDR screen are
composited and so never tear (B88). The monitor keeps the EDID's metadata.
Rejected: tone-mapping a scanned-out game, and a metadata change outside a
modeset.

**B167 · Everything captured from an HDR screen is SDR.** Built in P22.
Elements built for a picture take an SDR target, so an HDR window is
tone-mapped (BT.2390) into SDR's white and SDR content is never converted:
screenshots, image-copy, PipeWire streams and the recorder, the colour
pick, window captures and the switcher's and Mission Control's previews,
from one place with no extra pass. A screenshot of the SDR desktop equals
one taken with HDR off. Rejected: 16-bit PNGs with `cICP` and 10-bit PQ
streams (the portal carries no colour information, OBS reads no transfer
function from a stream, WebRTC fails on HDR10, viewers wash out `cICP`
PNGs).

**B168 · What was open comes back at every compositor start.** Built in
P20b. The compositor keeps a `restore` record: each running app with a
desktop entry, its windows back to front with their screen's identity,
desktop and hidden or minimised state, apps kept running with no window
(B20, B55), the front app and the dialog's checkbox. It is worked out from
the window list on every change and written only when it differs. Games,
PiP, windows with a parent, untitled windows and clients with no desktop
entry are left out; a full-screen Space or Split View pane is noted on the
desktop it sits beside. The session's end freezes the record when it
starts asking apps to quit, so log out keeps the session as it was, and a
cancelled end starts it again. Restore runs at every start, a crash's
restart included, after Login Items from one autostart read, skipping apps
an entry starts or that still run; never in the greeter, a safe start or
with `ISLE_RESTORE=0`. A launched app's next windows take its noted places
in mapping order for two minutes, an absent screen giving the main one;
launches open behind but the front app's, and Login Items started beside a
restore open behind while the front app's windows are due. isle-session
sets `ISLE_RESTART` on every start after its first, so the dialog's
unticked box skips a sign-in, not a crash. Desktop's "Reopen apps when
logging in" turns it off. Rejected: `xdg-session-management` (places by app
already give a window its box, and the content is each app's), restoring
Spaces and Split View pairs, matching windows by title.

**B169 · Isle's apps reopen their windows unless told not to.** Built in
P20b. Desktop's "Close windows when quitting an application", off by
default, is read by `isle-app`; Files, Settings, Monitor, Keychain and
Cleaner reopen their windows only while it is off, and always when
launched by a restore (`ISLE_RESTORED=1`), as macOS's "Reopen windows when
logging back in" does. Isle's apps abort after their panic message, so a
panicking app leaves a core and a record and unwinds into nothing freed.

**B170 · An app that crashes is said, from `systemd-coredump`'s records.**
Built in P20b. The worker follows the user's journal for the coredump
message; a record whose cgroup is a scope the launch path made, or whose
pid had a window, names its app, and the process registry keeps an app's
pids, scopes and last windows for a minute after they go. "{app} quit
unexpectedly." is posted, as an Isle notification with Reopen and
Report… as buttons, only when the app has no window and no process a
second after the record, at most once a minute: a browser's renderer
crashing says nothing. Reopen restores its last windows to their desktops;
Report… writes the summary and stack under `crashes/apps/`, the last
twenty kept. Rejected: exit statuses from the launch path (a D-Bus-activated
app is not Isle's child, and a scope has no exit code), pidfds alone (a
quit and a crash look the same).

**B171 · Login Items are two groups, as macOS 13's.** Built in P20b.
Settings › General › Login Items lists "Open at Login", the autostart
entries that are apps the Apps grid shows, with + through the app picker
and − deleting a user entry or hiding a system one with a `Hidden=true`
copy; and "Allow in the Background", every other applicable entry and the
user units the user enabled, each with a switch, disabled through the user
manager's D-Bus. Isle's own units are locked; an entry for another desktop
says where it starts; vendor-enabled units are not listed. The page
watches the folders while shown. The Apps grid tile's Open at login toggles
the same user entry. Rejected: listing vendor-enabled units.

**B172 · Holds are of two kinds: the display, or only the computer.** Built
in P20h. A Claude session's keep-awake never reached Isle: Chromium sends
an app's suspension hold only to `org.gnome.SessionManager` or
`org.freedesktop.PowerManagement`, and Isle owned neither. The worker now
serves `org.freedesktop.PowerManagement.Inhibit` beside ScreenSaver, on one
cookie map, each cookie marked by kind and dropped when its caller leaves
the bus; `HasInhibit` follows. A display hold stops every step of idle:
idle-inhibit on a shown surface, ScreenSaver, the portal's Idle, logind's
`idle` block, a game in front. A sleep hold stops only sleep:
PowerManagement, the portal's Suspend (P11 choice 28 revised), others'
logind `sleep` block, a sound playing, a screen being cast, and
ScreenSaver's "Playing audio", which Firefox sends for sound alone. So an
app's keep-awake keeps the computer up and lets the screen dim, lock and
turn off, as on a Mac. Energy's "Apps that keep the display on"
(`energy.display-apps`) counts a listed app's sleep holds as display
holds, matched by pid through the process registry or by the name it gave.
Holds are listed with their kind (`idle` or `sleep`, as logind writes
them) in `isle idle`, Monitor and Energy. Rejected: every PowerManagement
hold keeping the display on (music in a browser would keep the screen lit
all night), and serving `org.gnome.SessionManager`, which apps read as
GNOME.

**B173 · Sleep is idle's last step, through logind.** Built in P20h, timed
by B151. The sleep step calls logind's `Suspend(false)` as the session
dialog's Sleep does, so the lock is on every screen first; a refusal is
logged and not tried again before the next input, and no hold of either
kind may be in force. Back from an idle sleep the screens come on to the
lock. Rejected: hibernation and scheduled wake.

**B174 · Keep Awake is the user's own hold.** Built in P20h. A Control
Centre module, in the gallery and not the default grid, with a page for
how long (until turned off, 1, 2 or 5 hours); it ends then, at log out or
when the compositor restarts, and is never saved. "Keep the display on"
(`energy.keep-awake-display`, on by default) makes it a display hold, else
a sleep hold; locking by hand locks either way. The island shows
`isle-coffee`, drawn on Phosphor's grid, filled for a display hold and
outlined for a sleep hold, Show when active by default; apps' holds show
no glyph. `isle awake [--display] [-- command…]`, as macOS's `caffeinate`,
takes a hold through the session interface, named by its command, until
the command exits, Ctrl+C or the CLI leaves the bus, and passes the exit
status through.

**B175 · Energy says what keeps the computer awake.** Built in P20h. Under
Energy Mode and Sleep after, "Wake for network access"
(`energy.wake-for-network`, off by default) sets magic-packet wake on every
wired and Wi-Fi profile through the network service, disabled when no
device reports wake support; "When the power button is pressed" shows the
session dialog (the default), sleeps or locks, and while locked the key
still wakes the lock's face. "Keeping this computer awake" lists every hold
live with its app, its kind and its reason; a hold's ⋯ menu adds or
removes its app from the apps that keep the display on. Isle's own holds
(Keep Awake, logind, screen sharing) show by glyph. Rejected: the lid,
battery actions and power-failure start, which stay logind's and the
firmware's.

**B176 · An update is a full upgrade in a unit of its own, with one
password.** Built in P14d, revised by B149. The compositor checks on the
worker, half a minute after login, hourly, after waking, on Check Now and
after every run (`updates.check`, on by default): `checkupdates` against a
temporary copy of the sync databases, Isle's commit against `git
ls-remote` of its branch, and for Store Flathub's `remote-ls --updates`
and the AUR's `paru -Qua`; a failed check keeps the last good list and
says why. The system's run is `pkexec pacman -Syu`, every question taking
its default; nothing installs without the full upgrade. Every run is
`isle update run` in a transient user unit (`isle-update.service`), so it
outlives Settings, Store and the compositor, writing
`$XDG_RUNTIME_DIR/isle/update.json` whole on every change, which the
compositor watches and publishes on `Updates1` and `isle update`. Isle's
polkit action for pacman (`auth_admin_keep`) makes one password cover a
run's every call. Exit codes decide: pkexec's refusal is "Permission was
not given", any other failure takes pacman's or paru's last `error:` line.
Stop ends a download or a build and is refused while a transaction holds
the lock; a lock with no pacman running is said as one an unfinished
install left. Rejected: downloading in the background (pacman's cache is
root's), Stop during a transaction, a run as a child of its window.

**B177 · Isle updates as a package from its branch, through paru.** Built
in P14d. `isle-git` is not in the AUR, so `isle update run` writes a paru
config of its own under `~/.cache/isle/updates/`, including the user's,
with a PKGBUILD repository holding `pkg/arch/PKGBUILD` fetched from the
branch it builds (one shallow blob-less fetch), else the copy compiled
in. With Isle's commit waiting, paru runs the system's upgrade instead, in
repository and PKGBUILD mode with `isle-git` named, which never looks at
the AUR. The build's cargo target sits beside the PKGBUILD, so an update
rebuilds only what changed. A terminal's `paru -Syu` leaves Isle alone;
the running compositor keeps its build until the next sign-in. Rejected: a
section in `/etc/paru.conf` (a `Url` repository builds the default branch,
a `Path` under `/usr/share` cannot be built in), and Isle building or
installing itself beside paru.

**B178 · A restart owed is computed, and said until the restart.** Built
in P14d. The compositor reads three reasons at start, after each run and
hourly: the running kernel's module tree gone, the loaded NVIDIA module not
the installed `nvidia-utils`, a running compositor or `isle-session`
replaced on disk. Nothing is stored, so a terminal's upgrade raises it too.
It is said by the island's `arrows-clockwise`, the system menu's "Restart
to finish updating…", "Update installed" with Restart…, Store's Updates and
Software Update; Restart… is the session dialog's restart for every
reason. Isle never restarts itself. "Couldn't install updates" with Show
Details… is posted for a failed or refused run; nothing is posted for
updates becoming available.

**B179 · Store names the catalogue of everything it shows.** Built in
P14e, revised by B149. Store (`isle-store`) is a Freya app on Files'
window and sidebar pattern over four catalogues behind `isle-catalog`:
System and Flathub from AppStream (`archlinux-appstream-data`, Flathub's
appstream through `flatpak`), where an app is a component with a desktop
entry and a library or tool is never listed as one; the AUR through its
RPC, with its own facts and a warning that nothing there is checked; and
the AppImages Isle registered from `~/Applications`, updated from their
own update information through `appimageupdatetool`. Every app wears its
catalogue's badge, search is grouped by catalogue, and each catalogue has
a page saying who stands behind it. Discover is a list Isle ships with
daily rows by category; Browse is AppStream's categories. Flathub installs
name their installation, AUR installs take their dependencies from the
repositories and ask one password, and Store's runs post notes in its own
name. Rejected: snap, ratings, accounts and downgrades.

**B180 · What an install brings and a removal takes is said first.** Built
in P14e. Get lists the packages an app brings, with versions and sizes
(`pacman -S --print`, the AUR's info, `flatpak remote-info`), before the
password; an app that brings nothing starts at once. With system updates
waiting, Get from System is Update and Install (`pacman -Syu --needed`)
and the AUR waits until they are done, since pacman never does a partial
upgrade. Remove lists what goes (`pacman -Rs --print`) and runs `pacman
-Rns`, keeping changed settings as `.pacsave`; a package another needs is
refused, naming it, and the system's core (base and its dependencies,
HoldPkg, the running kernel, boot loaders, `isle-git`) is never offered for
removal, nor a package whose removal would take one. Flathub's removal
keeps the app's data; an AppImage goes to the Trash. Optional extras are
offered on the app's page, never installed for you.

**B181 · Monitor samples only while it is seen.** Built in P19a. The
compositor marks a window suspended when it is parked, wholly covered by
opaque regions on every output it touches, or under the lock, worked out
when a redraw is queued, and tells the app through `isle_visibility_v1`
on the titlebar manager's version 4, since winit drops xdg-shell's
`suspended`; `isle_app::use_shown()` hears it. Monitor samples on the
worker only while one of its windows is shown, and its graphs keep the gap.
`isle-sysinfo` grows readers that take a root (processes, memory, disks,
GPUs, network, sensors, power), so the System widget's sample pays nothing
new (B130); a process is keyed by pid and start time, so a reused pid
starts afresh, and its Memory is Activity Monitor's footprint (`RssAnon +
RssShmem + VmSwap`). `Windows1`'s `WindowInfo` carries a pid, so a process
holding a window takes its app's name and icon, and `Session1.Holds()`
lists the compositor's holds with their clients' pids. Rejected: the
`procfs` and `sysinfo` crates (neither reads fdinfo, NVML or sock_diag,
and both read more than is shown).

**B182 · Monitor reads what an unprivileged user may, and says what it
cannot.** Built in P19a. NVIDIA's figures come from NVML, by PCI slot, its
open module having no DRM fdinfo or hwmon; amdgpu's and Intel's from DRM
fdinfo, once per client id, and sysfs. Per-process network is TCP through
one `NETLINK_SOCK_DIAG` dump a sample, sockets joined to the user's
processes by fd and to another user's by a cgroup of one; UDP, which the
kernel counts per socket nowhere, is said in the footer. CPU package power
is RAPL where readable, else an APU's PPT in either unit; Isle never
loosens `energy_uj` (CVE-2020-8694). Energy impact is relative: 1 per 10
ms of CPU a second, 1 per percent of a GPU, 1 per 100 context switches a
second. Preventing sleep is logind's block inhibitors and the compositor's
holds. Rejected: a privileged BPF helper for every protocol (a system
service with `CAP_BPF`; a packet after cut-over), v1's nethogs (it sniffs
every packet and needs capabilities).

**B183 · A signal lands on the process aimed at.** Built in P19a. Quit,
Force Quit, Stop, Continue, Send Signal and Priority open a pidfd, check
the process's start time against the row's, and act through it, so a
reused pid is never signalled. Refused by the kernel, Monitor runs
`isle-process-helper` through pkexec under Isle's own policy
(`io.github.alexparlett.Isle.Monitor.policy`, signal and priority at
`auth_admin_keep`), which repeats the check and refuses pid 1, the
compositor, `isle-session`, a user's systemd manager and its callers; Quit
is disabled for the session's own. Priority sets nice (19 to −10) and,
when the process leads an app's scope, the scope's `CPUWeight` (10 to 500)
through the user manager, since the `cpu` controller makes nice order
threads only within a cgroup. Rejected: nice alone, pkexec's bare
`auth_admin` prompt naming the binary.

**B184 · Apps share a table and a graph.** Built in P19a. `isle_ui::table`
sorts, resizes and reorders columns, selects with ⌘ and ⇧, type-selects,
discloses a hierarchy, builds only the rows that show, and holds its order
while the pointer is over it, a key is fresh or a menu is open; its rows
are unkeyed, since Freya loses a component's scope inside a keyed element
that moves far. `isle_ui::graph` draws series stacked or mirrored, with
gaps, a 1-2-5 scale, the stepped glide and a focusable summary, as one SVG
a sample. Monitor keeps its views, columns, sort and Update Frequency in
its `isle-state` domain, with no Settings window. Rejected: moving Files'
list view onto the table, which carries rename, drag and spring-loading.

**B185 · Keychain fetches one secret per click, over its own calls.**
Built in P19c. `isle-secrets` lists the Secret Service's items with
`SearchItems`, labels, attributes and dates only, and calls `GetSecret` in
one place, `isle_secrets::fetch`, for one item, from Show, Copy or Edit;
the value is held zeroed-on-drop and dropped when the click's work ends.
It makes its own Secret Service calls, taking only oo7's key exchange and
AES, since oo7 0.6 refuses go-keyring's content type, and opens an
encrypted session where the service offers one. Lists follow the
service's signals; a missing or frozen service is said within three
seconds while Wi-Fi and SSH keys list on. Kinds are code: logins by schema
or by a user and a server, Wi-Fi shown on its network, everything else an
app's, named by the app that stored it. A storage key's delete says the
app loses what it encrypted. No `isle-secrets` type prints a value; a
canary test searches the logs and every file under the home for one.
Rejected: `oo7::Keyring` (it picks the file backend when it thinks it is
sandboxed), importing browsers' logins.

**B186 · The reveal gate is Isle's own polkit action, and Keychain holds
the grant.** Built in P19c. Show, Copy and Edit of a secret call
`CheckAuthorization` for `io.github.alexparlett.Isle.Keychain.reveal`
(`auth_self`, active sessions only) with Keychain's own process as the
subject, at the first such click after opening, not at launch. Keychain
keeps the grant until five minutes pass with no input in its windows,
the session locks, or the process ends. It is a gate against a walked-up
session, not a security boundary: any process of the user's can read an
unlocked keyring, as on a Mac, and Freya keeps its own copy of a drawn
value. Rejected: `auth_self_keep` (in the VM its grant outlived ten
minutes with or without use, so it cannot end on idle).

**B187 · A copied secret is marked, withdrawn, and outlives its window.**
Built in P19c. A copy offers text with `x-kde-passwordManagerHint` =
`secret`, so clipboard history skips it; `isle-app`'s secret selection
zeroes it when cancelled and reports when another copy replaces it. After
"Clear copied passwords after" (30 to 300 s, 60 by default), unless
replaced, Keychain withdraws it and the compositor clears the selection.
The process stays after the window closes and after ⌘Q until then, so a
password copied before quitting still pastes. `Shell1.Copied` posts the
island's "Password copied". A shown value hides after "Hide shown
passwords after", when its window is not shown (B181), at the lock and at
close.

**B188 · Wi-Fi and SSH keys are read where each keeps its secret.** Built
in P19c. A saved network's password comes from NetworkManager's
`GetSecrets` for a system-owned profile, from the keyring item Isle's agent
saved for an agent-owned one, and is said not saved otherwise; Keychain
never asks NetworkManager on its agent's behalf, and editing a network is
Settings' Wi-Fi. SSH keys are `~/.ssh`'s files read by `ssh-key` without a
passphrase; "In agent" is read from gcr's inner agent when
`SSH_AUTH_SOCK` is gcr's proxy, which lists every `.pub` whether loaded or
not; Add to agent decrypts in process and sends `ADD_IDENTITY`, so no
`ssh-add` sees the passphrase; a new key is Ed25519 or RSA 3072, encrypted
as `ssh-keygen` does, 0600 in a 0700 folder; Delete moves the pair to the
Trash with Undo, out of the agent first. Rejected: `ssh-add` and
`ssh-keygen` as processes.

**B189 · An AUR build is of the commits Store showed.** Chosen 2026-12-07,
revising B147's review, from a read of CachyOS's Package Installer since
its preview. B147 read the PKGBUILD from the AUR's web view and then let
paru fetch its own copy, so a push between the two went in unseen, an
AUR-only dependency was built unread, and updates (`paru -Sua`) were never
read at all. Store now keeps a git checkout of each package base it
reviews in `~/.cache/isle/store/aur/<base>`, fetches into it without
touching the work tree, and reads the files at the fetched commit: the
`.SRCINFO` for what the package needs, and the PKGBUILD, its install
scripts and the scripts it ships for the sheet. Each AUR package it
needs, by name or by what it provides, is fetched and read the same way;
one neither the repositories nor the AUR has refuses Get, naming it. An
update shows what changed since the installed version (the commit whose
`.SRCINFO` gives that version), flagged on the lines it adds, or the
scripts whole when the history lacks that version; Update All and Update
Everything review every AUR package in one sheet first. The run's part
carries the pins, `;<base>=<commit>,…` dependencies first; the compositor
refuses an AUR part without them, the run checks each checkout out at its
commit (one it lacks fails the run before paru starts) and copies them,
without `.git`, into a PKGBUILD repository of its own, `isle-reviewed`
(paru does not follow a linked folder). paru installs the packages the
run names from that repository alone (`-S --mode=pkgbuilds`), so what
they need is built from it and marked as a dependency, with the AUR's
addresses pointed at nothing, so it cannot fetch a recipe nobody read.
An update names the pinned packages already installed. git runs with no
hooks or filters. Rejected: walking one sheet per package through
Update All, and keeping the pins in a file beside the checkouts, which
would let any later run build whatever was last reviewed.
Rejected: `paru -B -i` on the folders, which installs every package
explicitly and every package of a split base; `git archive` into the
repository, which expands `export-subst` from the commit message, text
the review never showed.

**B190 · CachyOS's update notice is read before the system updates.**
Chosen 2026-12-07, from CachyOS's Package Installer. CachyOS's pacman asks
the user to accept a notice (`iso-stats.cachyos.org/api/v2/last_update_notice`)
before a system update and keeps the accepted id in
`/var/lib/pacman/local/CACHY_UPDATE_NOTICE`; under `--noconfirm` it is
accepted unread. Where `pacman.conf` has a `cachyos` repository, the check
fetches it (10 s, 64 KiB) whenever the repositories have updates and puts
an unaccepted one in the status. Store shows it on a sheet before any run
that updates the system (Update, Update Everything, Get with updates),
and Get's sheet repeats it; `isle update status` prints it. A notice that
cannot be read is said, not treated as none.

**B191 · A script's lines are flagged by what they can do.** Chosen
2026-12-07, revising B147's flags. The review flags lines at three
levels: harm (piping a download into a shell, decoding into one, a
reverse shell, reading credentials, `rm -rf` of `/` or home), look
(downloads, network connections, root, writes outside the package,
autostart, services, setuid, TLS checks off, `eval`) and note (an inline
script, an unpinned VCS source, weak checksums only). Rules run on
whole commands, not words, so `curl` on a comment line or in a variable name is
not a download. A PKGBUILD's sources are flagged too: a bare IP or
throwaway host, a remote file with no checksum or `SKIP`. The AUR record
is a script of its own: orphaned or less than 30 days old is look, adopted
is a note. Install Anyway follows harm and look; notes only inform.

**B192 · A `-git` package's update is its source's newest commit.**
Chosen 2026-12-07, from CachyOS's Package Installer (#106). The AUR's
version of a VCS package moves only when someone pushes, so `paru -Qua`
never lists one whose source moved on. The check reads each installed
`-git` package's `.SRCINFO` from the AUR (by its base), takes its first
git source and the branch it follows (none when it is pinned to a tag or
commit), and lists it when `git ls-remote` gives a commit the installed
version (`r<n>.g<hash>` or `r<n>.<hash>`) was not built from, as "latest
commit <hash>". Isle's own package is left to Software Update. Rejected:
paru's `--devel`, which keeps its own database of what it last built.

**B193 · Get says what it removes.** Chosen 2026-12-07, from CachyOS's
Package Installer (#215). pacman asks before removing an installed package
a new one conflicts with and `--noconfirm` answers no, so Get of, say,
`gvim` over `vim` failed. Store reads the conflicts and provides of what
it installs (`pacman -Si`) against the local database, both ways; the
sheet says "It removes vim, which can't be installed alongside gvim", Get
never goes straight through, and the part gains `+replace`, which adds
`--ask=4` to that run's pacman alone. A conflict with a package the
system needs refuses Get. An AUR package that would replace one is
refused, naming it: its build runs through paru, which gives no such
answer.

**B194 · Discover and Browse are the system's; Flathub and the AUR have
pages of their own.** Chosen 2026-12-07 by the owner, revising P14e's
choice 4 and 14e.5, after CachyOS's Package Installer, which keeps each
source to its own page. Discover's features and Browse's categories hold
only apps from the system's repositories, so an app is listed once and
who stands behind it is plain from where it is found. The sidebar's
Catalogues are Flathub, the AUR and AppImages; System's page went, since
Discover and Browse are it. Flathub's page is like the AUR's: how to set
it up when it isn't, the updates waiting with Show Updates, what is
installed from it, and search, which from a catalogue's page is narrowed
to that catalogue ("Search Flathub") and can be widened from its pop-up.
Search from anywhere else still covers every catalogue, grouped, so an
app found only on Flathub is still found by name. Rejected: keeping
Flathub in Discover and Browse with the system's copy preferred, and
Flathub categories of its own, which CachyOS doesn't have either.

**B195 · System is every repository package, described where something
can.** Chosen 2026-12-07 by the owner, revising P14e's choice 5, after
CachyOS's Package Installer. Arch's AppStream describes only Arch's
repositories, so 158 apps only CachyOS's `cachyos` repository has
(Heroic, Brave, VSCodium, Sunshine, LocalSend) were nowhere in Store, and
their AUR namesakes were offered for building instead. System is now
every package `pacman -Ss` lists, each once from its first repository,
in four layers: Arch's AppStream where it describes the package; else an
app when CachyOS's file database says it installs a desktop entry (Store
fetches `cachyos.files` from the repository's mirrors, in pacman's order,
whenever pacman's `cachyos.db` is newer, 6.5 MB, unsigned, since it only
decides what is listed); described by the Flathub component whose id is
that desktop entry's (flatpak's copy where Flathub is set up, else
Flathub's own catalogue fetched weekly, with its icons' addresses); and
Isle's list in `isle-catalog::system` naming and filing the popular ones
still undescribed. An app is one package's: AppStream's, else the first
to claim its desktop entry or name, a plain name before its `-bin` and
`-git` variants, which stay packages. Browse and Discover show apps;
search lists the other packages after the system's apps; an AUR result
the repositories have is dropped from the AUR's group. Rejected: a
hand-kept list alone, which goes stale and misses what nobody listed;
matching Flathub by homepage, which paired `krokiet` with Czkawka.

**B196 · Store says who vouched, what is held back, and can try again.**
Chosen 2026-12-07 by the owner, after CachyOS's Package Installer and its
issue tracker (#195 sorting the AUR, #205 retrying a failed run). A
Flathub app its developer verified, read from AppStream's
`flathub::verification::verified`, wears a Verified mark on its row and
page, and its Developer fact says "verified by Flathub". An update
IgnorePkg holds back, which `checkupdates` drops without a word, is
found by `pacman -Qu` against checkupdates' own database and by matching
IgnorePkg's patterns against the AUR's and `-git` updates; the check
reports them as `held`, Updates lists them under Held Back with no
Update, and the app's page says which version is held. The AUR's search
results put the package named as typed first, then sort by votes, with
Popularity and Last Updated a click away. A run that failed or was
refused offers Try Again, which asks for the same run, pins and all;
one that was stopped or needs a fresh review does not. Rejected: editing
IgnorePkg from Store, which belongs to pacman.conf and its owner.

**B197 · Store reads what an installed package says of itself.** Chosen
2026-12-07 by the owner, after CachyOS's Package Installer's issues #124,
#231 and #147. An installed package's own AppStream metainfo, found
through pacman's local database, describes its app over Flathub's words
and Isle's list, and describes an app built from the AUR, which nothing
else does. An installed package's page lists the services it ships that
can be enabled, with Start Now and at Startup (or at Login for a user
unit), which is `systemctl enable --now`, a system unit's password asked
through polkit; it offers no Stop. A package another installed package provides is "Installed
through" that one, with no Get that would remove it. Installed's package
rows open the package's catalogue entry. CachyOS's file database is
kept only when `gpgv` finds it signed by a key in pacman's keyring, read
as the user; a mirror serving an unsigned or wrongly signed copy is
passed over for the next. Not done: passing `--ask=4` to Get's preview,
since `pacman -S --print` makes no conflict check to fail (pulseaudio
over pipewire-pulse previews cleanly).

**B198 · X11 programs' tray icons through a bridge of Isle's own.** Chosen
2026-12-07 by the owner, after Battle.net under Faugus drew a white tray
window on the host: Wine and Proton dock tray icons only through XEmbed
and, finding no tray, draw one of their own. `isle-xembed`, a helper the
compositor starts when its X11 window manager is ready and again after it
exits (after a pause that doubles with each death), owns
`_NET_SYSTEM_TRAY_S0` with a 32-bit visual, embeds each icon in a 32-pixel
container of its own and publishes it as a StatusNotifierItem on a bus
connection of its own, so `isle-tray` drops it when the connection closes.
The icon is read by `GetImage` on XDamage, cut to its painted part.
Activate, ContextMenu, SecondaryActivate and Scroll are buttons 1, 3, 2
and 4 to 7, sent to the icon as events at the point Control Centre gives,
since rootless Xwayland gives XTest's pointer only to the X window under
the Wayland pointer. The compositor draws no window of the bridge's (found
by XRes, as they carry no `_NET_WM_PID`) and, while the bridge is
installed, no untitled window of Wine's `explorer.exe /desktop`, which is
Wine's own tray and stays mapped after Wine docks with a tray that came
back. Control Centre's right press on an item with no menu became
ContextMenu at the pointer; Control Centre stays open, and the next
override-redirect window mapped soon after, the program's menu, is drawn
and hit above it. A choice in the menu that unmaps it closes Control
Centre; a press elsewhere or Escape closes both, the menu through a press
outside it that the bridge sends to it (a synthetic Escape does not reach
Wine). Rejected: `xembedsniproxy` (it
ships in `plasma-workspace`), the bridge inside the compositor's window
manager (Smithay's `X11Wm` owns its connection, and `GetImage` would wait
on the main loop), hiding Wine's window alone (the icon stays out of
reach).

**B199 · Game Mode holds listed apps back through systemd's freezer.**
Chosen 2026-12-07 by the owner (P12b), after a read of NFUA OS. Each app
is Leave running, Slow down or Pause while a game window is in front,
kept as two lists, `focus.game-mode-slow-down` and `focus.game-mode-pause`,
an app in one at most. Once a game window has been in front for
`timing.game-hold-ms`, the compositor gives the listed apps' scopes, Isle's
`app-isle-*.scope` and any other scope under the user's `app.slice` holding
a process of the app, `CPUWeight=idle` through `SetUnitProperties(runtime)`
or `FreezeUnit`, a freeze trusted only once the scope's `cgroup.events`
says `frozen 1`. The calls run on the worker (B9). A scope holding a game
window's process or an ancestor's, the focused app's scope, Isle's own
processes and Xwayland are never touched, checked against the live cgroups
when acting. An app with a stream playing or recording is slowed down
instead, and paused when the stream ends. Rejected: a manual Gaming Focus
holding apps back with no game; SIGSTOP for processes outside a scope;
IO weight, which the user manager is not delegated; cores of the game's
own, which buy nothing on the host's one-CCD processor; marking a paused
app in the switcher.

**B200 · A held app is thawed before anything reaches it, and a crash
thaws it.** Chosen 2026-12-07 by the owner (P12b). Anything that brings a
held app forward (a focus on its window by any route, a notification's
action or reply, Force Quit) or ends the hold (no game in front, Mission
Control, the lock, the session's end) releases every held app and waits
for systemd to answer before it acts; a later focus request overtakes one
waiting. While an app is frozen it is sent no configure, frame callback,
output change or pointer event, so its socket never fills, and services
skip its bus names. `held.json` in `isle-state` records each scope and its
weight before the first call and is replayed at the compositor's start, so
a supervisor restart after a crash thaws it; the supervisor drains the
compositor's output for at most two seconds, since a frozen app keeps it
open. Rejected: thawing in the background while focus moves, which shows a
hung window; marking the record after acting, which a crash in between
loses.

**B201 · The on-screen keyboard is a keyboard of Isle's own.** Built in
P20f. Its keys come from a keyboard device, `isle-osk`, pinned to the Mac
profile by its name, through the same path as a physical keyboard's
(`key_from_device`), so the engine translates them as the Mac keyboard's,
desktop chords included, and an Isle app gets ⌘ as Super. Its modifiers
always latch, through the engine's Sticky Keys latch, so a latch made on
the panel and one made on the keyboard are one. The lock drops a virtual
keyboard's presses, and this is not one, so the lock's own panel types the
password with no exemption. Shown is a setting,
`keyboard.on-screen-keyboard`, beside Sticky Keys and Slow Keys; ⌥⌘F5,
Control Centre, Spotlight and Settings › Accessibility set it. Rejected:
Isle's injected source, which aims at one window untranslated and so loses
chords; a virtual keyboard or v1's `wtype`, which the lock refuses.

**B202 · Its clicks never move focus.** Built in P20f. The panel is
`Layer::Keyboard`, over the overlay and a prompt's scrim, under the lock
and the idle dim. A press on it reaches it ahead of every grab and is
never a click outside, so Spotlight, a pinned Control Centre and a menu
chain stay open while it types into them, and keyboard focus and stacking
are untouched. A held letter types at once and offers its accents after
the repeat delay; while the press is held the compositor hit-tests the
accent cells itself from the geometry the shell draws them by, since
Freya sends no enter or leave while a press begun elsewhere is held.

**B203 · It floats where it is dragged, and nothing reflows.** Chosen
2026-12-11 by the owner at the board "Floating on-screen keyboard",
reversing P1's solid panel docked full width (`keyboard-osk.md`) and
P20f's first build, which held the bottom of the work area and moved
windows out of its way. The panel is glass fitted to its keys, the
panel's radius and shadow, padded so the keys' corners sit concentric; it
is solid over a full-screen window on its screen, under Reduce
Transparency and in Game Mode, so no blur runs over a game. It starts at
the bottom centre, `space-xxl` above the edge, and is dragged by the
grip at the strip's leading end or any gap between keys, onto any screen;
its offset from the bottom centre is the `keyboard` state domain, held
inside the screen when screens change. More's Move to {display} stays for
those who do not drag. It covers what lies under it; the user moves it.
Rejected: the reserve, which resized filled windows and moved floating
ones on every show and hide; resizing the panel.

**B204 · Suggestions follow the word typed on the panel, and none for a
secret.** Built in P20f. The word under way is the keyboard's own, the
letters typed on it since a space, a focus change or a click elsewhere;
three completions show in the strip, a word offered only when the layout
has a key for every letter, and a pick deletes the word and types the
completion and a space. English is wordfreq 3.1.1's fifty thousand
likeliest words by rank (CC BY-SA 4.0, credited in the package), cut by
`tools/words.py` with swearing and slurs left out (`en-excluded.txt`, at
the owner's word): such a word can be typed, never suggested. Another
language uses its `/usr/share/dict` list, shorter words first. None show
on the lock, the greeter or a prompt, or in a field whose app declares a
password or PIN through `text-input-v3`'s content purpose, which the
compositor serves with no input method behind it, only while the keyboard
is shown, through the Smithay fork's compositor-as-input-method switch.
Rejected: an input method (`input-method-v2` with IBus or fcitx), which
would own typing for one purpose; guessing a password from a window's
title.

**B205 · The lock and the greeter draw their own keyboard.** Built in
P20f. When `keyboard.keyboard-on-lock-screen` is on, the lock's utilities
gain a keyboard button that opens `lock-keyboard` on `Layer::Lock` over the
face: the same panel fitted and fixed at the bottom centre, on a lock
plate, with Close alone in its strip and no suggestions; the face moves up
by its height, and dozing hides it with the field. The session's keyboard
stays hidden under the lock and shows again on unlock. The greeter reads
the setting from the look the session publishes (B141).

**B206 · GTK's window controls are drawn as Isle's traffic lights.** Built
in P14c, at the user's word after the build, reversing P1's "their look
stays the toolkit's". The GTK 4 stylesheet and both GTK 3 themes draw
`windowcontrols` and `titlebutton` as the lights: the `traffic` colours,
the 12 point size, 8 apart and 16 from the edge, the 0.5 edge, grey and
edgeless in an inactive window (an edge with Increase Contrast), the
pressed colours, and the glyphs on hover, from one set of SVG templates
(`glyphs/`). GTK 4 takes them inline as data URLs and shows all three on
hovering the group, as Isle does; GTK 3 loads no data URL, so they are
files in its themes' `assets/`, and it shows the hovered light's alone,
having no hover on the group. GTK's own icon is drawn transparent, since
an icon by name ignores `-gtk-icon-source`. Rejected: Isle's title bars
over GTK's (GTK keeps its client-side bar), and leaving the toolkit's
look, which the user chose against.

**B207 · The Store is the app for AppImage files.** Built in P20j. The
Store's entry declares `application/vnd.appimage` and
`application/x-iso9660-appimage`, and `isle setup`'s `store-appimages`
makes it their default in `isle-mimeapps.list`. A file opened in it shows
a page read from the file without running it, under a warning that Isle
can't vouch for a file that isn't from a catalogue. Get moves it into
`~/Applications`, or copies it from another drive, with no sheet or
password, and Isle's registration (D82) does the rest; the page turns to
Open. The same app is the same bundled entry name: an older version
installed makes Get an Update that trashes the old file, a newer one makes
it Open. An image Isle registered opens its app from Files, never the
Store. No notification says it was installed. Rejected: Install and Open
items in Files' menu for AppImages, which put an installer's work in the
file manager; Open Once, running one without installing it.

**B208 · One vault, two sources: the keyring and Proton Pass.** Built in
P20c. `isle-vault` puts the Secret Service (through `isle-secrets`) and
Proton Pass (through `pass-cli`) behind one trait: a list without secrets
(titles, websites, user names, the vault), one field fetched for one fill
or copy, and a state of ready, locked, signed out or absent. The list is
kept in memory only, read at start, after Unlock or Sign In, when `*` or
Keychain opens and every ten minutes. The session sets
`PROTON_PASS_LINUX_KEYRING=dbus`, so `pass-cli` keeps its key in the
login keyring and survives a reboot; with the keyring locked, Proton Pass
is locked and nothing asks `pass-cli`. Every fill or copy passes Keychain's
gate (B186), with the compositor as its subject. Rejected: providers for
password managers (`platform.md`'s Providers narrow to widgets); a cache
of secrets; `pass-cli`'s default kernel keyring, which a reboot clears
and which then logs the user out.

**B209 · `text-input-v3` all session, so a field says what it is.** Built
in P20c, from 20c.1's Findings 1–6. The compositor serves it from start,
not only while the on-screen keyboard shows; typing, dead keys and
compose were unchanged in GTK 3, Qt 6, Electron and Chromium. The flags
files (P14c) add `--enable-wayland-ime --wayland-text-input-version=3`
for older Electron releases. A password field is known by its purpose or
by the hidden and sensitive hints, an email field by its purpose; a
resent content type in the focused field is not a new field.

**B210 · AutoFill is an icon on the field, its list under it.** Built in
P20c, as the user amended choice 9. In an app that is not a browser
(`autofill.skip`), a password or email field taking focus gets the icon
inside its trailing edge with the count of entries for the app, and the
list under the field; the icon toggles it, a choice, Escape or a typed
key closes it, and focus leaving the field removes both. Neither takes
focus or counts as a click outside (B202). The field is placed by its
AT-SPI extents (GTK, Qt); in Electron, which gives neither extents nor a
caret without a costly flag (Findings 7–9), by the click that focused it,
and a field reached by Tab shows no icon. Extents that miss the click that
focused their field, or its caret, are not trusted again from that
process: libadwaita's dialogs offset theirs, but their size holds, so the
field is that size at the caret `text-input-v3` commits, through a hook in
the Smithay fork. A caret or a click alone is not the field's place, so
with no extents (an app with accessibility off, Electron) there is no
icon: a prompt, centred on the window, hangs under Isle's title bar or
above a window that draws its own, with the count for the app, Fill with
⌘\ and ✕. It takes no focus; Fill or ⌘\ opens the list under it, at its
width, and a fill, typing, ✕ or focus leaving take it away. With no match
there is no prompt. A field that loses focus to the gate's prompt keeps its place
when focus returns, and a fill fetched before then lands in it then, the
list closed. A fill commits through `text-input-v3`, never the clipboard.
An entry matches an app by its websites' registrable domain against
Isle's table of apps, or by the user's choice, remembered in the `autofill` state domain by id and shown
in Keychain as "Used for {app}". Rejected: a bar over the window; turning
on Electron's accessibility; the icon at the caret or the click, which
lined up with nothing; a banner for the prompt, far from the window
(board 3).

**B211 · ⌘\ types into the front window with the layout's keys.** Built in
P20c. ⌘\ opens Spotlight's `*` scope with the front app's matches first;
Return types the user name, Tab and the password into that window through
Isle's keyboard device (B201) after Spotlight gives focus back, ⌥Return
the password alone, so a Wine or X11 window takes it as typed. A
character the layout has no key for refuses the whole password with a
banner, and nothing is typed. `*` alone copies: the password, the user
name with Shift, the code with Ctrl, as Keychain copies (B187). ⌘\ joins
B30's escape set, as Wine's windows are games and a launcher's sign-in is
one of them; the walk found it going to the window.
Rejected: typing through the clipboard; typing what can be typed and
stopping at the first character that cannot; ⌘\ only over a window that is
not a game, which leaves every Wine launcher out.

**B212 · Proton Pass in Keychain is read only.** Built in P20c. Its items
are listed under its name, grouped by vault, and with the keyring's in
All and Logins; locked, the content holds Unlock… (the lock code, to
`pass-cli` on its standard input) or, signed out, Sign In… (`pass-cli
login` in the user's terminal). Its detail says "Edit this item in Proton
Pass." Rejected for now: creating or editing Proton Pass items.

**B213 · A helper strips Proton Pass's secrets from its list.** Built in
P20c, after the close. `pass-cli` 2.3.3's plain `item list` has titles
only; its websites and user names come only with `--show-secrets`, which
brings every password, note, hidden field and passkey. So `isle-vault`
lists Proton Pass through `/usr/lib/isle/isle-vault-list`: a process
started for each list that runs `vault list` and `item list
--show-secrets` per vault, reads only the title, `username` or else
`email`, `urls` and whether there is a `totp_uri`, and answers that as
JSON. The compositor, Keychain and Settings never hold the vault's
secrets. A user name fill asks for `email` where the login has no
`username`. Rejected: parsing `--show-secrets` in each process (board 4's
B), which puts every secret in all three at each list; titles only (C);
`item view` per login, which returns the password too and takes minutes;
waiting for a newer `pass-cli`.

**B214 · A VPN service is a backend of `isle-network`, Proton VPN through
its CLI.** Built in P20k. `isle-network`'s `services` hold a VPN service's
account, places, options and the server it is on beside NetworkManager's
own connections, published with the network's state. Proton VPN is driven
through `protonvpn` 1.1.2 on the worker, one call at a time, its text read
leniently and its last error line passed through; countries are read with
the account, a country's cities when it is opened or once a search is
typed, `status` after a connect and every minute while connected. Settings
follows the service with its own watcher. Rejected: Proton's Python API in
process; driving Proton's GTK app. Its "no trait for services before a
second exists" is reversed by B220.

**B215 · A VPN's state is NetworkManager's, never the CLI's.** Built in
P20k. Proton's tunnel is the connection whose id starts "ProtonVPN " or
whose device is `proton0`, and its connecting, up and dropped show from
NetworkManager's signals on the next frame; the CLI only names the server,
its place and load. Proton's `pvpn-killswitch` dummy connections are never
listed as VPNs nor removed; one active with no tunnel up is "Kill switch
on", with Reconnect. The last used is likewise the VPN NetworkManager last
had up, however it was connected: from Settings, on demand or Proton's own
tool as much as from Control Centre or Spotlight; one Proton's tool
connected is remembered by its server. Rejected: `protonvpn status` as the
state, which takes seconds and refreshes the server list; remembering only
what Control Centre and Spotlight connect, which left a VPN switched on in
Settings out of the module's switch and Spotlight's "Connect VPN".

**B216 · Proton's sign-in is its own, in the user's terminal.** Built in
P20k. Sign In… opens the user's terminal on `protonvpn signin`, and the
account is read every few seconds until it changes or five minutes pass;
Sign Out… is `signout` after a sheet. `info` only names the account from
the keyring, so a lapsed session shows as the 401 of a call to Proton's
API: the head says "Your sign-in has lapsed." with Sign In…, and "Proton
VPN needs you to sign in" is posted once until a sign-in succeeds. No
credential of Proton's passes through Isle. Rejected: a sign-in sheet of
Isle's.

**B217 · Proton is first on Control Centre's VPN page.** Built in P20k.
Its head with the state, Fastest, the last three places used, All
Countries as a sub-page with a search over countries and their cities,
then NetworkManager's connections under their heading. The module's switch
reconnects the last used, a Proton place or a connection; the island's
glyph and Network's row name the service and place ("VPN: Proton,
Zürich"); Spotlight offers Connect VPN, Connect VPN to {country} and
Disconnect VPN. Settings › VPN holds Proton's card with each option
`config list` gives, Protocol not among them. Rejected: a card of Proton's
own in the page, whose rows are one list.

**B218 · An imported VPN is added off.** Built in P20k. Add VPN
Configuration's Import from File… opens Isle's file panel for a WireGuard
`.conf` or, with the plugin, an OpenVPN `.ovpn`. Isle reads a WireGuard
file itself and adds it through NetworkManager's `AddConnection2`, saved
and not joining by itself, so it never comes up at import; an OpenVPN file
goes through `nmcli connection import` and is then set not to join by
itself. A refused file gets a sheet naming why, in Isle's words. Rejected:
`nmcli connection import` for WireGuard, which brings the tunnel up at
once and can take the internet with it.

**B219 · On demand connects on networks you don't trust.** Built in P20k.
`vpn.on-demand`, off by default: when NetworkManager's state names a
different network, a Wi-Fi network not in `vpn.trusted-networks` connects
`vpn.on-demand-vpn` (Proton's Fastest, a country or one of
NetworkManager's) unless a VPN is up, and a trusted one or a wire
disconnects what on demand connected. Only a change acts, so a VPN ended
by hand stays ended until the next. Turning it on trusts the Wi-Fi network
in use. Rejected: acting on every state change, which reconnects what the
user ended.

**B220 · A VPN service is a provider; nothing outside it names one.** Built
in P20k, reversing B214's "no trait before a second service". Each service
is an `isle_network::services::Provider` listed in `PROVIDERS`: its id,
names, Settings search words, options (label, sentence, values and how they
are said), how its tunnel and kill switch are known among NetworkManager's
connections, its sign-in command, and connect, disconnect, sign out, set
and watch. `Services` holds each one's state by id; Control Centre,
Settings › VPN, Settings' search, Spotlight, the lapsed sign-in's notice,
on demand and the module's memory draw every service from the list, their
rows and setting values named `{service}:…`. Adding a service is its file
and its line in `PROVIDERS`. Its tunnel is still NetworkManager's (B215): a
service whose tunnel NetworkManager does not carry needs the provider to
report its own, which nothing does yet. Rejected: a service described in a
data file with its tool's commands and output patterns, since each tool's
text, sign-in and errors differ too much to describe; an enum of services,
which spreads each new one across every match.

**B221 · A copy outlives the app that made it.** Built after screenshots
copied with ⌘C were gone once Quick Look closed: Files quits with its last
window, and a Wayland selection goes with its client. When the client that
owns the clipboard disconnects, Isle offers what it read of the copy
(text, an image, a file list; up to 64 MB a type, history still keeping
8), as macOS's pasteboard does. Never a copy marked secret or from an
excluded app, nor an X11 app's, whose quitting looks the same as clearing
the clipboard on purpose. Isle's apps wait as they quit for their copy to
be read. Quick Look makes the selection as ⌘C is pressed, a PNG as its own
bytes and marks drawn after, so closing at once does not lose it. A new
screenshot opened in a Quick Look already open replaces the picture, its
marks and its tool, the last one's marks saved to its own file first.
Rejected: Files staying up after a copy; Isle taking over every copy as it
is made, which drops the types it does not read; copying each screenshot
unasked, which replaces what was on the clipboard.

**B222 · Dropped buffers are freed on a timer, not only by a frame.** Built
after the compositor reached 10.4 GB of VRAM with the screens off for six
hours. A client's dmabuf becomes a texture as the client makes it, and
Smithay frees a dropped one's only as a frame ends; with the screens off no
frame does, while windows are still paced (B89) and go on making buffers.
The pacing timer now cleans up the renderer once a second, screens on or
off, since a still screen draws no frame either. Rejected: importing only
when a buffer is first drawn, since linux-dmabuf answers whether the buffer
can be used by importing it; stopping hidden windows' callbacks, which B89
rules out for games.
