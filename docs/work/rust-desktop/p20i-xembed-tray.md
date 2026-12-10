# P20i · Tray icons from X11 programs

Planned 2026-12-07 and built the same day at the user's word, B198. The
host run is owed.

Battle.net, run through Faugus on the host, put a white 160×20 window in
the corner of the screen with its tray icon inside. Wine and Proton docks
tray icons only through XEmbed: it asks for the owner of the
`_NET_SYSTEM_TRAY_S0` selection and, finding none, `explorer.exe /desktop`
draws a tray of its own as an ordinary untitled X11 window, which
the compositor leaves where it asks (D40). B61 said that XEmbed-only
programs show nothing. They show this window instead.

P20i makes the icon a tray item like any other. A small bridge owns the
XEmbed tray selection on Isle's X display, embeds each icon out of sight,
and publishes it as a StatusNotifierItem to `isle-tray`, so it sits in
Control Centre's tray, takes clicks, and goes when its program goes.

What it must get right: no X11 tray window is ever seen on screen; a click
reaches the program as a real click and its menu opens by the tray; an
icon that changes is redrawn; a bridge or Xwayland that dies leaves no
dead items and docks the icons again when it comes back.

On the host, until P20i is built, the Battle.net prefix has
`HKCU\Software\Wine\Explorer\ShowSystray = 0`, which stops Wine's own
tray window and loses the icon. The close sets it back.

## What it answers to

- Decisions: B61 (the tray is Isle's own watcher and host), B50 (DBusMenu
  client), D40 (untitled X11 windows unmanaged), B11 (service crates).
- Intent: `platform.md` the tray 7; `shell.md` Control Centre 9.
- Earlier packets: P8 choice 17 ("XEmbed-only programs show nothing"),
  which this packet revises; P4's X11 window manager.
- Evidence: `docs/research/rust-desktop/services-2026.md` (Wine's SNI
  driver unmerged; `xembedsniproxy` bridges). The host's journal and
  `xwininfo` of 2026-12-07: the window is `steam_app_*`'s, from the pid of
  `explorer.exe /desktop`, untitled, 160×20, skip-taskbar, with no
  `_NET_SYSTEM_TRAY_S0` owner.

## Choices this plan makes

### Scope

1. **P20 gains P20i,** after P12b (the user's word, 2026-12-07).
2. **P20i holds:** the bridge, its start and restart by the compositor,
   its windows kept out of the scene, the icon's image and its updates,
   clicks and scroll, B61 revised.
3. **Left out:** XEmbed balloon messages (`SYSTEM_TRAY_BEGIN_MESSAGE`;
   Wine sends notifications through the notification service instead);
   embedding anything but tray icons; programs on a second X display.

### The bridge

4. **A program of its own, `isle-xembed`,** on `x11rb` and `zbus`, one per
   X display. Started by the compositor when Xwayland is ready, with
   `DISPLAY` and the session bus. Started again when it exits, after the
   same pause that doubles with each death that Xwayland gets. Rejected:
   inside the compositor's window manager (Smithay's `X11Wm` owns its
   connection, and a slow `GetImage` would stall the main loop);
   `xembedsniproxy` (it ships in `plasma-workspace`, which brings Plasma
   with it); hiding Wine's window (the icon stays out of reach).
5. **It owns `_NET_SYSTEM_TRAY_S0`** with a manager window, sends the
   `MANAGER` client message to the root, and sets
   `_NET_SYSTEM_TRAY_ORIENTATION` to horizontal and
   `_NET_SYSTEM_TRAY_VISUAL` to a 32-bit ARGB visual, so an icon with
   alpha comes through. `SYSTEM_TRAY_REQUEST_DOCK` docks an icon.
6. **Each icon is embedded in a container of the bridge's**, an
   override-redirect window of 32×32 logical pixels, with
   `XEMBED_EMBEDDED_NOTIFY` sent. `_XEMBED_INFO`'s mapped flag decides whether the
   item is there. The container stays mapped so the icon keeps drawing.
