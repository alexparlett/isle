# Isle

A purpose-built, macOS-style desktop for my own Arch Linux (CachyOS)
machine, used mostly for gaming and coding.

Isle is its own Wayland compositor on Smithay, with the shell (island,
menu bar, Spotlight, switcher, Control Centre, notifications, lock and
greeter) drawn by the compositor in Freya, and the desktop's apps
(Settings, Files, Monitor, Keychain, Cleaner, Store) as Freya apps.

It ships as a PKGBUILD in `pkg/arch/` built from git (`tools/package.sh`
from a checkout), and `isle setup` prepares the machine for it.

- How it fits together: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- What each area does: [docs/design/](docs/design/)
- How it looks: [docs/DESIGN.md](docs/DESIGN.md)
- Why: [docs/DECISIONS.md](docs/DECISIONS.md)
- Where the work stands: [docs/work/rust-desktop/state.md](docs/work/rust-desktop/state.md)
  and [roadmap.md](docs/work/rust-desktop/roadmap.md)

Isle v1, a shell for Hyprland in Quickshell, is at the `v1` tag.
