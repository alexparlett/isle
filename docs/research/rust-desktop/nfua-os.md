# NFUA OS: what its gaming code does

Read on 2026-12-06 from `github.com/nfuaos/nfua-shell-rs` and
`github.com/nfuaos/nfua-os` (Unlicense), at one squashed commit. Not built or
run; every figure its README gives is its own and unchecked.

## What it is

A Windows-style desktop for a Debian derivative: Start menu, taskbar, Win+X,
Control Panel clones. X11, uncomposited: `nfua-wm` is a reparenting window
manager, each app draws itself with tiny-skia on the processor and puts the
picture through MIT-SHM, and about eighty apps and daemons build into one
multicall binary. Most modules call themselves a port of an earlier Python
version. Its drawing model answers problems Isle's one GPU context does not
have (B7), and its desktop shares nothing with Isle's, so only its gaming
features are noted here.

## Instant replay

`apps/nfua-overlay-rs/src/replay.rs` keeps a rolling buffer with
`gpu-screen-recorder` as a supervised child, stopped and reaped when dropped.

- Frames go from capture to the hardware encoder (NVENC or VAAPI) without a
  readback; there is no processor encoding at all, so without a hardware
  encoder there is no replay.
- Up to a set buffer length it encodes at constant quality; longer buffers
  get a fixed bit rate, so the memory a buffer needs is known before it fills.
- Settings: on, length, frame rate, quality, audio, folder, target. A save
  takes an optional length shorter than the buffer.
- It runs from the gaming overlay; a save is a hotkey, a socket request or a
  command.

## Game Mode tiers

`apps/nfua-gamemode-rs/src/tiers.rs` and `core.rs`.

- Each app has a tier for Game Mode: Freeze, Lower priority, or Leave alone.
  Freeze uses the systemd user unit's cgroup freezer, or SIGSTOP for a
  process outside a unit; Lower sets `CPUWeight=idle` and moves it to low
  cores.
- It can split the processor's cores between the game and everything else,
  and puts each process's own affinity back after.
- Before freezing, it writes what it froze to state and fsyncs it; a missing
  or corrupt state file is recovered at start, so a crash does not leave
  apps frozen.
- Processes it must never touch (init, kernel threads, the session's own,
  the game and its launcher) are a fixed list checked before every act.

## Smaller

- `apps/nfua-taskbar-rs/src/wall.rs`: a window that vanishes while its
  process lives keeps a dimmed taskbar icon with Bring back and Force close;
  Force close checks user, start time and the protected list, sends SIGTERM
  and SIGKILL after a delay.
- `apps/nfua-gamemode-rs/src/mangolog.rs`: compares two MangoHud frame-time
  logs with Welch's t-test and a Holm–Bonferroni adjustment, to say whether
  a change made a difference.
- `crates/nfua-common-rs` config: atomic write, and a `.lastgood` copy loaded
  when the JSON is corrupt.
