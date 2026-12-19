# CLAUDE.md

Isle: a purpose-built, macOS-style desktop for the user's own Arch Linux
(CachyOS) machine, used mostly for gaming and coding. It is its own Smithay
compositor with the shell drawn in Freya, and it is the host's daily
desktop. Isle v1 (Hyprland and Quickshell) is at the `v1` tag.

## Working here

- Read `docs/ARCHITECTURE.md` for how Isle is put together, `docs/design/`
  for what each area does, `docs/DESIGN.md` for how things look and
  `docs/DECISIONS.md` for why. Keep them current in the change that makes
  them stale.
- The program's working state is `docs/work/rust-desktop/`: `state.md`
  first, `roadmap.md` for the build packets, `brainstorm.md` for how
  decisions were reached. Evidence is in `docs/research/rust-desktop/`.
- `spikes/` is throwaway code behind a decision; do not build on it.
- Each packet is built on a branch of its own off `main` and merged back
  at its close.
- Stage explicit paths. Never `git add -A`: other work may be in the tree.
- The host runs the installed package. Packaging, installing and walking
  on the host are the user's; editing here changes nothing there.

## Verifying

Verify in the VM, not by reasoning. `dev/` is the maintainer's local
tooling and is git-ignored; never stage it.

- `dev/test-vm.sh` boots the guest with the repo at `/repo`; `dev/guest.sh`
  runs a command in it; `dev/test-vm.sh shot` writes `vm.png`.
- A release build is installed in the guest with
  `sudo install -m755 /repo/target/release/<binary> /usr/bin/` and
  `sudo systemctl restart greetd`; sign in at the greeter.
- `dev/vm-qmp.py` drives input. `click` puts the pointer somewhere and
  presses in one go, which a menu that opened under the old pointer never
  sees: `move` there first, then `click`. In the guest ⌘ is Alt.
- Drive what changed, walk the sheet's checklist and read the user
  journal for panics; a screenshot alone misses broken interaction.
- The compositor's tests run built app binaries: build `isle-files`,
  `isle-thumbnail` and `isle-system-settings` first, and `isle-auth` with
  `test-hooks` for the lock tests. Keychain's tests run `isle-vault-list`:
  `cargo build -p isle-vault --bins` first.

## Comments

Comments say what the code does and how it works, at the point where that is
not obvious from the code. Nothing else.

- **Tight scope.** A comment covers the lines directly under it: a
  non-obvious binding, a workaround and the bug it works around, a unit, a
  contract a caller must honour. One or two lines.
- **No exposition.** No history, no "this used to be", no measurements, no
  round numbers, no critic notes, no argument for why this is right. That
  record lives in `docs/DECISIONS.md`; cite an entry by number if the
  reader needs it: `// alpha on the effect, not the body: B10`.
- **No task notes.** No TODO, FIXME, "Wave 2 removes this", "verify on the
  real machine". Those go in the packet's sheet or the commit message.
- **No file-header essays.** A file starts with at most a one-line
  statement of what it is. The design documents say why it exists.
- **No restating the code.** `// set volume` above `setVolume()` is noise.
- **Uppercase shouting is not emphasis.** Plain sentences.
