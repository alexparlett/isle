# Architecture

How Isle is put together. The compositor core (P2), the shell runtime
(P3), windows (P4), keys (P5), the top of the screen (P6), switching (P7),
services with notifications and Control Centre (P8), and the first app,
Settings, on the platform every app shares (P13) are built; the rest is the planned architecture of the rust-desktop program, each part settled in
detail by the build packet that makes it (`docs/work/rust-desktop/
roadmap.md`). What each capability does is in `docs/design/`; why it is
built this way is in `docs/DECISIONS.md`.

## Process layout

```
isle-session                      supervisor: starts the compositor in the
 │                                logind session, exports the session's environment,
 │                                restarts it, keeps crashes and the log (B9, B35)
 └── isle-compositor              the compositor, one process
      ├── main thread             one calloop loop (B9)
      │    ├── Wayland server     xdg-shell, layer-shell, the protocols in compositor.md
      │    ├── input              libinput, per-device keyboard profiles, Cmd translation (B21)
      │    ├── outputs            DRM/KMS through the Smithay fork (B6), VRR, tearing
      │    ├── Xwayland WM        Smithay's X11 window manager (B5)
      │    ├── window model       stacking with snapping, per-workspace layout (B8, B20)
      │    ├── shell              Freya surfaces drawn by Skia on the compositor's
      │    │                      EGL context: island, menu bar, Spotlight,
      │    │                      switcher, Control Centre, notifications, widgets,
      │    │                      lock (B7, B24), and the server-side title bars (B25)
      │    └── renderer           Smithay's GLES renderer composites windows and surfaces
      ├── service worker          tokio runtime: the D-Bus API on
      │                           io.github.alexparlett.Isle (B35), the settings
      │                           store and its watcher (B10, B36), state writes,
      │                           the service crates (B11), the system
      │                           roles (B12, B28), the menu registrar (B18), the
      │                           settings D-Bus interface (B10), the portal backend
      │                           xdg-desktop-portal-isle (B13, B26), and the runner
      │                           for providers (B14)
      ├── watchdog thread         ends a dispatch stuck for ten seconds; the loop
      │                           itself logs any over a frame's budget (B9, B35)
      ├── isle-auth               the lock's PAM conversations in a helper process,
      │                           started on the first password and kept until
      │                           unlock (B67)
      ├── isle-xembed             the XEmbed tray on Isle's X display, its icons
      │                           published as tray items; started with the X11
      │                           window manager and again when it exits (B198)
      └── isle-record             a screen recording's encoder, started per
                                  recording, reading the compositor's own stream
                                  (B82)

isle                            the command line over the D-Bus API
Apps, launched on demand        Settings, Files, Monitor, Keychain, Cleaner, Store:
                                Freya processes on isle-app and the same component
                                library, drawn in software unless built with the
                                GPU (B26, B94); Files also serves FileManager1,
                                the Open and Save panels and Quick Look, with
                                isle-thumbnail as its helper (B26, B105)
Providers                       widgets' data: programs in any language, started
                                by the service worker, sandboxed with the
                                permissions the user granted (B14, B28)
Greeter                         the compositor in greeter mode under greetd (B26)
Xwayland                        X11 clients, managed by the compositor's WM
System daemons                  NetworkManager, BlueZ, UPower, UDisks2,
                                power-profiles-daemon, gamemoded, PipeWire with
                                pipewire-pulse and WirePlumber, polkit, the keyring,
                                greetd
```

## How the core runs

- **One loop over two halves.** `State { backend, isle }`: the backend
  (udev on hardware, winit nested in another compositor, headless for
  tests) beside everything else, so drawing can borrow both. Every
  protocol handler is implemented on `State`.
- **Frames only for change.** Each output has a redraw state (idle,
  queued, waiting for vblank, waiting for an estimated vblank). A change
  queues a redraw; queued outputs draw at the end of a loop iteration,
  after the space has refreshed which windows overlap which output. A
  frame with no damage is not presented, and clients asking for frame
  callbacks get them at the estimated vblank, so a still desktop
  presents nothing. Render elements are collected through a push closure;
  the windows and what lies under them are built once a frame, for the
  glass over them and then the frame (B133). `isle perf` reads what the
  passes cost (B136). The session and its apps run at nice 0, the
  compositor at ananicy's compositor type (B134), with two malloc arenas
  (B135).
- **The worker reaches the loop by jobs.** A job is a closure run on the
  loop with the state; a request waits for its answer for one second,
  then fails, so a stuck loop never hangs a client. Changes reach the
  worker as events, which it announces as D-Bus signals. Services on the
  worker run under a supervisor that restarts them with a backoff.
- **Outputs keep their windows.** A window on an output that goes moves
  whole onto the nearest one and remembers its place by the output's
  make, model and serial; it returns when that output does. With no
  output lit the session continues and the connectors are probed every
  three seconds.
- **The supervisor and the compositor.** `isle-session` starts the
  compositor beside it (or `ISLE_COMPOSITOR` in development) with a pipe
  on fd 3, on which the compositor reports `WAYLAND_DISPLAY`; the
  supervisor then exports the environment and starts
  `isle-session.target`, which binds `graphical-session.target`. After
  three quick deaths it starts the compositor with `ISLE_SAFE_START`,
  which leaves `settings.kdl` unread until `isle settings use-mine`. On a
  clean exit it unsets what it exported only while the manager still
  names its display (B101). Before each start it compares the loaded
  NVIDIA kernel module with the installed driver; when they differ, as
  after an update before a restart, it says so and ends the session
  instead of restarting a compositor that cannot start.
- **Tests drive the real thing.** The `test-hooks` feature, never in a
  package, adds the Test interface: input injected through the same
  handlers as devices, outputs added and removed, frames counted,
  screenshots, forced stalls and panics. `cargo test --workspace
  --features isle-compositor/test-hooks` runs the compositor headless on a
  private bus with a small Wayland test client. The headless backend draws
  on a GPU's render node when there is one and opens GBM there, as the
  hardware backend does, so dmabufs are tested too.

## How the shell runs

- **Surfaces are definitions the compositor hosts.** `isle-shell` keeps a
  `SurfaceDef` per kind of surface (B37) and an instance per output or on
  the main screen. Each instance is a Freya tree driven through
  `freya-embed`, the fork's crate for hosts that own their loop, GL context
  and input. One Skia context on the compositor's EGL context and one font
  collection serve every surface; a surface closing frees Skia's scratch
  layers, never its glyphs, masks or programs, whose compiled binaries the
  driver keeps on disk across sessions. Before the session's apps start, a
  surface holding one of each thing the shell draws is drawn offscreen
  once and its glass blurred, so the programs are built before any
  surface opens; each surface owns a texture and an FBO
  with a stencil buffer, drawn before the output's frame and placed as a
  render element: shell overlays over layer-shell's overlays, the top
  layer over windows and layer-shell's top, the background under all.
- **Waking, not ticking.** A tree's waker pings a calloop source; the loop
  then runs that tree's update and queues a redraw of its output if it
  changed. Freya's animations advance on the output's vblank, so they stop
  when it does. A closed surface has no content mounted and no texture.
- **Input through the seat.** The seat's focus is a client surface or a
  shell surface, so pointer, wheel and keys reach surfaces through the
  same handlers as windows; Freya's accessibility tree carries keyboard
  focus and Tab, and each surface's tree is on AT-SPI through an
  accesskit adapter on its own D-Bus thread; its nodes are built only
  while a screen reader listens, focus always. A surface that takes keys
  takes the keyboard on open and gives it back on close before its
  actions (close, a key) run.
- **Transitions and glass are drawn by the compositor.** Open and close
  are springs from the motion tokens on the texture, clipped to the
  surface's corner radius (B7). Behind each glass shape the compositor
  draws the desktop again into a texture through its own damage tracker,
  blurs it with dual Kawase passes, and draws it tinted under the surface;
  the tint rises to hold `text-2` at 4.5:1 (B39).
- **Panic boundaries.** Every call into a tree is caught; the compositor's
  panic hook knows a surface's panic from the core's by a thread-local,
  logs it and writes no crash record. The tree is rebuilt from its
  definition with the same id; the sixth panic in a minute turns the
  surface off.
- **Tokens as context.** The worker watches `~/.config/isle/tokens.kdl`;
  the loop lays it over the built-in shipped tokens, resolves a theme for
  the `appearance` settings and hands it to every tree through `isle-ui`'s
  `ThemeContext` (B38).
- **Tests and the preview.** `Shell1` lists, opens, closes, restarts and
  dumps surfaces, and reports tokens and Skia's cache; `Test1` arms the
  probe surface's panics and measures draws. `isle-preview <surface>` runs a
  surface in its own window with the same contexts and live tokens;
  `--watch` rebuilds and restarts it on a saved change.

## How windows are kept

- **A registry, and the `Space` as its view.** `wm` holds a record for
  every toplevel, Wayland or X11, from its creation to its destruction: id,
  app, PID, parent, desktop, mode (floating, tiled, filled, full screen)
  and the minimised and hidden flags (B40). Smithay's `Space` holds only
  the windows shown now, in the registry's stacking order; a window that
  leaves it is sent `suspended` and gets no frame callbacks. Everything the
  switcher, Mission Control and the CLI read comes from the registry.
- **Frames.** A window's frame is its geometry and, when it wears one,
  Isle's bar. Placement, places, zones, snapping and shadows work on
  frames; the client is configured with the frame less the bar. Geometry
  that does not touch Smithay (zones, regions, snapping, cascade) is plain
  functions in `wm::geometry`, unit-tested at 3440×1440 and 1920×1080.
- **Apps.** `isle-apps` reads desktop entries on the worker and hands the
  loop an index; a window's app id or X11 class resolves to an entry or
  stays its own app. The close path, quit and hide act on apps.
- **Desktops.** Each output has a row by its identity; a full-screen window
  gets a desktop right of its origin, and Split View's pair one desktop
  between them, each pane full screen with its origin but told it is tiled.
  Windows on an output that goes join the current desktop of the one they
  move to and return to their own. The switch slides the windows
  `motion-switch-distance` with a crossfade; a window going full screen or
  leaving it grows or shrinks in place while the rest of its desktop slides,
  and those on every desktop (`desktop` 0) stay still.
- **Keep on top.** A flag on the record that also puts the window on
  `desktop` 0, every desktop and Space of its output. Stacking is the
  registry's order with the kept layer (kept windows and their dialogs)
  sorted after the rest, in the `Space`, X11's order and the window list
  alike. A kept window on a Space of its own leaves the layer and returns to
  every desktop when it comes back; on a screen whose current Space is a
  full-screen game it is out of the `Space` (`Wm::under_game`), focused or
  not (B30). Moving it to one desktop lets it go.
- **Picture-in-picture.** `wm::pip` marks a window by its title or its
  `xdg_toplevel_tag` before its first configure, or once when either
  arrives later, and gives the record a spot: a corner or a free place on
  its screen's area less the strip (not the desktop's arrangement). It is
  placed there from its first frame, asked for its screen's remembered
  width at its own aspect, and every commit keeps the spot, except while
  its own move grab holds it, so the corner stays fixed through a resize
  or a new aspect; a free spot follows a resize from its top or leading
  edge. It is the
  top of the window layers, on every desktop, out of the switcher, Mission
  Control, Show Desktop, places, hide and restore, and out of the `Space`
  under a full-screen game as a kept window is. A drag follows the pointer
  with the zone preview at the corner it would settle in, and on release
  glides there from the release's velocity (`Motion::moving`); with Cmd
  held it stays. The `pip` state domain keeps each screen's spot and
  size.
