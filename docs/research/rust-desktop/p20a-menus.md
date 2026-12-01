# P20a menus: press to the menu on screen

Run 2026-11-29 for 20a.1 (`docs/work/rust-desktop/p20a-windows.md`, choices
14 and 18). Code and method: `spikes/menu-latency/`. A probe in the
compositor logs presses, commits, renders and vblanks on CLOCK_MONOTONIC;
the spike app logs its presses on the same clock. "On screen" is the vblank
after the first render that starts after the menu's frame is committed.
Software Freya in every case.

## The VM

The test guest, release compositor, one virtual output at 75 Hz (13.3 ms
a frame). 21 opens each, through the virtual pointer.

| Way | App sees press | Menu frame committed | On screen p50 | p90 | max |
|---|---|---|---|---|---|
| In the window (today) | 0.4 | 15.8 | 38.3 | 42.7 | 44.6 |
| B, a new window each time | 0.4 | 15.2 | 34.4 | 38.7 | 41.0 |
| B, one window kept | 0.3 | 1.9 | 22.1 | 27.0 | 28.4 |
| A, drawn by the shell | see below | | about 18 | | |

All times in ms from the press.

- **Today's in-window menu takes two app frames.** `isle_ui::ContextMenu`
  measures its room on the first frame (`room` starts at zero) and draws
  the menu on the second, which waits for the frame callback. Its first
  commit lands 2–5 ms after the press with no menu in it.
- **A new window** is created, configured and drawn in about 15 ms; its
  first buffer maps it. The compositor's opening motion runs on it after
  that, which a menu role would not have, so its first frame here is
  partly drawn.
- **A kept window** redraws in under 2 ms and is on screen a frame later.
- **Route A's legs.** The bus round trip for a 12-item tree, served by
  `isle_menus::export::MenuBar` and read by `isle_menus::dbusmenu::fetch`
  (AboutToShow and GetLayout), is 0.10 ms at the median on the host
  (p95 0.13, GetLayout alone 0.07). The compositor's own menu-bar menus,
  opened by a click, are on screen 17.3 ms at the median after the release
  (p90 22.3, max 25.1); the shell draws a menu's first frame in 3.1 ms
  (max 5.7). Freya's press fires on release, so the menu bar opens on
  release; an `isle_titlebar_v1` request would open the menu as it
  arrives, about 0.5 ms after the press.
- **The compositor's pipeline sets the floor.** Every way waits for the
  next vblank to render and shows the frame at the vblank after; a press
  also starts a pointer redraw at once, so a commit 2 ms later waits a
  whole frame. Everything here is at least a frame and a half.

Against choice 24's bar (no slower than today's menu and within two frames)
at the VM's 75 Hz, two frames being 26.7 ms: route A and a kept window pass;
a new window each time passes the first half only; today's menu fails the
second.

## The host

Not run: the user chose to decide from the VM (2026-11-29). The host's
144 Hz output, where two frames are 13.9 ms, is checked against choice 24
in 20a.8 with the built route.

## The built route (20a.8)

Run 2026-12-01 in the test guest at 75 Hz on the release compositor, with
the spike's probe applied for the run and two more notes: the
`isle_menu_v1.show` request and the menu opened once its tree is read. 21
Files context menus by right-click on a row, each dismissed by a press on
the desktop. "On screen" is the vblank after the first render that starts
after the menu opened.

| Leg | p50 | p90 | max |
|---|---|---|---|
| `show` reaches the compositor | 3.8 | 4.0 | 6.1 |
| Tree read, menu opened | 6.5 | 6.8 | 10.6 |
| Render starts | 10.7 | 15.2 | 16.3 |
| On screen | 24.4 | 29.0 | 34.5 |

All times in ms from the press.

- Against the in-window menu's 38.3 ms (the 20a.1 baseline) it is
  14 ms sooner at the median and sooner at the max: choice 24's first
  half holds.
- Two frames at 75 Hz are 26.7 ms; the median is inside, the p90 and max
  are not. Choice 24's second half is set at 144 Hz on the host and was
  not run here.
- Files takes 3.8 ms from the press to the request, against the menu
  bar's 0.5 ms: its own press handling and the tree export. The bus and
  the read are 2.7 ms in the guest. The rest is the pipeline's frame and
  a half.

## The route

Route A. It is the fastest of the four and meets choice 24's bar in the
VM; it opens no windows and needs no glass of its own, which choice 18
gives it on a tie anyway. Route B's kept window is 4 ms behind and would
need `park`; a new window each time is slower than two frames.

Two things for 20a.2 and 20a.3 come out of the run:

- The compositor's pipeline is most of the time on every route. At
  144 Hz a frame and a half is 10.4 ms, which leaves route A about 3 ms
  for the request, the bus and the shell's first frame.
- The in-window menu's second frame is the measuring pass. The fallback
  kept for other compositors (choice 17) can draw on the first frame from
  a measured size, which halves today's menu.
