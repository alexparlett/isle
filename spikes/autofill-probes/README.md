# AutoFill probes

Throwaway, for P20c's 20c.1 (`docs/work/rust-desktop/p20c-passwords.md`,
choices 8, 9a and 10). Results are the sheet's Findings.

- `compositor-probe.patch`: with `/tmp/isle-probe-ti` present when screens
  come, `text-input-v3` is served all session; each field's purpose is
  logged as `PROBE text-input field`. With `/tmp/isle-probe-commit` present,
  a field that activates is sent `commit_string("Fillé©")` 0.4 s later.
- `gtk3.py`, `gtk4.py`, `qt6.cpp` (`g++ qt6.cpp -o qt6 $(pkg-config
  --cflags --libs Qt6Widgets)`), `electron/` and `form.html` (Chromium):
  an email and a password field that print what they hold.
- `seq.sh` types ab, dead acute and e, compose o c (Right Ctrl, with
  `keyboard.variants intl` and `keyboard.options compose:rctrl`), Tab, x1.
  `run.sh` starts a client in the guest, types it and prints the fields
  and the client's `text-input-v3` requests (`WAYLAND_DEBUG=1`).
- `atspi.py` prints each focused object's role and extents; `walk.py` walks
  an app's tree to see whether that turns its accessibility on.
- `cost/` and `cost.html`: 8000 rows and a textarea; `cost.sh` types 40 keys
  and prints keydown-to-second-frame latency and the app's total PSS.

The scratch paths in the scripts are the run's; change them to rerun.