- **Focus by direction.** `wm::direction` takes the centres of every
  window shown on every screen (no dialogs, nothing minimised or hidden)
  and picks the nearest within 45° of the direction from the focused
  window's centre, or from the middle of the screen with focus when none
  has it; global coordinates make the next screen part of the same
  search. It is focused through `set_focus`, which raises it as a click
  does.
- **Floats and dialogs.** A float over a Wayland caller (Quick Look) goes
  full screen in place: `Mode::FullScreen` with its desktop kept, the top
  window layer, its zoom and ⌥⌘Y the same toggle; a full-screen desktop
  is removed only when it is one. A float's caller may be `x11:<id>`,
  resolved to the Xwayland window, so a portal panel for an X11 window
  floats over it on its Space. A dialog that commits a new size of its own
  keeps its middle and top and stays whole on its screen; one resized by
  the pointer is left where the user puts it. Escape during a drag unsets
  the drag grab, which cancels it at its source.
- **A desktop's layout.** Each desktop carries an arrangement behind
  `wm::layout::Layout` (B8): its work area, which of its windows are parked
  and which set each is in. Stacking is every desktop's by default; Stage
  Manager (`wm::stage`) keeps sets, the front one on the stage and the
  others parked (`staged_out`: unmapped and suspended), and keeps the
  column's width clear while the column shows. Which desktops Stage Manager
  arranges is saved with the row.
- **Show Desktop.** Every window of an output's desktop is really moved to
  its nearest side or foot edge, a sliver left showing, its frame kept to
  put it back; so the slivers take clicks and X11's stacking stays true.