7. **The compositor never draws or hits a window of the bridge's.** It
   started the bridge, so it knows its pid, and asks the X server (XRes)
   which client made a window with no `_NET_WM_PID`, as the bridge's have
   none. Rejected: putting the container off screen or at opacity 0 (Isle
   draws unmanaged windows where they ask and reads no opacity property).
7a. **Wine's own tray is not drawn while the bridge is installed.** Added
   after 20i.1: Wine maps its tray window when the tray goes and leaves it
   mapped, empty, when the tray comes back and it docks again. An untitled
   window of a process whose command line is `explorer.exe /desktop` (no
   virtual desktop) is that window.

### The item

8. **One session-bus connection per icon,** registered with the watcher
   by object path, and dropped when the icon goes, so `isle-tray` removes
   it as it does any item whose owner leaves the bus. No change to
   `isle-tray`.
9. **The item's properties:** `Id` from the icon window's `WM_CLASS`;
   `Title` from its `_NET_WM_NAME` or `WM_NAME`, else the class;
   `Category` ApplicationStatus; `ItemIsMenu` false; no `Menu`. The icon is
   `IconPixmap`, read by `GetImage` of the icon window when XDamage reports
   damage, at most once a frame, and sent as `NewIcon`. A 24-bit icon is
   taken as opaque.
10. **Clicks are X clicks at the item.** `Activate(x, y)` is a left
    click, `ContextMenu(x, y)` a right click, `SecondaryActivate` a middle
    click, `Scroll` buttons 4 to 7. The bridge moves the container to
    (x, y), the pointer's place when Control Centre was pressed, and sends
    the press and release to the icon with `SendEvent`, so Wine's cursor and
    its menu are there. XTest was dropped at 20i.1: rootless Xwayland gives
    its pointer only to the X window under the Wayland pointer.
11. **Control Centre's right press on an item with no menu is
    `ContextMenu`,** where it was `SecondaryActivate`. The middle press
    stays `SecondaryActivate`.
11a. **The program's menu is drawn over Control Centre,** revised at the
    user's word after the first build closed Control Centre and left the
    menu alone mid-screen. The next override-redirect window mapped within
    1.5 s of the right press is the menu: drawn and hit above the shell,
    and a press in it is the program's. Its unmapping closes Control
    Centre; a press anywhere else or Escape closes Control Centre, and the
    compositor tells the bridge (a line on its standard input) to send the
    menu a press just outside it, which Wine takes as a dismissal.

### The record

12. **B61 revised:** XEmbed-only programs reach the tray through
    `isle-xembed`. P8 choice 17 marked revised.

## The workspace

- `isle-xembed` (new crate): the selection, the containers, the damage
  reads, the items, the clicks.
- `isle-compositor`: `xwayland.rs` starts and restarts the bridge and keeps
  its pid; the scene and hit tests leave its windows out;
  `test_x11_client` gains a dock request.
- `pkg/`: the new binary in Isle's package.

## Phases

### 20i.0 · The note and the record

`platform.md` the tray 7, B61 revised, P8 choice 17 marked; `state.md`,
`progress.md`, README.

### 20i.1 · Probes (answered 2026-12-07)

wine-11.23 in the VM with `wine taskmgr`, whose CPU meter is a tray icon with a
menu on its right press, against the bridge itself:

- Wine docks when a tray appears after its start, with a new icon window,
  but leaves its own tray window mapped and empty (choice 7a).
