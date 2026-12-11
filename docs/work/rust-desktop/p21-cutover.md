# P21 · Cut-over

Planned 2026-12-11. Reviewed by the user the same day: approved as
planned.

The new Isle is already the daily desktop: the host signs in to
`isle-compositor` from the greeter, and nothing of v1 runs. What is left
is the repository and the host's leftovers. `main` still holds v1 (its
tip is 2026-10-02, `ae7fd27f`, the merge base, with no commit since), the
branch still carries v1's tree beside the new one, and `CLAUDE.md`, the
README, ARCHITECTURE's Repository and the roadmap's M2 still say v1 is the
daily desktop until the new one replaces it.

P21 removes v1 from the tree, rewrites what says otherwise, tags v1 so its
record stays reachable, and moves `main` to this branch. The roadmap had
P14c (the switch) before it; the switch happened without it, so what is
left of P14c becomes an ordinary packet after cut-over.

What P21 must get right: nothing the new Isle builds, packages or runs
leaves with v1's tree; every citation of v1's record ("v1 D55", "its docs
are on `main`") still leads somewhere; and nothing leaves this machine
without the user's word.

## What it answers to

- Decisions: B16 (built on a branch beside v1, its tree removed at
  parity), B27 (settings, with the one-time import of v1's preferences),
  B140 (the greeter is the compositor's).
- Intent: roadmap M2 and P21; `platform.md` on install and the session.

## Choices this plan makes

### What goes

1. **v1's tree is removed whole:** `shell/`, `hypr/`, `plugins/`,
   `native/`, `theme/`, `greeter/` (v1's Quickshell greeter; the new one
   is the compositor's greeter mode, B140), `system/` (its portal and udev
   rule, which `data/portal` and `data/udev` replace), `systemd/`
   (`xremap.service`, which B21's Cmd translation replaces),
   `packages/shell.txt` and `hyprpm.toml`. Nothing under `crates/`,
   `data/`, `pkg/` or the kept tools refers to them (checked: the only
   hits are path comments in the tools themselves).
2. **v1's tools go:** `install.sh`, `install-greeter.sh`, `bootstrap.sh`,
   `update.py`, `isle-root.py`, `tidy.sh`, `keycheck.py` (measures
   xremap's output) and `vendor-icons.sh` (Lucide into `shell/`).
   **Kept:** `package.sh` and `isle-tty.sh`, the new Isle's, and
   `fingerprint.sh`, which installs fprintd and enrols a finger and knows
   nothing of either shell.
3. **`.gitignore` loses v1's lines:** `hypr/generated`,
   `theme/__pycache__`, `native/*/build`, `plugins/*`, `shell/userwidgets`
   and the `*.bak-*` backups `install.sh` made.
4. **`spikes/` stays.** It is the new program's evidence behind its
   decisions, not v1.
5. **Code that knows Hyprland stays.** The greeter lists any installed
   session, Hyprland's included, and `isle setup` moves a Hyprland
   `portals.conf` aside; both serve a machine that has Hyprland installed,
   and the tests that use it as an example are fixtures.

### v1's record

6. **`main`'s tip is tagged `v1`** before it moves, an annotated tag
   saying what it is. v1's decisions (D1–D91), its docs (`AUDIT.md`,
   `STACK.md`, `WIDGETS.md`, `docs/canvas`, `docs/screenshots`) and its
   code stay readable there. Citations keep their form, "v1 D55"; the
   sentences that say "on `main`" say "at the `v1` tag" (`DECISIONS.md`'s
   header, `DESIGN.md`, ARCHITECTURE's Repository). Rejected: copying v1's
   decisions into this branch, which would put 91 entries of a dead design
   beside the live record.

### What is rewritten

7. **`CLAUDE.md`** is about the new Isle only: what it is, where the docs
   and the program's state are, the VM workflow as it now runs (the
   guest's greetd, `dev/guest.sh`, `dev/vm-qmp.py`, the shot), staging by
   path, and the comment rules. v1's notes (the `~/.local/share/isle`
   copy, `pkill -x qs`, the `qml` check, the Wave 0 narrative comments in
   `shell/`) go with v1.
8. **README** says what Isle is and that it runs, with the package and
   `isle setup` as the install, and links the docs; the "nothing of it runs
   yet" and the v1 paragraph go.
9. **ARCHITECTURE's Repository** drops "beside Isle v1"; the roadmap's M2
   is marked reached on the day the host first ran Isle daily, which
   `state.md`'s history dates, and P21 done.
10. **P14c moves after cut-over,** trimmed. The v1 import (B27) is
    dropped: the user has lived on the new Isle for weeks, so there is
    nothing left to carry over and an import now would overwrite choices
    made since. B27 is revised to say so, and the `import` state domain
    is removed. What stays in P14c: theming installed apps from tokens,
    the keyring and fingerprint PAM lines and autologin in `isle setup`,
    a second GPU's connectors. v1's units go to the host checklist (13),
    not to code.

### The branches

11. **`main` is fast-forwarded to this branch,** locally, once the removal
    is committed. `main` has no commit of its own since the merge base, so
    no merge commit and no conflict. Pushing `main` and the `v1` tag is the
    user's word, at the close.
12. **Work after cut-over** goes on a branch per packet off `main`, merged
    back at the packet's close, as `feature/rust-desktop` was for the
    program. `feature/rust-desktop` is deleted locally once `main` is
    pushed; its remote copy and the v1-era remote branches
    (`claude/hyprland-quickshell-design-review-*`, `shots/slice-4*`) are
    deleted only at the user's word. Rejected: committing straight to
    `main`, which loses the packet's review point.

### The host

13. **The host's leftovers are the user's,** as a checklist in the close,
    not code: `xremap.service` and `isle-dev-sync.service` disabled and
    removed (with `~/.local/bin/isle-dev-sync`); `~/.local/share/isle`,
    `~/.config/quickshell` and `~/.config/hypr` removed; the packages
    `quickshell`, `hyprsunset` and `xremap-hypr-bin` removed. Hyprland
    itself is the user's call: kept, it is a fallback session at the
    greeter; removed, the greeter lists Isle alone.

### Proof

14. After the removal: `cargo build --workspace --release`, the workspace's
    tests (the compositor's with the app binaries built first, and
    `isle-auth` with test-hooks), `makepkg --printsrcinfo` on the
    PKGBUILD, and `git grep` for each removed path finding only history
    (`docs/research`, `docs/work`, DECISIONS' "v1" citations). The VM boots
    from this checkout and signs in, which no removed path should touch.

## Phases

### 21.0 · The tag and the record

The `v1` tag on `main`'s tip. `DECISIONS.md`, `DESIGN.md` and ARCHITECTURE
point at it; B27 revised (choice 10).

### 21.1 · The removal

The folders and tools of choices 1–3 removed in one commit; the import
domain removed with B27's revision.

### 21.2 · The rewrite

`CLAUDE.md`, README, ARCHITECTURE's Repository, the roadmap (M2 reached,
P14c moved and trimmed, P21 done), `state.md` and `progress.md`.

### 21.3 · Proof

Choice 14's builds, tests and greps; a VM boot and sign-in.

### 21.4 · The move and close

`main` fast-forwarded locally. With the user's word: `main` and `v1`
pushed, `feature/rust-desktop` deleted here and, at their word, on GitHub
with the v1-era remote branches. The host checklist (choice 13) handed
over. The outcome.

## Not in P21

- The rest of P14c (choice 10), and every open packet (P20c, P20d, P20e,
  P20g), which carry on from `main`.
- Rewriting history or squashing the program's 600-odd commits.
- Removing Hyprland from the host (choice 13 leaves it to the user).

## Done when

`main` is the new Isle with no v1 tree; the docs and `CLAUDE.md` describe
only it and point at the `v1` tag for the old record; the workspace builds
and tests pass from `main`; the user has the host checklist.

## Risks

- **A path only a script knew.** `pkg/arch/PKGBUILD` and `package.sh` are
  read in full before the removal; the proof's `makepkg --printsrcinfo`
  and greps catch a miss before `main` moves.
- **Memories and habits built on v1** (the `qs` restart, the dev sync).
  The close prunes the agent's own notes that describe v1.

## Findings

Built 2026-12-11 in phases 21.0–21.3.

1. **`tools/pkexec-as-sudo/`** was v1's too, a `sudo` shim for hyprpm
   (v1 D79) the survey missed; removed with the rest.
2. **The workspace's release build fails on `isle-record`** against the
   host's ffmpeg 9.1 headers (bindgen: `CUarray` unknown in
   `hwcontext_cuda.h`). It fails the same before P21 and touches nothing
   removed; the proof builds and tests with `--exclude isle-record`. The
   package builds `isle-record` too, so a host package build hits it until
   `ffmpeg-sys-next` or the headers move.
3. **What the removed paths leave** in the live docs is the design
   documents' tables of what v1 had and where it went, which keep v1's
   names on purpose, and the greeter's runtime directory
   `/var/lib/isle/greeter/`.
4. **`B101`'s "Beside v1"** in ARCHITECTURE still holds while Hyprland is
   installed: the greeter lists it and xremap's condition keeps it out of
   Isle. It goes if the user removes Hyprland (choice 13).

## Outcome

Built and closed on 2026-12-11. `main` fast-forwarded to the program's
branch and pushed with the `v1` tag; `feature/rust-desktop` deleted here,
its remote copy and the v1-era remote branches left for the user. No
decision of its own: B16 marked done and B27 revised. The host checklist
(choice 13) went to the user:

- `systemctl --user disable --now xremap.service isle-dev-sync.service`,
  then remove both unit files, `xremap.service.d/` and
  `~/.local/bin/isle-dev-sync`.
- Remove `~/.local/share/isle`, `~/.config/quickshell` and
  `~/.config/hypr`.
- `sudo pacman -Rns quickshell hyprsunset xremap-hypr-bin`; Hyprland
  itself only if no fallback session is wanted.

Differences from the plan: `tools/pkexec-as-sudo/` went too (Finding 1);
the proof excluded `isle-record`, which the host's ffmpeg headers break
before and after (Finding 2).
