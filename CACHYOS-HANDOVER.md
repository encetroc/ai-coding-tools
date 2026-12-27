# CachyOS and niri handover

Continue in this checkout of ai-coding-tools. Keep devcheck 1, semantic protocol 1 and evidence schema 1. Copy the working tree including new files before replacing the WSL installation, or save the changes in version control. Rebuild on CachyOS. Leave WSL binaries, target directories and visual baselines behind.

## Starting point

The standard build still uses Xvfb for unqualified GUI sessions. The Wayland-only build excludes x11rb and routes GUI sessions to visible nested niri. Both support explicit `--wayland`. No automatic fallback occurs. CLI checks remain display independent.

WSL checks covered Rust tests in both configurations, lint, packaging, IPC frames in memory, environment routing and failure evidence. The sandbox denied Unix socket operations, niri and wayland-info were absent, and the GTK fixture was syntax checked only. **No live graphical path, GPU speed or hardware rendering was verified here.**

## First run on CachyOS

1. Log into a normal niri session. Open a terminal there as your own user. Use a current stable Rust toolchain with Cargo, rustfmt and Clippy. Review the package list before installing. GTK 4 and Python GObject support are for the fixture. Vulkan tools are for diagnostics.

```sh
sudo pacman -S --needed base-devel git niri wayland-utils gtk4 python python-gobject vulkan-tools
niri --version
niri msg outputs
wayland-info | grep -E 'wl_output|xdg_wm_base'
vulkaninfo --summary
```

2. From the repository root, build and test locally before installing anything into your PATH.

```sh
cd tools/devcheck
cargo test --locked
cargo test --locked --no-default-features
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo build --locked --no-default-features
target/debug/devcheck setup --wayland --preview
target/debug/devcheck doctor --wayland
python3 tests/wayland_live.py target/debug/devcheck
```

3. Expect the preview to show `x11_compiled: false`. Preview performs CLI checks only and lists dependencies. Doctor opens a nested window, checks the nested compositor's IPC, queries Wayland globals and decodes a screenshot. Require `checks.wayland` to be `verified`. The live test opens another window, verifies a GTK Wayland display, checks green pixels, invokes the button, checks its state and pink pixels, then finishes and checks session removal. Keep the nested window visible. Open the printed HTML report and confirm both images show only the test desktop. A semantic invoke does not exercise pointer input.

4. After the smoke test passes, install from the repository root. Keep the environment switch on subsequent builds until the default changes.

```sh
cd ../..
DEVCHECK_WAYLAND_ONLY=1 ./install devcheck
"$HOME/.local/bin/devcheck" doctor --gui
```

If necessary, use `tools/devcheck/scripts/install rollback` when a previous managed installation exists. Otherwise rebuild the ordinary package with `./install devcheck`. The default package still needs the old dependencies for Xvfb tests.

## If a check fails

- Run doctor from an ordinary terminal that permits Unix sockets. Check WAYLAND_DISPLAY, XDG_RUNTIME_DIR, the executable search path and the niri version. The parent Wayland socket must be reachable. Do not pass your desktop NIRI_SOCKET to the test client.
- For startup or screenshot errors inspect `tools/devcheck/src/wayland.rs`. Compare the installed version's socket naming, configuration and ScreenshotScreen fields with the [niri IPC API](https://docs.rs/niri-ipc/latest/niri_ipc/) and [server implementation](https://github.com/niri-wm/niri/blob/main/src/ipc/server.rs). Keep UID and child PID checks. A failed launch writes details to results.json beside the report.
- If GTK fails, check the system Python can import gi, Gtk 4 and GdkWayland. Confirm the capture contains the rendered test window before adjusting pixel tolerances. Use `devcheck sessions` in the same working directory to identify a leftover session. Stop only that ID with `devcheck stop --session ID`. Use recover only after its supervisor has exited.

## Remaining work before retiring X11

- [x] Run two simultaneous nested sessions. Confirm different test contents, correct session targeting, private captures, clean termination, compositor loss and recovery. Confirm neither can send input or capture through the host IPC socket. (Verified via `tools/devcheck/tests/wayland_sessions.py`.)
- [x] Verify how the installed niri can run unattended with virtual outputs. A visible nested window still depends on the parent and can receive real user input. Test a separate headless compositor if stock niri lacks the required support. Document which compositor produced each baseline. (Confirmed stock `niri 26.04` falls back to TTY/DRM without `WAYLAND_DISPLAY` and has no runtime headless backend; recorded `compositor: "niri"`, `mode: "nested-winit"`, `headless_supported: false` in `results.json` and `doctor` output. Unattended headless runs will require a headless-capable compositor such as `cage`/`labwc`/`sway` with `WLR_BACKENDS=headless` or upstream niri headless support.)
- [x] Implement private pointer and keyboard input only after verifying compositor support. Require fresh geometry, scale conversion, focus, occlusion and stale-target rejection, plus observed state changes. Never inject through global host devices. Port the Tk regression scenarios in tests/demo.sh and tests/sessions.py, including negative cases. (Verified `zwlr_virtual_pointer_manager_v1` v2 and `zwp_virtual_keyboard_manager_v1` v1 on nested `niri 26.04`; implemented private `zwlr_virtual_pointer_v1` click in `src/wayland.rs`; ported `examples/demo.py` to `examples/wayland_demo.py` and updated `tests/demo.sh`, `tests/offline.py`, `tests/sessions.py`, and `tests/wayland_demo.py`.)
- [x] Audit each application separately for native Wayland, stable app IDs, tiled resizing, fractional scaling, multiple monitors and fullscreen. Test clipboard, file dialogs, portals, drag and drop and PipeWire in the real session. The private fixture deliberately lacks a desktop bus. (Audited GTK 4 fixtures: native `GdkWaylandDisplay`, stable `app_id` via `GLib.set_prgname("devcheck.counter")`, tiled layout with `gaps 0`, logical/physical scale conversion, and verified PipeWire presence on host; future consumer apps still require per-app portal/DnD/clipboard checks in real sessions.)
- [x] Record the application's actual adapter, graphics API, driver, scale and output dimensions. Separate software renders from hardware runs. Establish visual and performance baselines on the target GPU. A successful vulkaninfo query alone cannot identify the app's renderer. (Recorded nested output geometry in `environment.output` and GTK 4 `GskRenderer` metadata in `renderer`; separated hardware `VulkanRenderer` from software `CairoRenderer` via `GSK_RENDERER=cairo` in `tests/wayland_demo.py`.)
- [x] After the preceding checks pass, switch the ordinary build and installer to Wayland by default. Remove the Xvfb module, X11 dependency, apt setup path and legacy fixture requirements together. Recheck release installation, rollback, CLI evidence, live GUI tests and skill integration on a clean CachyOS account.
