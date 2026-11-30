# Menu latency spike

Throwaway, for P20a's 20a.1 (`docs/work/rust-desktop/p20a-windows.md`,
choice 18). Results go in `docs/research/rust-desktop/p20a-menus.md`.

- `probe.patch` and `spike_latency.rs`: the compositor's probe. Apply the
  patch, copy the file to `crates/isle-compositor/src/`, build. With
  `$XDG_RUNTIME_DIR/isle-spike-latency.on` present at a press, presses,
  commits, maps, renders and vblanks within 500 ms of it are appended to
  `$XDG_RUNTIME_DIR/isle-spike-latency.log` on CLOCK_MONOTONIC.
- `menu-latency [overlay|fresh|kept]`: a window that opens a menu on each
  press and closes it on the next; in the window (today's
  `isle_ui::ContextMenu`), in a new window each time, or in a window kept
  open. It logs its own presses to the same file.
- `clicker X Y COUNT GAP_MS`: presses through the compositor's virtual
  pointer at fractions of the screen, holding each 30 ms.
- `bus`: route A's bus leg, a tree served as Isle's apps serve their menu
  bar and fetched as the compositor fetches it.
- `analyze.py MODE LOG`: press to the menu on screen.

```
CARGO_TARGET_DIR=../../target cargo build --release --bins
```

The compositor holds its own handle on the log: truncate it through
`/proc/<pid>/fd`, never delete it, between runs.