- Wine's icon window takes the 32-bit visual, and `GetImage` reads it
  (Task Manager's meter, 13×13 once cut).
- An XTest press never reaches Wine; a `SendEvent` press does, with
  Wine's cursor at the event's root point (choice 10).
- Wine's menu opens at that point above every window, Control Centre
  closed.

The plan was:

In the VM with Wine and a small Win32 program built with mingw that calls
`Shell_NotifyIcon`, with a menu on right click: does Wine dock when a
selection owner appears after its start; does Wine take an ARGB visual;
does `GetImage` of a mapped child read under rootless Xwayland; does a
click reach Wine through XTest, through `SendEvent`, or both; where does
Wine's menu open, and above Control Centre or under it. Each answer goes
into this sheet; a choice that falls goes back to the user.

### 20i.2 · The bridge

Selection, dock, containers, the item per icon, damage reads. Tests with
`test_x11_client` docking an icon: the item appears at the watcher with its
pixmap, a redraw sends `NewIcon`, and the item goes when the client exits.

### 20i.3 · The compositor

Start, restart with Xwayland, the pid rule. Tests: nothing of the bridge's
in the scene; the bridge back after it is killed.

### 20i.4 · Clicks

Activate, ContextMenu, SecondaryActivate and Scroll as 20i.1 settled.
Tests with `test_x11_client` reading the button it was sent.

### 20i.5 · The walk and the host

In the VM, with real input: the mingw program's icon in Control Centre,
its click, its menu, its icon change, its exit; Xwayland killed and the
icon back. On the host: `ShowSystray` removed from the Battle.net prefix,
Battle.net's icon in the tray and its menu working, and no white window.

## Not in P20i

Wine's SNI driver (unmerged upstream; would make the bridge unnecessary
for Wine but not for other XEmbed programs). Tray icons of X11 programs
that are not Wine, beyond what the bridge serves anyway.

## Depends on, and feeds

Depends on P8 (`isle-tray`, Control Centre's tray) and P4 (Xwayland and
its window manager). Feeds nothing.

## Done when

No X11 tray window shows on the host or in the VM; a Wine program's icon
sits in Control Centre's tray, redraws, takes left, right and middle
clicks and scroll, and goes when the program exits; the bridge and
Xwayland each survive being killed; the Battle.net prefix is back to
Wine's default.

## Outcome

Built 2026-12-07: `isle-xembed` (the selection, containers, damage reads,
items, presses; four unit tests on the pixels), the compositor's start,
restart and pid rule with Wine's tray rule (a unit test on the command
line), Control Centre's presses with the pointer's place and
`ContextMenu`, the test client's `--dock` and `colour`, and
`tests/xembed.rs` (docked, shown, never drawn, each press, redrawn, gone
with the client). The tray and X11 suites pass with the bridge running.

In the VM with real input: Task Manager's icon in Control Centre; a right
press closed Control Centre and opened Task Manager's menu at the pointer;
its Close quit Task Manager and the item left. The bridge killed came back
in two seconds and Wine docked again with its empty tray window not drawn;
the menu opened again after it. Xwayland killed: the bridge came back with
it, started once. No panics.

Revised the same day (choice 11a): the menu over Control Centre, closed
with it. The test client's docked icon opens a menu of its own on a right
press, and `tests/xembed.rs` checks it drawn with Control Centre open,
closed by a press outside, by a choice and by Escape. In the VM with real
input: Task Manager's menu opened beside its icon over a hover-opened
Control Centre, which stayed; its entries highlighted under the pointer;
Always on Top took effect and closed both; a press in Control Centre
outside the menu and Escape each closed both. A press inside a
hover-opened Control Centre now pins it, so a page that shrinks the panel
from under the pointer no longer closes it (`shell.md` Control Centre 11).

Unexplained: one right press made while a keyring prompt was up reached
the icon (its container moved there) but showed no menu, and Task Manager
quit a minute later during presses that may have landed on its menu's
Close. Not seen without the prompt.

On the host, 2026-12-07: Battle.net's icon and menu work, as the user
reported, and `ShowSystray` was taken out of its prefix. P20i is done.

## Risks

- Wine's tray rule reads a process's command line: a Wine build that starts
  its desktop process otherwise shows its tray window again.
- A bridge death returns each icon to the root for a moment (the save
  set) before Wine takes it back; Wine's own windows are not drawn, so
  nothing shows, but another XEmbed program's icon would flash.