- **Drawing and motion.** Each window's surfaces are drawn through a texture
  program that clips them to the frame's corners, over a shadow drawn by a
  pixel shader per token layer. Motion is drawn by the compositor on the
  window's elements; what outlives a window's buffers or its place (a close,
  a hide, a minimise, a tile's held content, the desktop slide) is drawn
  from a snapshot taken into a texture as it begins.
- **Bars and menus.** A decorated window's bar is an attached shell surface
  (B41), a Freya tree per window drawn in the window's place in the stack;
  the zoom menu and the pointer panel are placed surfaces opened at a box.
- **Xwayland.** Smithay's window manager runs Isle's X11 policy (B42); the
  X server starts with the compositor and again if it dies, on the same
  display. `isle-xembed` starts when the window manager is ready; none of
  its windows is drawn, nor Wine's own tray while it is installed (B198).

## How Mission Control draws

- **One model, fed and answered.** `isle_shell::mission::model` knows no
  compositor: it is given every output's row of desktops and windows, lays
  out each screen (the bar, the spread, the tray, App Exposé's set-apart row,
  Split View's chooser), and turns keys, pointer moves, presses and drags
  into effects the compositor carries out. Any change of windows or desktops
  while it is open refreshes it.
- **The windows are the tiles.** The compositor draws each window of the
  spread in its own pass, its pieces placed from the window's real frame to
  its tile by the opening's progress (B112): live, never copied. Its two
  shell surfaces per screen sit either side of them in the stack:
  `mission-back` (the bar's glass, miniatures, the tray, the header) under
  the tiles and `mission-front` (icons, the selection ring, titles, badges)
  over them, over a veil on the wallpaper. Glass behind either surface
  samples the scene behind it, not the windows at their places.
- **Small things are images.** A desktop's miniature (its wallpaper and
  windows scaled) and a tray thumbnail are rendered into textures and copied
  into Skia images (B54), drawn again a few at a time when their windows
  draw; windows off the desktop in view show their last buffers.
- **Input is the model's.** While it is open the compositor reads the
  pointer, buttons, wheel and keys for the model and gives windows none; the
  front surface takes the keyboard so typing reaches no window. A window
  menu opened from a tile takes the input until it closes.
- **Closing.** A choice is acted on at once (the window raised, the switch
  begun) and the tiles travel home on `motion-exit`; the lock, Spotlight and
  the switcher remove it at once.

## How keys are read

- **From device to client.** A key arrives with its keyboard. The keyboard's
  profile (Mac or PC, guessed from its name or set in `keyboard-device`)
  gives its keymap, its layouts with XKB's `mac` variant on a Mac keyboard,
  and on a PC keyboard trades left Alt and left Super so Cmd sits beside
  the space bar. The seat has one keymap, the last typing keyboard's,
  switched only while no key is held.
- **The engine.** `isle-keys` takes the physical keys and decides what the
  focused client is sent (B44): Cmd and Option are withheld until the next
  key or click decides them, a desktop chord from the shortcut set runs its
  action, a translation rule or the general rule (Cmd as Ctrl, Option as a
  Mac keyboard's third level or as Alt) is sent with exactly its modifiers,
  which are put back as the held keys imply when it ends. The seat is fed
  only these keys, so the modifiers a client sees always agree with the
  keys it was sent, Xwayland included.
- **Context.** Translation, withholding and the swap are off for a game
  (B46), for a window holding the keys (keyboard-shortcuts-inhibit or an
  Xwayland grab, until Cmd+Escape) and for an untranslated app; over a game
  only the escape set acts, over a window holding the keys only Cmd+Escape.
  The dedicated media keys act everywhere and whatever is held (B121).
- **Focus.** Every change of keyboard focus goes through one function that
  releases what the old focus holds and sends the new one the modifiers
  still meant, so no modifier sticks across Cmd+Tab, Cmd+W or a dialog.
- **The shortcut set and the tables.** The set is the `shortcuts` section,
  a field per action, refused whole when a chord is bound twice. The
  translation tables are a shipped data file with the user's over it
  (B45). Isle's own keys (paste, emoji) are aimed at a window by id and
  sent as that app's own chord or typed through a keymap made for them.

## How the on-screen keyboard types

- **A keyboard of Isle's own** (B201). `isle-osk` is one of the seat's
  keyboards on the Mac profile; a key pressed on the panel goes down
  through `key_from_device` and up when the pointer lets go, and a
  modifier is `Engine::latch`, the Sticky Keys latch. A suggestion or an
  accent is typed as strokes through the layout's own keys, found by
  `isle_keys::osk::Legends` from the device's keymap.
- **The compositor holds the state, the shell draws it.** `osk.rs` builds
  a `Frame` per open panel (the screen, the panel's origin, solid or
  glass, legends at the latched level, the word's suggestions, the accents,
  More) and hands it to `OskSurface`, `keyboard` on `Layer::Keyboard` and
  `lock-keyboard` on `Layer::Lock`; the surface covers the output and
  takes the pointer only where its hit shapes are. The shell sends back
  `OskAction`s.
- **Presses ahead of everything** (B202). `osk_button` takes a press on a
  panel before grabs and clicks outside see it and forwards it to the
  shell; keyboard focus is never moved. While a letter is held the accent
  row is hit-tested by the compositor from `isle_shell::osk::accent_cells`.
- **The drag** (B203). `Grab` from the grip or a gap records the pointer's
  place on the panel; `move_pointer` hands motion to `osk_drag_to`, which
  works out the offset from the bottom centre on the screen under the
  pointer, kept inside it by `panel_origin`, and moves the panel there,
  across screens included. The release saves the offset through the
  `keyboard` domain's saver. Hot corners and the top edge are off during
  the drag.
- **Words and secrets** (B204). `isle_keys::words` completes the word
  under way, which the compositor keeps from the panel's own keys. While
  the keyboard shows, the seat serves `text-input-v3` as its own input
  method; a field's content purpose arrives through `TextInputActivation`,
  on enable or on a later commit that changes it (`content_type_changed`,
  as Qt sends a focus move between its own fields), and a password's
  turns suggestions off.

## How a text field edits

- **Two buffers, one set of chords (B160).** A field whose text is not a
  secret is `isle_ui::TextField`, Freya's editor in Isle's tokens;
  `SearchField` is its search look. A field the program owns is an
  `isle_ui::edit::EditText`, a wiped buffer: `isle_ui::Field` (prompts and
  the secrets in Keychain and Files), the lock and greeter, Spotlight's
  query and the widget gallery's search. `isle_ui::edit::read` is the one
  table of which chord makes which edit; every `EditText` field reads its
  keys through it, and Freya's editor follows the same chords.
- **Where the chords come from.** An app's window calls
  `isle_ui::use_mac_editing`, which puts `TargetPlatform::MacOs` in the
  window's root context, where Freya's editor reads it: Cmd is Meta, Option
  is Alt and Control takes the Emacs motions. The shell's surfaces stay on
  Freya's own platform and get keys translated (B21), which
  `edit::from_freya` reads back as the Mac chords. The compositor's fields
  (lock, Spotlight, the gallery) read the physical chord.
- **The app's chords.** A focused field keeps typing and the edits
  (`edit::field_keeps`); any other Cmd or Control chord, as Cmd+Q or Cmd+W,
  goes on to the window's commands.
- **The pointer.** Freya's editor places the caret, drags a selection and
  takes a word or the line on a double or triple click. `Field` does the
  same on its paragraph, a double click taking a secret whole.
- **Drawing.** A field Isle edits itself draws its line with
  `isle_ui::text::edited`, one paragraph with Freya's caret and highlight,
  on a holder that lasts across renders: without one Freya has no layout to
  draw a moved caret or selection from.
- **The test.** `isle-ui`'s `mac_editing` runs one script of chords through
  `TextField`, `SearchField` and `Field`, each set up as an app sets up its
  window.

## How the top of the screen works

- **The wallpaper is a render element.** Each output draws its background
  first: Frost as a shader from the tokens, a colour, or a picture decoded
  and fitted on the worker and uploaded once, crossfaded on a change. It is
  no shell surface, and nothing is drawn under a full-screen window.
- **The island's model is one queue** (B47). `isle-shell`'s `island::model`
  holds glyph states, privacy marks, activities and events and answers what
  each output's island shows and when that next changes, from a clock its
  caller gives; the loop arms one timer for that change. Sources post to it
  on the loop (`island_post`, `Island1`, `Test1.Island`); the clock wakes it
  once a minute.
- **The island's shape is the compositor's** (B48). `island` is an overlay
  surface on every output. The compositor springs its width and height,
  draws its fill, shadow and glass, and hands the tree the morph's progress,
  by which the tree fades the outgoing form and brings in the incoming one;
  the tree draws content only. Control Centre is the island grown into a
  panel on one output; the bar and a pinned panel never show together (B49).
- **The top edge is decided in one place.** `top_edge` owns the island's zone
  (its shape, the strip above it and a guard each side), the hover dwell and
  grace, the push that reveals the bar outside the zone or the island over a
  full-screen window, and the dwell that replaces the push over a game.
- **The bar is one surface per output, opened on one.** `menu-bar` covers its
  output while revealed so the band, its open menus and Help's search are
  laid out together; its hit shapes say where it takes the pointer, and a
  press outside an open menu closes it and goes no further. The compositor
  builds the titles from the front app's tree and Isle's own parts, keeps a
  command per item id, and runs the chosen one.
- **Menus are one tree from four sources** (B50). `isle-menus` reads DBusMenu
  and GMenuModel into one tree on the worker and owns the registrar before
  the socket is announced. A window's menu is found by its surface's own
  address (`org_kde_kwin_appmenu`, `gtk_shell1`), then for X11 the
  registrar by window id and the window's properties, then a registration
  from the window's process, else the fallback from the desktop entry and
  the translation tables' labels. The lookup runs as a window takes focus
  and again when a registration arrives; a dialog with none shows its
  parent's. A source is watched for changes, an empty one too, until the
  app fills it. Items are found again by label path; hints are the Mac
  chord P5's tables map the app's shortcut back to.
- **The main screen follows focus** (B51): the focused window's output, else
  the pointer's, unless `shell.main-screen` names one. Events and Isle's
  About panel show there; every output keeps its clock and glyphs.
- **Launching** (B52). `launch` starts an entry, an entry action or a link in
  a transient systemd scope with an activation token, so the new window
  takes focus; it falls back to a direct spawn without systemd.

## How switching works

- **The switcher never takes the seat's focus** (B53). Cmd+Tab opens
  `isle-shell`'s `switcher::model` over the apps as they are; while Cmd is
  held, `key_from_device` reads Tab, the arrows, `, Q, H, W, Return and
  Escape ahead of the engine and eats every other key, so the window in front
  keeps the keyboard, its game state and its pointer lock. Letting Cmd go
  commits once, through the paths every other activation takes; Shift alone
  does not end the hold; a console switch or the typing keyboard's removal
  cancels it. Nothing moves before the commit, and a release before
  `timing-switcher-delay-ms` commits with nothing drawn.
- **The model is pure.** Entries, the selection that follows its app as apps
  come and go, the window row, keys to effects, and the layout (shrinking to
  the floor, rows of equal count, the background group) are unit-tested with
  a fake clock; the loop arms one timer for the delay.
- **Previews are the compositor's drawing** (B54). The panel is a placed
  overlay surface on the focused window's output, a row of app icons (B59).
  For each card of the window row the compositor draws the window's pieces
  at card size into a texture and Skia
  copies it on the GPU into an image it owns, which the tree draws among its
  own layers. A window that commits while held is drawn again, a few at a
  time, ten times a second; a parked window shows its last buffer and is not
  woken. Everything goes when the surface closes.
- **Apps are known by their processes too** (B55). Each pid a window has had
  is watched by a pidfd, and each app Isle launched by its scope's cgroup; an
  app that has had a window, has none now and still runs is a background
  app, listed last and stopped by Q.
- **Badges, progress and urgency** come from LauncherEntry's Update signals,
  kept per app and dropped when the sender leaves the bus. Attention is
  urgent from the X11 urgency hint or LauncherEntry, normal from a stale
  activation, `_NET_ACTIVE_WINDOW`, demands-attention or `gtk_surface1`.
- **Games are named from their launcher's library** (B56): `isle-games` reads
  Steam's, Heroic's and Lutris's libraries from their native and Flatpak
  folders on the worker; a gamescope window Steam started is the game it
  hosts.
- **Centre surfaces close the menu-bar surfaces** (B57).

## How services reach the shell

- **A service is a crate that publishes snapshots** (B11, B60). Each of
  `isle-power`, `isle-audio`, `isle-brightness`, `isle-network`,
  `isle-bluetooth`, `isle-media`, `isle-disks` and `isle-tray` has a
  `watch` that reads its daemon whole into one state value and publishes it
  through `isle-bus`'s `Publisher` as a `Snapshot { available, state }`;
  `isle-keychron` reads hidraw nodes on a blocking task instead of a
  daemon, and the compositor adds its batteries to UPower's (B152);
  after any signal under the daemon's paths it reads again, a burst read
  once, when `isle-bus`'s `Rereads` says. A watch's signal streams are
  drained while a read is in flight: a full zbus stream stops the shared
  connection receiving anything, the read's own replies included. Commands are plain async functions on the crate. The same crates
  serve Isle's apps, which talk to the daemons themselves.
- **On the worker, under the supervisor.** `services::start` runs each
  watch under `worker::supervise` and carries its snapshots to the loop at
  most once a frame; `State::*_changed` takes each in, and the island's
  glyphs and privacy marks, Control Centre's modules and pages and the OSDs
  read the last one. A daemon that goes makes its snapshot unavailable; its
  name coming back starts the read again.
- **Commands go out and their results come back on the loop.**
  `Isle::run_service` runs a command on the worker and calls back on the
  loop, where a failure is shown in the row it came from until the next
  action there.
- **Work that only a page needs runs while it shows.** The input level
  meter, the Wi-Fi scan, Bluetooth discovery and the media clock start when
  their page opens and stop when it closes (`follow_pages`).
- **OSDs come from changes, not from keys** (B62). A level's change from
  anywhere raises one OSD; a change Control Centre made itself is marked
  for a moment beforehand and raises none.
- **Sound, brightness and the tray have Isle's own clients.** Audio speaks
  the Pulse protocol to pipewire-pulse in pure Rust on the worker, and
  reads the camera's users from PipeWire's graph (B11). Brightness is
  DDC/CI written by Isle over `i2c-dev`, matched to outputs by EDID, and
  the backlight through logind (B65). The tray's watcher is owned before the
  socket is announced, and items' menus go through `isle-menus`' DBusMenu
  client as panel pages (B61).

## How notifications are decided and shown

- **Isle is the notification server** (B63). `isle-notifications` owns
  `org.freedesktop.Notifications` before the socket is announced and hands
  each arrival to the loop. There `decide` gives it one fate against the
  holds in force (a Focus with its allowed apps, a game or full-screen
  window in front, the user away, the screen being shared) and the app's
  settings: a banner, held for the summary, quiet into Notification Centre,
  or a transient one shown or dropped. Records live in the `notifications`
  state domain; ids are never reused across restarts, and the desktop's own
  notifications take ids from `0x8000_0000`.
- **Banners are a pure model and one placed surface** (B63). `isle-shell`'s
  `banners::model` keeps one card per app with its count, three at most,
  their lives from the tokens' timings, paused under the pointer; the
  `banners` surface draws it at the top right of the main screen.
  Notification Centre is the island's second panel, beside Control Centre.

## How Focus decides

- **One pure function** (B64). `isle-focus` evaluates, from the settings,
  the memory of what the user turned on or off, the app in front and the
  time, which Focus is in force: Game Mode while a detected game is in
  front unless turned off for it, then one turned on by hand until it is
  turned off or ends, then the latest automatic start. The loop evaluates
  on each change of those and arms one timer for the next schedule edge.
- **Game Mode is a Focus.** While it holds, banners wait, the performance
  profile is held through power-profiles-daemon, and the shell draws solid
  and still. When the last silencer ends, what waited is summarised in one
  banner.
- **Game Mode holds listed apps back** (B199). `game_hold.rs` acts once a
  game window has been in front for the delay: each listed app's scopes
  are lowered (`CPUWeight=idle`) or frozen through the user manager on the
  worker, after the live cgroups show none holds a game, its launcher or
  the focused app. A frozen scope is sent nothing (`Isle::app_frozen`
  gates configures, frame callbacks, output changes and the pointer), and
  `isle-tray` and `isle-media` skip its bus names.
- **Thaw first, record first** (B200). `game_hold_release_then` queues what
  a held app is about to receive (a focus, a notification's action, Force
  Quit, the session's end) and runs it once every thaw has answered.
  `held.json` is written before any call and replayed at start, so a crash
  leaves nothing frozen.

## How the lock holds

- **The lock is a state of the core** (B66). `State::lock` writes the
  marker `$XDG_RUNTIME_DIR/isle/locked` first, takes input back (centre
  surfaces, menus, grabs, focus) and from then every output's frame comes
  from `render_locked`: the softened wallpaper (made on the worker at a
  quarter of the size), the lock's wash, the lock layer's surfaces, the
  island and the dim, over an opaque floor. No client is drawn or takes
  input; the focus guard refuses any target but the lock's surfaces. A
  compositor that starts with the marker present starts locked.
- **The password is the compositor's.** Keys go to `lock_key`, which
  holds the typed text in a zeroizing buffer; the face draws its length.
  Return sends it to the `isle-auth` helper (B67), whose `ok`, `fail`,
  `info`, `error` and `broken` lines come back to the loop.
- **The face is a surface that may fail.** `lock_face` shows the face on
  the screen with the pointer and keeps the rest drawn by the locked path;
  its second panic within a minute replaces it with the minimal lock for
  the rest of the lock (B68).
- **logind is told and listened to.** The locked hint follows the lock;
  `Lock` and `Unlock` on the session lock and unlock it; the sleep delay
  inhibitor is given back once every lit screen has presented a locked
  frame, and drawing stops until resume; the power key's block inhibitor
  makes the key Isle's.

## How idle decides

- **One policy, one timer** (B69). `idle.rs`'s pure `due` gives the next
  step from the settings (dim, lock, display off) and the time since the
  last input; `passed_over` keeps a step the user has already been through
  from firing again. The loop arms one timer for the next step.
- **Holds stop the clock, or only sleep** (B172). Display holds (an
  idle-inhibit on a shown surface, a ScreenSaver cookie, the portal's Idle,
  logind's `idle` block, a game in front, Keep Awake with the display)
  stop every step; while held nothing steps, and the count starts again
  when the last one ends. Sleep holds (a PowerManagement cookie, the
  portal's Suspend, others' logind `sleep` block, a sound playing, a cast,
  ScreenSaver's "Playing audio") stop only sleep. ScreenSaver, at both of
  its paths, and PowerManagement are served on the worker and share the
  loop's one cookie map; each cookie carries its kind and the app found
  from its caller's pid in the process registry, which
  `energy.display-apps` uses to promote it.
- **Sleep is the fourth step** (B151, B173), due at `energy.sleep-after`
  from the last input; a hold that ends past it, or a time set past the
  idle time, leaves `sleep-grace-ms` first. It calls logind's
  `Suspend(false)`, as the session dialog's Sleep does, so the lock comes
  first; a refusal waits for the next input, and waking counts as input.
- **Keep Awake is a hold of the compositor's own** (B174), timed by the
  loop and dropped at a restart; `isle awake` takes a cookie through the
  session interface like any client.
- **The dim is the compositor's**, a solid element over everything; display
  off goes through `DrmCompositor::clear`, the first frame after waking is
  composited, and a connector that flaps within ten seconds of going dark
  is not taken as unplugged. ext-idle-notify tells clients the same idle.

## How prompts are asked

- **The agents live on the worker** (B12): the polkit agent, the Gcr
  system prompter for the keyring, NetworkManager's secret agent (VPN
  plugins in external-UI mode included) and BlueZ's agent as the default.
  Each turns its daemon's question into an `Ask` through a `PromptClient`
  and waits for an `Answer`; none keeps a secret past its reply (B71).
- **One queue on the loop** (B70). `prompts::queue` decides which prompt
  shows: the user's own requests first, never ahead of the one on screen;
  a prompt waits behind the lock, behind a full-screen window or game
  unless that app asked, and once Cmd+Tab set it aside, as the island's
  activity with Show and Cancel. The asking app is the nearest process
  with a window above the asking pid.
- **The scrim is the compositor's.** While a prompt or the session dialog
  shows, every screen gets the scrim above windows and every surface but
  the island; the frame is a `Prompt` layer surface that takes the keyboard,
  and no client may take focus. Return and clicks answer only once armed,
  after `timing-prompt-arm-ms`.

## How the session ends

- **One engine** (B72). `end_session` asks every app to quit as Cmd+Q
  does, background ones signalled, then checks every quarter second: all
  gone, it logs out (the loop stops, which ends the session) or calls
  logind's `Reboot` or `PowerOff`; an app that missed its ping stops it as
  not responding, one still open after the wait stops it as asking to save,
  and another program's block inhibitor on shutdown stops it named. A
  window mapped while the apps quit is an app's question: the dialog steps
  aside for it with the ending still going, and the wait starts again once
  it closes (B123).
- **It serves the chooser, the confirmation, log out with no confirmation
  and the lock's power row.** The session dialog is a `Prompt` layer
  surface over the scrim, in the centre group; on the lock the power row
  confirms in place and names no app.
- **Force Quit is a centre surface, the alert an attached one.** The panel
  lists the registry's running apps, pinging each window as it opens;
  `force_quit_app` sends `SIGKILL` to every process of the app. Close on a
  window that missed its ping hangs the not-responding alert on it, keyed
  apart from its bar.

## How a session comes back

- **The record follows the window list** (B168). `restore.rs` works out
  the `restore` domain from the registry on every change, back to front
  with each window's screen identity, desktop and hidden or minimised
  state, and hands it to the state writer only when it differs. The
  session's end freezes it when the dialog's action starts and a
  cancelled end thaws it; the checkbox's skip is written at the action.
- **Restore waits for Login Items.** The compositor reads the autostart
  entries once on the worker for both; when Login Items are decided it
  launches the noted apps an entry does not start and that do not still
  run (a live scope or an owned bus name), back to front, through the
  launch path with `ISLE_RESTORED=1`. Each launch holds its windows as
  pending, which its next windows take in mapping order before their first
  frame; pending ends when all have mapped or after two minutes. Only the
  front app's launch carries a token that takes focus. `ISLE_RESTART`
  from isle-session tells a crash's restart from a sign-in, so the skip
  applies to a sign-in alone.
- **Crashes are read from the journal** (B170). `crashes.rs` follows
  `journalctl --follow --output=json` on the worker for the coredump
  message id, matches a record by its cgroup to a launched
  scope or by its pid to a window's, and waits a second for the app to be
  gone before posting. The registry keeps a gone app's pids, scopes and
  last windows for a minute, which Reopen hands to restore's pending
  windows.

## How Spotlight searches

- **The compositor owns Spotlight's model** (B73). `isle-shell`'s pure
  `Spotlight` holds the field, the scope, the groups and the selection; the
  compositor makes it at the press of Cmd+Space and gives it Spotlight's
  keys before the keyboard engine while Spotlight holds the keyboard, with
  text from the seat's layout, its own chords and repeat. A key typed with
  the chord reaches the model whether or not the surface has drawn. The
  surface draws a frame the compositor builds from the model; the pointer
  sends actions back.
- **Sources are `isle-search`'s, one trait** (B74). Each holds what it
  searches, handed over when Spotlight opens: apps and games, actions with
  their chords, windows, the front app's menu items from the menu bar's own
  titles, Settings rows, clipboard history, emoji, Run and the web. These
  answer from memory in the keystroke's frame on the loop. Files, contents
  and the calculator are slow: they run on the worker, checking the newest
  query's generation, and an answer to an older query is dropped. The model
  lets a slow answer land only below a selection the user moved.
- **Ranking is a tier, then use, then the name** (B75). A name that starts
  with the query, then a word start, initials, inside, then nucleo's fuzzy
  score; within a tier, use that halves every 30 days with a week's bonus
  (`usage`), a shell action ahead of an app, the match's score, the name.
  Help's menu search ranks the same way.
- **File names come from Isle's own index** (B76): a walk of home and
  `spotlight.files-include` with the `ignore` crate, without hidden folders,
  what `.gitignore` files exclude and `spotlight.files-exclude`, kept live by
  one inotify watch per folder that hears only names created, removed and
  renamed (B132), and walked again on an overflow or an ignore file's
  change. Contents are searched on demand with ripgrep's engine, plain
  text only.
- **Games start through their launchers' entries** (B77): the launcher's
  desktop entry given the game's link, so a game has a token and a scope as
  an app does.

## How the clipboard is kept

- **History is the compositor's** (B78). A clipboard copy from a Wayland
  client, or through Xwayland from an X11 one, is read off the loop (text,
  an image, a file list) once Smithay has made it current, and kept under
  `~/.local/state/isle/clipboard/`. An offer marked
  `x-kde-passwordManagerHint`, or made while an excluded app is in front,
  is not kept. No data-control protocol is served.
- **A copy outlives its app** (B221). The bytes read for history are held
  while the copy is current; when the Wayland client that made it
  disconnects, Isle offers them itself. An app of Isle's that quits waits
  for its copy to be read, and one whose contents take time to make
  (Markup's) sets the selection at once and hands them over when asked.
- **Isle offers selections of its own.** A selection's owner is either
  Xwayland, read through Isle's X11 window manager, or Isle, whose bytes it
  writes itself; every selection the Wayland side sets is handed to the
  window manager so X11 clients read it.
- **Every pick is pasted** (B79). An emoji, a symbol or a clipboard item
  becomes Isle's selection and the app is sent its paste chord through P5's
  tables; for an emoji the clipboard as it was comes back once the pick has
  been read, or after a second.
- **A drag out of Spotlight is Isle's.** A file or clipboard row dragged
  past Spotlight's edge starts a `DnDGrab` whose source writes the row's
  types to the target.

## How a capture is rendered

- **Every capture is the compositor's own render** (B80). A still of a
  screen is what that output shows, through the same element list, less the
  idle dim, the pointer unless asked, and the capture tool's own surfaces
  left out by name (the readout, the toolbar, the loupe, the thumbnail, the
  share picker); a locked screen therefore gives the lock. A region is that
  render cut; a window is its own pieces at its output's scale, refused while
  locked. Streams and ext-image-copy-capture frames are the same renders;
  the share sheet, drawn with its window, is left out with them.
- **The freeze holds textures, not clients.** Shift+Cmd+4 renders each
  screen, each shown window and each open placed shell surface (Spotlight, a
  menu, a banner) into textures of their own and draws the frozen frames in
  place of the scene, with the veil, the cut, the line and the lifted piece
  as compositor elements; clients run on unaware. Rounded lines and handles
  are the window shadow's program at no blur. The pick reads keys and the
  pointer without taking focus; in window mode a camera surface stands in
  for the pointer.
- **Pixels leave the loop at once.** The readback is on the loop; PNG
  encoding, the file and the thumbnail's small copy are on the worker, and
  the allocator is trimmed after, so a still's tens of megabytes are not
  kept.

## How streams are produced

- **PipeWire runs inside the loop** (B81). Its loop's descriptor is a
  calloop source; the context has the realtime module and D-Bus support
  off, so nothing in the compositor loads libdbus or asks the Realtime
  portal. Each stream drives itself and offers dmabufs by the modifiers the
  renderer draws to, LINEAR first and one fixed by a test allocation, then
  shared memory.
- **Frames come with damage.** After each output's frame, each stream of it
  renders when its damage tracker has damage and the negotiated rate allows,
  and a dmabuf is queued once its fence signals. A window streams only while
  it is shown; a window closing or a screen going ends its streams.
- **The pointer is left out, drawn in, or sent beside.** In the metadata
  mode each buffer carries the pointer's place in the frame and, when its
  image changes, a bitmap the renderer draws from the named cursor or the
  client's cursor surface; the pointer moving over a still frame queues a
  buffer with no picture. A recording with Show mouse clicks draws a fading
  disc at each press into its own frames only.
- **Every stream shows.** Any stream sets the screen privacy mark and holds
  banners; a recording is the island's Recording activity, a portal share
  its Sharing row, each with Stop.
- **Recording is a helper** (B82): the compositor streams the source and
  `isle-record` reads it, with the output's monitor and the microphone, into
  a fragmented MP4 whose every frame is flushed.

## How the portal backend answers

- **Isle's own backend on the worker** (B83). `isle-portal` holds the impl
  interfaces as zbus, with the Request object each held reply exports and
  the Session objects; the compositor serves them on a connection of its
  own and takes `org.freedesktop.impl.portal.desktop.isle` before it reports
  ready, then has systemd try-restart the frontend so a running one reads
  Isle's versions. Only the owner of `org.freedesktop.portal.Desktop` may
  call it.
- **What each interface answers with.** ScreenCast: the restore data, the
  same app's second ask, or the share picker, then a stream per source
  (B84). The picker is a sheet on the window `parent_window` names, found
  through xdg-foreign v2 or the X11 window id, over that window dimmed, and
  holds only that window's keyboard; with no window found it is centred on
  the main screen. Its Portion of screen tab puts it away for the toolbar
  in a Close-and-Choose form. Screenshot: the toolbar for an interactive
  request, after the timer when one is set, the front window or every
  screen for one the frontend allowed. Access: a P9 prompt.
  Settings: the appearance namespace from the theme. Inhibit: idle's holds
  and the session's end.
- **The standard protocols beside it** (B85): ext-foreign-toplevel-list,
  ext-image-capture-source and ext-image-copy-capture into shared memory or
  a dmabuf on the renderer's device, the still's texture blitted into it,
  and pointer cursor sessions that follow the pointer with its image; no
  wlr-screencopy. A streaming session is listed in the Sharing row by its
  client's app, with Stop.
- **Asks made while locked wait.** ScreenCast, Screenshot and PickColor
  asks are held until the unlock unless the app gives up first.

## How a frame reaches the screen

- **Clients start after the GPU** (B92). On the console the render GPU
  opens only when the session is active; linux-dmabuf and syncobj are
  served then, and only then is Xwayland started and the supervisor told
  Isle is ready, so the session's apps start. An Xwayland started earlier
  binds no linux-dmabuf, runs without glamor and draws every X11 window in
  shared memory, which can never be scanned out. A dmabuf a client did not
  name a device for is taken as the render node's. A render GPU that fails
  to open or goes away ends Isle for the supervisor to start again; an
  output that goes is withdrawn from clients at once and destroyed later.
- **Smithay assigns the planes; Isle proves it** (B86). A full-screen
  window is drawn bare, so `DrmCompositor` can put its buffer on the
  primary plane; each surface gets dmabuf feedback with a scanout tranche
  of the primary plane's formats Isle can also render, so a game allocates
  what the plane takes, X11 windows Isle leaves alone included; feedback
  goes after the frame's primary scanout outputs are known. A bare window
  is a scanout candidate; a clipped one never, since a plane cannot clip.
  The pointer's image is resampled at a fractional scale to exactly the
  pixels it covers, so the cursor plane takes it. Overlay planes stay off
  on NVIDIA. Each output keeps a plane trace (`isle displays trace`): what
  the primary and cursor planes carried, whether the flip was async, VRR,
  the interval; a full-screen frame composited logs why.
- **A buffer is given back after the GPU has read it.** Under explicit
  sync a buffer's release is signalled when Isle drops it, so a composited
  frame holds the client buffers its elements sampled, popups and the
  pointer's surface included, until its vblank, or until the screen goes
  off or the session leaves; a scanned-out buffer is held by the plane
  until it is replaced.
- **Presentation is the display's.** A vblank's hardware time and sequence
  go to wp-presentation with the hardware flags, `Variable` refresh under
  VRR; layers and X11 popups get feedback too. linux-drm-syncobj where the
  device waits on sync points, wp-fifo, wp-commit-timing and
  wp-content-type are served; a commit's buffer is held until readable, a
  fifo barrier passed once its frame is drawn, a timed commit applied for
  the frame that covers it or at its deadline. A frame visits only the
  surfaces with a barrier or a timed commit outstanding.
- **VRR is decided per frame** (B87) from the output's setting, its
  connector (on demand, only at a modeset, or not at all) and whether it
  shows a full-screen desktop, focused or not. Under VRR a frame that
  would move only the pointer waits up to the panel's slowest refresh for
  the game's next frame, but only while the game is drawing; an idle
  game's pointer moves at once. A refused change is not asked for again
  until the wanted state changes.
- **Tearing only for a full-screen game that asks, where allowed** (B88):
  such a frame is rendered async with `ASYNC_SCANOUT_ONLY`, so Smithay
  flips it without vsync only when nothing but the primary plane changed
  and that plane holds the game's buffer. With the pointer shown the frame
  goes with vsync, as an async flip leaves the cursor plane alone.
- **Input goes before the frame.** The loop flushes clients before it
  draws as well as after, so a key taken in a frame's iteration does not
  wait for the frame. A frame asked for by the pointer alone, with no grab
  or drag, skips gathering what lies behind the shell's glass unless a
  shell surface drew.
- **Glass keeps its blur.** A glass shape that moves keeps its blur's
  textures, and a new one takes those of a shape of its size gone this
  frame, as a menu remounted for the next title does; the blur's luminance
  is read back a frame after it is copied, so the loop never waits on it.
- **Windows out of view are paced** (B89): a hidden game's frame
  callbacks and fifo barriers every 33 ms, any other hidden window's once
  a second. With the screens off, asleep or away from the console every
  window counts as hidden, since no frame reaches it; a game left waiting
  on its present takes the wait for a hang. The same timer frees, once a
  second, the textures of buffers clients have dropped (B222): the renderer
  does so only as a frame ends.

## How a frame reaches an HDR screen

- **HDR is a screen's state, set by a modeset** (B162). A screen whose
  EDID lists ST2084 and whose connector has `Colorspace` and
  `HDR_OUTPUT_METADATA` may run HDR10; its `hdr` setting relights it with
  `Colorspace=BT2020_RGB`, the EDID's volume as metadata and a 10-bit
  swapchain (XB30, then AB30, else 8-bit). Colour state rides only modeset
  commits, staged through the fork's connector state (alexparlett/smithay#6).
  A display is relit whenever its HDR state and its configuration disagree.
  Leaving the console turns an HDR output off with its colour reset, and
  the first frame back asks for HDR again; the greeter is always SDR.
- **Composited in SDR's terms, then encoded** (B163). The frame goes into
  an FP16 intermediate in extended sRGB, 1.0 the reference white, through
  its own damage tracker; the display gets one element, the intermediate
  drawn by the PQ pass, which decodes 2.2, scales by `sdr-white`, converts
  through SDR Colour's matrix (B164), applies night light's gains, clips at
  the peak and encodes PQ. A new white, peak, colour or warmth redraws it
  whole. Glass blurs in half floats.
- **Clients describe themselves** (B165). wp-color-management-v1
  (alexparlett/smithay#7) is served on every screen. A surface described
  as anything but sRGB with gamma 2.2 is converted into the blend space in
  the clip shader, or its own element when unclipped, with BT.2390's EETF
  above the screen's peak. The screen's colour target is set where every
  element list is built; a description change commits no pixels, so it
  moves a colour epoch and every screen redraws whole.
- **HDR10 full screen is scanned out** (B166) when the window is described
  as BT.2020 PQ, is topmost but Isle's own pointer and night light is not
  warming; the pointer is a PQ copy for the cursor plane. A frame Smithay
  composites instead is drawn again through the PQ pass after a buffer
  reset, and the intermediate is invalidated after a scanned-out frame.
- **Pictures are SDR** (B167). A capture, stream, colour pick or preview
  builds its elements against an SDR target, so the same conversion
  tone-maps HDR windows into SDR's white; the target lives only while an
  element list is built.

## How night light is applied

- **On the CRTC's gamma ramp, never the frame** (B91). Each lit screen's
  `GAMMA_LUT`, else its legacy ramp, is written outside `DrmCompositor`'s
  commits, which never touch it, so scanout stays on, the pointer is warmed
  with the rest, and captures, which never pass the ramp, are untinted. The
  ramp found is put back when the session leaves the console or ends and
  given again on return; a screen with neither is left as it is.
- **On an HDR screen, in the PQ pass** (B91, B163). The ramp is loaded as
  identity before the HDR modeset and never written after; the gains are
  the pass's, so captures stay untinted there too.
- **The warmth is a blackbody white point** in linear light, 6500 K being
  none. The schedule (Sunset to Sunrise from `isle-sun`'s reading of the
  time zone, Custom, or Off), Control Centre's tap until the schedule's
  next change, and Game Mode's hold decide it; changes fade, but Game Mode
  turns it off at once. Appearance Auto follows the same sun.

## How an app is built

- **On `isle-app`** (B94). An app gives a `Spec` (its reverse-DNS id, which
  is also its desktop file id, Wayland app id and bus name, its window's
  size, the lights' inset, its backdrop, the types it takes in a drop) and
  its root component;
  `isle_app::run` does the rest. A launch first claims the bus name with
  `org.freedesktop.Application`: when another instance holds it, the
  launch's URIs and activation token are handed over and the process ends.
- **The window is `freya-winit`'s,** in software by default, into
  softbuffer's shm buffers, premultiplied ARGB for a window with a backdrop
  and opaque otherwise, and on the GPU only in a `gpu` build with
  `FREYA_RENDERER` (B26). Freya draws the whole window each frame and
  presents it whole. What winit does not bind is bound on a second event queue against
  winit's own display and the window's surface: `xdg_activation_v1` to
  raise the window, `org_kde_kwin_appmenu` to name its exported menu,
  `gtk_shell1` to hand the toolbar's double, right and middle clicks to the
  compositor, `isle_titlebar_v1` to ask for the lights over the content at
  the app's inset (B95), and `ext_background_effect_v1` for the blur
  behind the backdrop, the rest of the window declared opaque (B98).
- **Drags go through the app's own `wl_data_device`** on that queue. An app
  refuses drops unless its `Spec` names the types it takes; a target states
  whether a drop where the pointer is would move or copy, and the compositor
  settles it with ⌥ and ⌘ and shows Bibata's `copy` while it copies. A drag
  out carries an image: an element drawn once by `isle_ui::snapshot` (a
  Freya runner of its own, off any window) and put on the drag's icon
  surface with the point the pointer holds. A cancelled or refused drop's
  image is the compositor's to send back to where the drag began.
- **The desktop is read from the compositor and followed:** the theme from
  `Shell1.Theme()` and `ThemeChanged`, every setting from `Settings1.Values()`
  and `Changed`, and whether `settings.kdl` and `tokens.kdl` are in force.
  An app writes through `Settings1` (Set, Reset, Remove); the value reads as
  set at once and a refusal is kept against its key for the row to show.
  One change a key is in flight at a time, a later one waiting in its place,
  and while a key's change is on its way the compositor's echo does not
  overwrite it, so a dragged slider sends only as fast as it is answered; a
  burst of change signals is read once.
- **One command table** declares every command with its menu, group and
  chord; the menu bar is exported from it as DBusMenu at `/MenuBar/1`, the
  App, Window and Help menus and the standard commands marked with their
  `isle-role` (Help always, empty when the app has nothing in it), and
  its chords are matched in the window, Cmd as `Modifiers::META`. Isle's
  own apps are never Cmd-translated, so Super arrives as itself. An app of
  many windows exports each window's menu at `/MenuBar/<n>`, and the focused
  window's table is the one in force.
- **Many windows, one data device.** `isle_app::app()` opens and closes
  windows of any kind; a window may be another app's modal child (an
  imported xdg-foreign handle and xdg-dialog) or float over a caller
  (`isle_float_v1`), and can export its own handle. The clipboard and drag
  and drop are `isle-app`'s own data device on its own queue, so a drag is a
  Wayland drag inside the window too. A drag leaves no window the pointer's
  focus, so the data device's motion moves Freya's pointer, and the wheel
  turned during one reaches the window under it as `isle_drag_v1`'s `axis`
  (`isle_titlebar_v1` version 5), which `isle-app` hands Freya as a wheel
  event: a list scrolls under a drag as it does under the pointer.
- **D-Bus and the daemons run on the app's worker,** a tokio runtime on a
  thread of its own; the UI thread awaits its results and never blocks.
- Menus, pop-ups, popovers and sheets draw inside the window (B94).

## How Settings writes

- **A pane is a component over two sources:** the desktop's values, for
  rows bound to `settings.kdl` keys, and the daemons' state, which the
  panes follow only once one asks (NetworkManager, BlueZ, PipeWire and
  power-profiles-daemon through the service crates; displays, keyboards,
  pointers, Control Centre's modules, Focus and the tray from the
  compositor; the portal's permissions; the app index). Their copies into
  the UI live as long as the app. A change to a daemon is an act carried
  out on the worker (B97).
- **A display change is the compositor's** (B96). Settings sends
  `Displays1.Configure` and shows "Keep these display settings?" counting
  down; the compositor applies the change at once, holds what it replaced,
  writes the change only on `Keep`, and puts it back at its own deadline,
  on `Revert`, or when the asking client leaves the bus. Scale and place
  write at once.
- **The panes are the record of rows:** each row's id, label, keywords,
  the key it shows and the sheet or sub-page it is on. Search, the
  Spotlight index (`data/settings/index.kdl`, generated by
  `isle-settings --write-index`) and Show Changed Settings read it; a link
  `isle-settings://<pane>/<row>` opens the row's sheet, rings the row and
  scrolls to it.
- **Show Changed Settings** compares the values with the schema's defaults
  in the app; Reset to Default is `Settings1.Reset` of the row's key.

## How Files lists a folder

- **The engine is `isle-fs`,** with no UI, shared with the Cleaner (B104).
  A listing reads the folder with `getdents` and one `statx` an entry,
  never mounting an automount point or waking a network server, on a
  thread of its own, and sends batches of 512; the first screen draws
  before the last entry is read. The type an entry's name says comes with
  it; its content is sniffed only when the name says nothing.
- **The model changes by rows.** A tab's `Folder` merges each batch in its
  order and takes single entries in and out, keyed by path, so the
  selection, the scroll and the rows on screen keep their places while a
  folder fills or changes. Hidden items and the names a typed filter
  leaves out are set aside, not dropped. A search is a place too, walked by
  `ignore`'s parallel walker and streamed into the same model.
- **One inotify watcher serves the process.** A watched change reads the
  touched names again off the window's thread; an overflow lists the
  folder again over what is shown. A folder on a remote mount is not
  watched and is read again when shown.
- **Mounts are read from the mount table and probed with deadlines,** so a
  share that never answers costs its row, never the window. Locations
  follows UDisks2 through `isle-disks` for drives and loop images and the
  table for the shares the system mounted.
- **Thumbnails come from a helper process,** `isle-thumbnail`, into the
  freedesktop cache, four at a time, so a file that crashes a decoder costs
  a restart of the helper (B105). The helper also renders PDF pages and
  video frames for Quick Look.

## How Cleaner scans

- **The engine is `isle-scan`,** with no UI, shared with P20's Storage
  page. Up to eight workers each read one folder at a time with
  `getdents64` and `statx`, never following a link. A walk crosses only into
  a mount of the filesystem it is on, never into `.snapshots`, and counts a
  file with several names once. It keeps folders, not files: each folder's
  own and total bytes and files and its own bytes by kind, plus the 500
  largest files, the 500 largest unused for six months and the duplicate
  candidates. Totals by kind are added up for the folders a view shows.
- **On btrfs the second walk counts bytes on disk** (B139). `st_blocks`
  counts bytes before compression, so after the walk `isle-clean-helper
  extents` reads each inode's compressed bytes through
  `BTRFS_IOC_TREE_SEARCH_V2` as root, each extent once, and the walk is
  made again with them, keyed by mount source, subvolume and inode.
- **Kinds and rules are data over the tree.** Ten kinds from folder names
  first, then endings. Cleanup's rules are KDL (`data/cleaner/rules.kdl`,
  the user's file beside it), matched over the tree in memory, outer before
  inner, a named rule before the general one; Steam's paths expand to every
  library `isle-games` reads.
- **Duplicates come after the walk,** at idle I/O priority: the candidates
  grouped by size, both ends' xxh3, then BLAKE3, read with `O_NOATIME`;
  FIEMAP says which copies share every extent.
- **Nothing moves but the basket.** One `isle-fs` Trash job, each item
  checked again for its device, inode and kind of file, with one undo; the
  system's share through the helper's fixed subcommands under Isle's own
  polkit actions.

## How Monitor samples

- **Only while shown** (B181). The compositor works out coverage when a
  redraw is queued and sends `isle_visibility_v1`'s `shown`; Monitor's
  sampler runs on its worker while `use_shown()` is true and leaves a gap
  in the graphs for the time unseen.
- **One sample, many readers.** `isle_sysinfo::monitor` asks only the
  readers its resource and footer need, sharing one fd scan between GPUs
  and network, reading a process's name, arguments and cgroup once, and
  reading slow hwmon chips (NVMe, SPD hubs, the Super I/O) on a helper
  thread only when a sample finds them old. NVML is loaded at run time;
  sock_diag is a hand-rolled netlink dump keyed by socket cookie (B182).
- **Acting goes through a pidfd** (B183), opened before the start time is
  checked; EPERM hands the same pid, start time and action to
  `isle-process-helper` under pkexec. Priority's `CPUWeight` is set on the
  app's scope through the user manager.
- **The window is a pure model.** Rows, filters, the hierarchy's totals and
  search are worked out from the sample and the window list, then drawn by
  `isle_ui::table` and `isle_ui::graph` (B184); the window list and
  `Session1.Holds()` come from the compositor over D-Bus.

## How Keychain reads secrets

- **Lists without secrets** (B185). `isle-keychain`'s store runs on its
  worker with its own Secret Service connection, the system bus for
  NetworkManager and polkit, `~/.ssh` and the agent; it lists items by
  attributes and follows the service's signals. `isle_secrets::fetch` is
  the one place a secret is asked for, its value held in
  `isle_secrets::revealed` until the click's work ends.
- **The gate is a grant Keychain holds** (B186). `isle_secrets::gate`
  asks polkit once for Keychain's own process and keeps the grant until
  five minutes without input in its windows, the lock's `LockChanged`, or
  exit.
- **Copies are the app's selection** (B187). `isle-app`'s data device
  offers a secret selection that it zeroes when cancelled; Keychain
  withdraws it after its period unless another copy replaced it, holding
  the process until then, and calls `Shell1.Copied` for the island.
- **Wi-Fi and SSH keys** (B188). `isle_secrets::wifi` reads saved
  profiles through `isle-network` and the password by where the profile
  keeps it; `isle_secrets::ssh` and `agent` parse keys with `ssh-key` and
  speak the agent protocol with `ssh-agent-lib`, past gcr's proxy.

## How AutoFill fills

- **The vault** (B208). `isle-vault` holds the sources behind one trait
  and the list in memory. The compositor's `autofill::vault` worker owns
  it, refreshes it, and answers one `Fetch` per field after
  `isle_secrets::gate` has the grant; Keychain reads the same sources in
  its store. Proton Pass's list comes from `isle-vault-list` (B213), a
  process per list that alone reads `pass-cli`'s secrets and answers with
  titles, websites and user names.
- **The field** (B209, B210). `text-input-v3` is served all session;
  `autofill::field` reads each focused field's purpose and hints,
  `autofill::atspi` its extents from AT-SPI focus events, the caret it
  commits where there are none (the fork's `cursor_rectangle_changed`),
  and the click that focused it where there is neither; extents that miss
  the caret or the click are not trusted again from that process. With
  extents it draws the icon in the field; with only a caret or a click, a
  prompt at the window's top, where ⌘\ opens its list instead of
  Spotlight. A key pressed with ⌘, Ctrl or Option is a shortcut, not
  typing. The icon or prompt and the list are the
  `autofill` shell surface (`isle_shell::autofill`), placed over the
  field's window and never focused; a choice commits through the
  field's `text-input-v3`. A field closed by a focus change is kept as
  `Left`, so it gets its place back when focus returns, and a fill whose
  fetch answers before then waits as `Waiting`.
- **The shortcut and Spotlight** (B211). `autofill::spotlight` adds the
  Passwords rows and, for ⌘\, types the chosen fields with
  `layout_strokes` through the keyboard device; a copy is
  `copy_secret`, kept out of the clipboard history.
- **Remembered choices** are the `autofill` state domain, ids only;
  Keychain writes them for "Use for {app}" and Remove.

## How a VPN connects

- **The services** (B214, B220). Each VPN service is a `Provider` in
  `isle_network::services::PROVIDERS`; `services::watch` runs every one's
  watch and publishes the `Services` snapshot, each service's state by its
  id, that the compositor and Settings each follow. Proton VPN
  (`services::proton`) runs `protonvpn` on the worker, one call at a time
  (`ISLE_PROTONVPN` names another program, for the tests' fake); its watch
  reads the account, countries and options at start and on a reread, a
  country's cities as they are wanted, and `status` while the tunnel is
  up. Page rows, Spotlight's ids and `vpn.on-demand-vpn` name a service's
  places `{service}:…`.
- **The tunnel** (B215). `isle_network::watch` asks each provider which
  connection is its tunnel and which dummy connection its kill switch, and
  sets them apart from the VPNs; a service's watch rereads on
  NetworkManager's signals. The
  compositor's `services/vpn.rs` draws the page, the module, the glyph and
  Spotlight's actions from both snapshots, so no frame waits on the CLI.
- **Connect and disconnect** run through `run_service` on the worker; a
  refused session is the head's Sign In…, any other error the page's error
  row. The last used is whichever VPN NetworkManager last had up
  (`vpn_remember_live` after each network and services snapshot), however
  it was connected; it and the recent places are kept in the `vpn` state
  domain.
- **Import** (B218). `isle_network::import` parses a WireGuard file into
  NetworkManager's settings and adds it with `AddConnection2` (interactive
  polkit allowed), or runs `nmcli` for OpenVPN; Settings asks the portal
  for the file and runs the import on its worker.
- **On demand** (B219). `vpn_on_demand` runs after each network snapshot
  and each `vpn.` setting change, and acts only when the network it judges
  differs from the last seen.

## How a file job runs

- **A job is a `Work` run on a thread of its own** (B106): copy, move,
  duplicate, trash, put back, erase, empty, new folder, rename, compress,
  expand, undo. It reports progress and asks through a channel; the window
  that started it answers its question in a sheet, or the front window if
  that one has closed, and the jobs button and the switcher card show it.
- **Nothing is lost before what replaces it is in place.** A copy writes a
  part file and renames it in with `RENAME_NOREPLACE`; a replace exchanges
  first with `RENAME_EXCHANGE` and trashes the old; Markup and Trim write
  beside the original, trash it, and rename the new file in. Within one
  filesystem a copy clones first.
- **Undo is a list of steps** a job records as it goes (made, moved,
  trashed), kept per window; a step that overwrote or erased something ends
  the window's undo there.
- **The Trash is Isle's own, by the freedesktop spec,** per volume: the
  home trash on the home filesystem, `.Trash-$uid` at a volume's top
  elsewhere.
- **Opening a file is Isle's** (B107): `isle-apps` resolves the MIME apps
  lists, Isle's own first, over the entries' types and the file's type's
  parents; a script or program never runs by opening it, and a file nothing
  opens asks in Open With. The compositor's launch path resolves the same
  way, so Spotlight, the dock and Files agree.

## How the panels answer

- **The portal backend hands the request to Files** (B108). `isle-portal`'s
  FileChooser holds the frontend's reply, exports the Request and calls
  `io.github.alexparlett.Isle.Files1.Choose` on Files' name, which D-Bus
  activation starts as a service with no window; Files answers once with
  an `Answered` signal. The Request's Close calls `Cancel`, and Files
  leaving the bus answers cancel, so every request has exactly one answer
  and no D-Bus timeout answers for the user. `Files1` takes calls only from
  the backend's owner.
- **The panel is a modal child of the asking window** (B109). Files opens
  its window with the request's `wayland:` handle: `isle-app` imports it
  with xdg-foreign v2 and marks the window modal with xdg-dialog before its
  first commit, and the compositor hangs it as a sheet under the parent's
  bar and counts it under the parent's app. A request with no parent, or
  an X11 parent, gets a window of its own. One panel per parent; a second
  request waits. A parent that goes takes its panel with it; one already
  gone when Files imports its handle gets `destroyed` back, and the panel
  closes as it opens and answers cancel.
- **What it answers.** Open, Save collapsed and expanded, SaveFiles as a
  folder; filters by glob and by MIME type with wildcards, choices, the
  current filter and `writable`. A chosen file joins `recently-used.xbel`.
  The folder, view and Save's expanded state are kept per app.
- **Isle's own apps ask the same way,** through `isle_app::portal`, with
  their window exported for the sheet: Settings' Wallpaper Choose….

## How Quick Look floats

- **Quick Look is Files' window,** one at a time, shown by Space or ⌘Y in
  Files and by `io.github.alexparlett.Isle.QuickLook1` for Spotlight and the
  capture thumbnail; it follows its caller's selection and tells a caller
  over the bus which item shows and when it closed. Something new shown in
  the open window waits for unsaved Markup: a screenshot's is saved, any
  other's asked about (B221).
- **It floats over its caller without its keyboard** (B110). `isle-app`
  asks for an `isle_float_v1` object (`isle_titlebar_v1` version 3) before
  the window's first commit, naming the caller by an xdg-foreign handle or
  as `isle:` and a shell surface's name. The compositor parents it to the
  caller's window, raised with it and out of the switcher, never focuses it
  as it maps, and moves the keyboard to it only on a click into its top
  band; a float over a shell surface is drawn above the shell's overlays,
  so Quick Look sits over Spotlight while Spotlight keeps typing. A float
  has minimise disabled. A screenshot from its thumbnail asks for the
  `normal` keyboard instead, focused as it maps and by any click (B122).
- **The renderers read off the window's thread:** images through Skia,
  text and code highlighted by syntect, PDF pages from the helper as they
  scroll in, audio and video through freya-video, archives by `bsdtar`,
  icon and facts for the rest. Markup draws its marks as an SVG layer in
  the image's pixels and renders them at full resolution on Done; Trim
  re-encodes the kept range with ffmpeg (B111).

## How a context menu opens

- **Outside the window, drawn by the shell** (B154). The app exports the
  menu over DBusMenu and asks for it through `isle_menu_v1`
  (`isle_titlebar_v1` version 6) with a rectangle and a side.
  `menus/surface.rs` reads the tree on the worker and draws it with
  `isle_ui::Menu` in the window menu's placed surface, which takes the
  keyboard; `place` flips and slides it onto the screen, and a menu flipped
  at the trailing edge is drawn `leading`, its submenus to the left. The
  choice goes back as DBusMenu's `clicked`, but a standard item Isle runs
  (`isle-role`, as `close-window`) is run by Isle; `closed` is sent
  whenever the surface closes, a press outside included, which reaches
  nothing else, and after a choice only once the app has answered the
  `clicked`, so an app takes a `closed` with no choice before it for a
  dismissal. A menu opened from the keyboard opens with its first item
  selected. While open, a `LayoutUpdated` reads the tree again and redraws
  it.
- **Isle's apps show theirs through it.** A window of `isle-app` provides
  an `isle_ui::MenuHost` when the compositor offers version 6;
  `ContextMenu` and `AnchoredMenu` then draw nothing in the window and show
  through it. `isle-app`'s `menus.rs` exports the entries at the window's
  `/Menus/<n>`, numbering them afresh each show so a choice from a menu
  since replaced finds nothing, and hands the owner its own ids back. Its
  Wayland queue is read only when dispatched, so it is polled each frame
  while a menu is open, for the `closed` that becomes `MenuEvent::Back`.
- **The owner builds rows and acts together.** Files' `menus.rs` makes
  each menu for what was pressed (items, the folder's background, a tab,
  a sidebar row, the path bar, List's header) as `MenuEntry` rows whose ids
  index a list of acts; the window holds the open one and runs the chosen
  act. Most acts name a menu-bar command, so a context menu and the menu
  bar run the same code, on the items the menu was opened for rather than
  the selection when the pressed item was outside it. Those items are
  ringed while the menu is open.
- **What waits is filled in after.** Open With's apps are read off the
  window's thread; the menu opens without them and is rebuilt when they
  arrive, if it is still the same menu.
- **From the keyboard** the Menu key and ⇧F10 open the selection's menu
  under the cursor's item with its first row selected; while a menu is
  open the window's own keys stand aside.
- **In the window, without the protocol.** Under another compositor, and
  in `isle-ui`'s own tests, `isle_ui::ContextMenu` draws the menu on the
  window's material in an overlay the window's size; `menu::place` puts its
  top-leading corner on the point and flips it to whichever side fits, and
  a press on the overlay or Escape ends it with `MenuEvent::Back`. It
  cannot pass the window's edge. `AnchoredMenu` draws pop-up buttons' and
  pull-downs' menus under their anchor the same way.

## How widgets and providers run

- **The dashboard is the compositor's** (P17, as Spotlight and Mission
  Control are). `isle-compositor/src/dashboard.rs` holds the open state:
  the screen, its layout read from `dashboard-output[<identity>]`, edit
  mode, the selection, a press being dragged, the menu, the form, the
  gallery and the consent panel. The pure grid is
  `isle_shell::dashboard::grid`: the extent from the tokens, packing, the
  soft push worked out from the layout before the drag, sizes, undo.
  `dashboard` is a placed Overlay surface drawing a `Frame`; keys reach
  the model first, through the compositor's key chain, and presses in edit
  mode are hit-tested against the model as the divider's are, leaving the
  surface's own controls to Freya.
- **Drawn as the lock is.** The render pass puts the island and the
  surfaces (`dashboard`, then `dashboard-plates`, then edit mode's
  `dashboard-cells`) over `material-lock-wash` and the softened wallpaper;
  once the backdrop is opaque nothing under it is drawn.
- **Moved by pieces** (B131). The surfaces are drawn at where things
  land. Opening and closing, and while the soft push's neighbours flow,
  the compositor draws each texture as pieces (`Shell::pieces_of`): one
  per widget, scaled about its own centre or moved by its spring's offset
  (`dashboard_flow.rs`), so neither Freya surface is redrawn for it. The
  ghost and a dropped widget landing are the front surface's. The island is covered on
  that screen, so events wait. One overlay at a time is `close_overlays`.
- **Nothing runs closed.** Opening starts what the placed widgets read:
  volumes' use read on the worker, `isle-sysinfo` sampled every two
  seconds while a System widget shows, Open-Meteo fetched when a forecast
  is stale, and each provider; closing stops them. Timers alone run on,
  in the `widgets` state domain with the last data and the sources'
  fetches, posting the island's Timer activity and timer-end event.
- **A provider is a folder and a sandboxed program.** `isle-providers`
  reads `widget.json`, runs it under `bwrap --unshare-all` with `/usr`
  read only, `/usr/bin` holding only `sh`, `env`, python3 and the commands
  granted, granted paths bound, Isle's own config and state hidden, buses
  through `xdg-dbus-proxy --filter`, and hosts through a filtering HTTP
  and CONNECT proxy on a Unix socket, reached from the sandbox's loopback
  by `isle-provider-init`. Settings, size and instance go in on stdin; one
  JSON answer comes out, or a line at a time from a stream, read for its
  template. Grants are `provider[<id>].granted`; changing one restarts its
  runs.
- **Sources are git repositories read through gitoxide.** A shallow bare
  clone under `~/.cache/isle/widget-sources/` is fetched when Browse
  opens; `providers.json` and each `widget.json` are read from the fetched
  tree, and an install writes the provider's folder from the tree into
  `~/.local/share/isle/widgets/` through staging with
  `.isle-install.json`. Installing goes through the consent panel, which
  grants what it declares and allows its source; Settings › Privacy &
  Security › Providers is the one place grants change after. Yours' Tag
  release… goes the other way through gitoxide too
  (`isle_providers::release`): the folder written as a tree, committed
  when it changed, the index left matching, and the commit tagged
  `v<version>`.

## How Isle is installed

- **One package** (B100). `pkg/arch/PKGBUILD` builds `isle-git` from
  GitHub, or from the checkout's HEAD through `tools/package.sh`, which
  keeps its target directory in `~/.cache/isle/pkg` and installs with
  `pacman -U`. Two cargo builds: the compositor, supervisor, CLI and
  helpers together, Settings alone. The compositor's Skia, with GL, is
  built from the crate's sources with the system's `ninja` (and `gn` where
  installed, else the crate's own);
  Settings' is the prebuilt archive in `source=()`. A test crate,
  `isle-package`, checks that the PKGBUILD and the tree agree and that no
  shipped code reads the build tree.
- **What it installs.** The six binaries; the session entry; the user
  target; the portal backend file and `isle-portals.conf`; Settings'
  desktop entry and D-Bus service; `/usr/lib/pam.d/isle`, and
  `isle-greetd` and `isle-greeter` for the greeter; `tmpfiles.d` entries
  for the greeter's cache, its state and the published looks; the NVIDIA
  profile in `/etc` (the driver reads no `/usr/share` directory); an i2c
  `uaccess` rule and `i2c-dev` for DDC/CI.
- **Beside another desktop** (B101). Isle's greeter lists every installed
  session (B140), tuigreet standing in when it cannot draw (B142). Each
  desktop's portals file chooses from the one backend file; the lock
  marker is named for the logind session; the logs are apart.
- **Login Items** (B102). `isle_apps::autostart` reads the entries; the
  compositor waits on the worker until the user manager names its display
  and `graphical-session.target` is active, then launches the items not
  still running. isle-tty sets `ISLE_LOGIN_ITEMS=0`.
- **`isle setup`** (B103). Steps with check, apply and undo and their
  record; the root half is `isle setup --as-root`, run through sudo or
  pkexec.

## How the greeter signs in

- **The mode** (B140). `isle-compositor --greeter` sets `greeter::on()`
  before any thread starts, with `XDG_CACHE_HOME` and `XDG_STATE_HOME` in
  `/var/cache/isle-greeter` and `/var/lib/isle-greeter`. `run` takes its
  own branch: the default settings, the shipped tokens, `start_locked`,
  `worker::spawn_greeter`, and none of a session's names, state or
  clients. `unlock` returns at once in it; the island is not drawn.
- **Its log.** greetd gives the greeter its VT for stdout and stderr, so
  `isle setup` writes the command as `systemd-cat -t isle-greeter
  isle-compositor --greeter`: `journalctl -t isle-greeter` reads it.
  Applied again over the bare command, the step keeps its first record, so
  undo still restores the greeter from before Isle.
- **The conversation.** `isle_auth::greetd` speaks greetd's IPC;
  `greeter.rs` owns a task on the worker that holds the connection and
  takes `Talk`s from the loop, posting each `Heard` back with the
  generation it was asked in. The lock's `submit_password` hands the field
  to it instead of `isle-auth`; PAM's question is the field's placeholder,
  its info lines the status line, a refusal the lock's shake.
- **Users and sessions.** AccountsService, listed again when it comes onto
  the bus; `isle_apps::sessions` for the menu. The face's model gains
  `Greeter`: the list, the selection, the sessions, PAM's question.
- **The look** (B141). `greeter_look.rs`: `Isle::publish_look_soon` from
  `apply_settings` and a newly shown picture in a session;
  `greeter_take_look` in the greeter for the selected user, through
  `isle_settings::text_of` and the settings store.
- **The way out** (B142). `greeter::count_start` before the backend, and
  `greeter_drew` after a frame on the face's screen.

## How an update runs

- **The check is the compositor's** (B176). `updates.rs` schedules it on
  the worker, half a minute after the session starts, hourly and after a
  wake; `isle-updates::check` runs `checkupdates`, `git ls-remote` of
  Isle's branch against the installed `isle-git`'s commit, `flatpak
  remote-ls --updates` and `paru -Qua --mode=a`, each skipped when its tool
  is missing, and never while a run or pacman's lock is live. What
  IgnorePkg holds back, which `checkupdates` drops, is found by `pacman -Qu`
  against checkupdates' database and reported apart as `held` (B196).
  `Updates1` publishes the list with the System section's packages (B149).
- **A run is a part in a unit.** `Updates1.Install` takes parts (`system`,
  `isle`, `flathub[:id]`, `aur[:name]`, `install:` and `remove:`
  `<catalogue>:<id>`), starts `isle update run` through `systemd-run --user
  --collect` as `isle-update.service`, and refuses a second pacman run
  while one is active. The run reads its tool's lines under `LC_ALL=C.UTF-8`
  into `update.json` under the runtime directory, written whole and
  renamed; the compositor watches the file, so a restarted compositor shows
  a run it did not start. Stop sends the unit SIGTERM while pacman's lock
  is free.
- **Isle's build is paru's** (B177). The run writes its own paru config
  with a PKGBUILD repository fetched from the branch and builds `isle-git`
  in repository and PKGBUILD mode, the pacman calls going through pkexec
  under Isle's `auth_admin_keep` action.
- **A restart owed is read, not kept** (B178). `isle-updates::restart`
  reads the module tree, the NVIDIA module's version against pacman's local
  database and the compositor's and supervisor's `/proc/<pid>/exe`, under
  a root the tests replace.

## How Store reads its catalogues

- **One model, four sources** (B179). `isle-catalog` reads AppStream's
  collections for System and Flathub, every repository package from
  `pacman -Ss`, CachyOS's `.files` database for the desktop entries of
  apps AppStream lacks, with Flathub's catalogue describing them
  (`isle-catalog::system`, B195) and an installed package's own metainfo,
  found through pacman's local database, over Flathub's (B197), the AUR's
  RPC on demand, and the AppImages `isle-apps` registered; installed
  packages come from pacman (`-Qe`, and `-Qm` for the AUR's). The `.files`
  database is kept only when `gpgv` finds it signed by a key in pacman's
  keyring (B197). Store reads and plans off its window's
  thread; icons in JPEG XL are made PNG and screenshots kept under
  `~/.cache/isle/store/`.
- **An AppImage file opens in Store** (B207): the window takes `Open`
  requests naming files to a page read by `isle_apps::appimage::inspect`,
  which unpacks the image's entry, icon and metainfo without running it.
  Get moves or copies it into `~/Applications` with no sheet, and the
  compositor's registration does the rest; `mimeapps::opening` answers
  `Run` for an image already registered, so Files starts its app.
- **Get and Remove go through `Updates1`** (B180): the sheet's lists come
  from pacman's `--print`, the AUR's info and `flatpak remote-info` run as
  the user, then the part runs as every update does. An AUR Get or update
  fetches each package base it needs into a git checkout under
  `~/.cache/isle/store/aur/`, reads the scripts at the fetched commit and
  marks the lines worth a look by level (B147, B191, `isle-store::scan`);
  the part carries those commits, and the run checks them out, copies them
  into a PKGBUILD repository of its own and installs from it alone with
  `paru -S --mode=pkgbuilds` (B189). A Get's plan reads conflicts against
  pacman's local database; the part's `+replace` lets that run's pacman
  remove what the sheet named (B193).
- **What the check adds for Store** (B190, B192). `isle-updates::notice`
  reads CachyOS's update notice when the repositories have updates;
  `isle-updates::devel` lists `-git` packages whose source has moved past
  the commit they were built from, by `git ls-remote`.
- **A package's services** (B197). `isle-store::services` reads the
  enable-able `.service` units an installed package owns, system and
  user, and `systemctl is-enabled` for each; Start is `systemctl [--user]
  enable --now`, a system unit's password asked by the session's polkit
  agent.

## Rules the layout enforces

- Anything new the shell draws, a material, a shadow token, an effect or a
  component in `isle-ui`, goes into the warm-up scene
  (`isle-shell/src/warm.rs`) in the change that adds it; what the scene
  leaves out compiles its programs on its first open, a dropped frame.
  `bench first_menu_draw` shows the first draws.
- Nothing that can block runs on the main thread. Services, D-Bus, file
  and icon work and search run elsewhere and reach the loop through
  calloop channels; PAM runs in the `isle-auth` process (B9, B67).
- A shell surface's event handling and drawing run behind a panic
  boundary; a panicking surface is rebuilt, a panicking service restarted.
  A panic in the compositor core ends the session and the supervisor
  starts a new one (B9).
- The compositor is the one writer of settings. Apps, the shell and the
  CLI change settings through its D-Bus interface, each app's preferences
  as its own section of `settings.kdl`; hand edits are picked up by a
  watcher, and while the file does not parse every write is refused
  (B10, B27).
- Apps read system state through the shared service crates and desktop
  state (settings, window places, the current mode) through the
  compositor's D-Bus interface; there is no separate desktop daemon (B11).
- One GPU context: the shell draws with Skia on the compositor's own EGL
  context, so it adds no per-process driver cost (B7; measured in
  `docs/research/rust-desktop/shell-ui-spike.md`).
- Open and close transitions of shell surfaces are animated by the
  compositor (B7).

## Data on disk

| Store | Where | What | Written by | Watched |
|---|---|---|---|---|
| `settings.kdl` | `~/.config/isle/` | the user's choices, apps' preferences included | the compositor, into the file's own text (B36), or the user by hand | yes |
| `tokens.kdl` | built into Isle; `~/.config/isle/` over it | design tokens | the user by hand; Isle never writes it | the user's file |
| `translation.kdl` | built into Isle; `~/.config/isle/` over it | Cmd translation tables (B45) | the user by hand; Isle never writes it | the user's file |
| state | `~/.local/state/isle/<domain>.json` | window places (`places`), desktops per output (`desktops`), the capture toolbar's mode, place and portion (`capture`), notifications and their records (`notifications`), what the user turned on or off in Focus (`focus`), Spotlight's use (`usage`) and Run's history (`commands`), Settings' pane last shown (`settings-app`), session restore, crash history | the compositor and the supervisor | no |
| clipboard history | `~/.local/state/isle/clipboard/` | `index.json` and each copy's types as files, mode 0600 | the worker | no |
| caches | `~/.cache/isle/` | media art (`art`), notifications' images (`notifications`), tray items' pixmaps (`tray`), shots for apps through the portal (`portal`, a day) | the worker | no |
| shots and recordings | `$XDG_PICTURES_DIR/Screenshots`, `$XDG_VIDEOS_DIR/Recordings` | by macOS's names | the worker, `isle-record` | no |
| crash records | `~/.local/state/isle/crashes/` | the last ten | the compositor's panic hook and watchdog, then the supervisor | no |
| session log | `~/.local/state/isle/logs/session.log`, `.old`; the user journal as `isle-compositor` | this session's and the last | the supervisor | no |
| setup record | `/var/lib/isle/setup.json`, `~/.local/state/isle/setup.json` | what `isle setup` changed, for `--undo` (B103) | `isle setup` | no |

## Delivery

A PKGBUILD in this repository builds Isle from git; it is installed with
paru and updated through pacman (B29). How it is built and installed is
How Isle is installed.

## Dependencies held as forks

- **Smithay**, through `alexparlett/smithay` (B6), pinned by revision on
  its `isle` branch: upstream master at `24647fc8` (2026-10-20) with Isle's patches, each
  merged by pull request in the fork, none offered upstream (B43). The X11 window manager tracks windows' bounding shape (SHAPE) and
  reads Steam's `STEAM_GAME` label (alexparlett/smithay#2), and an
  xdg-foreign export is looked up by its handle (alexparlett/smithay#3), which
  the share picker uses to hang on the asking window; DRM async page flips,
  Smithay #1948 rebased (alexparlett/smithay#4), and wp-tearing-control
  (alexparlett/smithay#5); `FrameFlags::ASYNC_SCANOUT_ONLY`, which keeps
  a composited frame on vsync; and, for HDR (P22), ported from the
  community's `ds-hdr-master`: connector colour state committed with the
  modeset (alexparlett/smithay#6) and wp-color-management-v1
  (alexparlett/smithay#7); `TextInputActivation` hooks for a content type
  committed without a new enable (alexparlett/smithay#9) and for the
  cursor rectangle (alexparlett/smithay#10); its winit backend on winit 0.31.0-beta.4
  (B161). Its `master` follows upstream; moving Isle to a
  newer upstream is a rebase of `isle` and a revision bump.
- **Freya**, through `alexparlett/freya` (B7), pinned by revision of its
  `main`, upstream 0.6 merged (B161), which carries `freya-embed` (the embedding crate made from the
  spike's glue), an idle `Timeout` that sleeps, and thread-local contexts
  restored on unwind (alexparlett/freya#10), and accessibility nodes built
  only while a screen reader listens with the software driver's alpha, on
  softbuffer's unreleased `AlphaMode` pinned by revision
  (alexparlett/freya#11, B98), a window that resizes itself on Wayland drawn
  at its new size (alexparlett/freya#16), and the Mac's Control motions in a
  text field with nothing typed on a Cmd or Control chord
  (alexparlett/freya#17, B160). A git-ignored
  `.cargo/config.toml` may patch it to a local checkout while working on
  the fork.
- **winit**, through `alexparlett/winit`, pinned by revision on its `isle`
  branch with `[patch.crates-io]`: the 0.31.0-beta.4 tag, which Freya and
  Smithay build against, with Isle's patches, each merged by pull request in
  the fork. `with_data_transfer(false)` leaves winit's data device unbound, so
  Isle's apps answer drags with their own (B161). Its `master` follows
  upstream, whose event loop API has moved on; `isle-on-master` carries the
  same patches there for when Freya and Smithay follow.

## Repository

Isle v1 (Hyprland and Quickshell) was removed at cut-over (B16); its last
state is the `v1` tag. The Cargo workspace
is at the root: `crates/` holds `isle-compositor`, `isle-session`, `isle-cli`
(the `isle` command), `isle-ipc`, `isle-settings` with its derive,
`isle-state`, `isle-bus` (what the service crates share: the buses, a daemon's name
followed, snapshots and listeners), the service crates `isle-power`, `isle-audio`,
`isle-brightness`, `isle-network`, `isle-bluetooth`, `isle-media`, `isle-disks`,
`isle-keychron` and `isle-tray`, `isle-notifications` (the notification server), `isle-focus` (which Focus
is in force), `isle-fakes` (fake system daemons for the tests), `isle-apps` (desktop entries, app resolution, icons and LauncherEntry's
badges), `isle-games` (launchers' libraries: names, covers and launch links, and
which processes descend from them), `isle-sun` (sunrise and sunset from the
time zone's coordinates), `isle-search` (Spotlight's
sources, the matcher, ranking and the file index), `isle-keys` (keyboard
profiles, chords, the shortcut set's table, translation tables and the engine),
`isle-menus` (the menu tree, its DBusMenu and GMenuModel clients and the registrar),
`isle-portal` (the portal backend's interfaces), `isle-record` (the recorder),
`isle-shell` (the surface host), `isle-tokens`, `isle-ui` (the
Freya side shared with Isle's apps) and `isle-preview`; `data/` holds the shipped tokens with their schema and
contrast check, the translation tables, the Phosphor subset with Isle's own glyphs,
Spotlight's actions, the portal's description and preferences, the emoji table with its generator and the Settings row index, and
the vendored `gtk-shell.xml`. `spikes/shell-ui/`
is the throwaway code behind B7 and is not built on.
