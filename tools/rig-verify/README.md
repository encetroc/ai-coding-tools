# rig-verify 1.0.0

One executable for local verification on Linux x86-64 (CachyOS / native Wayland with nested niri). CLI major 1, semantic protocol 1 and evidence schema 1 are independent compatibility checks. The CLI works independently. The [agent skills](../../skills/) are optional. Nothing here publishes evidence or accepts a ticket.

## Install from a trusted checkout

For this pre-release, use the reviewed local source. Build with Cargo and a current stable Rust toolchain on Linux x86-64 (CachyOS). The consumer binary uses glibc and libgcc. Only developers need Rust. Fetch locked dependencies once if the cache is cold.

```sh
cd ~/ai-coding-tools/tools/rig-verify
cargo fetch --locked --manifest-path ../Cargo.toml
scripts/release
scripts/install local 1.0.0 dist
export PATH="$HOME/.local/bin:$PATH"
rig-verify --version
rig-verify doctor
rig-verify doctor --preview
```

Expect `rig-verify 1.x.y protocol 1 evidence 1`. Resolve PATH shadowing with `command -v rig-verify`. The installer refuses unmanaged destinations. No public binary, signing key or publication is implied. See [RELEASE.md](RELEASE.md) for verified downloads, upgrade and rollback.

## Native Wayland on CachyOS

GUI sessions use a private nested `niri` compositor (`--desktop`, `--gui`, `--wayland`, and default `rig-verify start`) or an invisible headless `labwc` compositor (`--headless`), each with its own runtime directory and config. Build and install with `./install tools` from the repository root (or `scripts/release` + `scripts/install local 1.0.0 dist` inside `tools/rig-verify`).

Visible nested sessions require an active parent Wayland display (`WAYLAND_DISPLAY`), `niri`, and `wayland-utils` (`wayland-info`). Headless sessions require `labwc` and `wayland-utils` and need no parent display. `rig-verify doctor` runs all checks and prints a checklist with manual `pacman` commands for anything missing (add `--preview` to skip live probes, `--json` for machine-readable output, or `--gui`/`--wayland`/`--headless` to check one backend). The child receives only the private Wayland display and no inherited `DISPLAY`, `XAUTHORITY`, `NIRI_SOCKET`, or `DBUS_SESSION_BUS_ADDRESS`.

Use `rig-verify start --plain -- PROGRAM` for a native application or omit `--plain` for a protocol-enabled one. Plain readiness checks whether nested niri lists a window. Capture records the nested screen. Semantic actions work through protocol 1, and `click` injects private pointer events through `zwlr_virtual_pointer_v1` after verifying fresh geometry, scale, focus, and occlusion. The environment field `display_backend` records `nested-niri` or `none`.

## Try it

Run from this directory. The generator needs only Python 3 and writes generated.txt in the working directory. The Wayland GUI fixture is a Rust `egui` app under `fixtures/egui-demo/` backed by `rig-bridge` (`features = ["desktop-egui"]`) (build it once with `cargo build --locked --manifest-path ../Cargo.toml -p egui-demo`). Use a disposable working tree. Each line launches a new CLI process. The ticket path supplies metadata and need not exist.

```sh
rig-verify doctor
rig-verify run -- python3 examples/generate.py
rig-verify start --app demo --ticket .scratch/demo/issues/01-counter.md --plan examples/plan.json -- ../target/debug/egui-demo
rig-verify inspect --json
rig-verify capture "Initial state"
rig-verify click counter.increment
rig-verify expect counter.value equals 1 --criterion first
rig-verify set counter.step 5
rig-verify invoke counter.increment
rig-verify expect counter.value equals 6 --criterion step
rig-verify capture "After changing the step"
rig-verify note "The updated count is readable at this window size."
rig-verify finish
```

Open captures before supplying observations. Run `bash tests/demo.sh` to include movement, another physical click, text, selection and a custom timeline seek. Finish prints the absolute report path. For an independent Rust protocol peer without a display use

```sh
cargo build --locked --example counter
rig-verify start --cli -- ../target/debug/examples/counter
rig-verify invoke count
rig-verify expect count equals 1
rig-verify finish
```

## Operating contract

* `rig-verify --help` lists operations. Put flags after positional operands and before the program separator. Arguments after -- go directly to the executable. Use UTF-8. Default timeout is 10 seconds, configurable with --timeout 1..3600 on run, start, wait and click. Start times readiness separately from display provisioning. Build the target first.
* `rig-verify run --cwd . --exit 0 --file generated.txt --contains generated.txt verified -- python3 examples/generate.py` checks the exit code and files relative to the child directory. Use fresh output paths to avoid stale files. --gui provides a private display to a one-shot command.
* Start expects the [opt-in semantic protocol](PROTOCOL.md) and a private GUI unless --cli. For unintegrated windows, --plain waits for a mapped top-level window and permits captures and notes. For a plain CLI session add --cli --plain --ready-file PATH and have the child create that file. No terminal emulation. Readiness, exit and screenshot alone establish no product behavior.
* Keep invoking from the same directory. `sessions` lists IDs. Append --session ID to status, actions, finish, stop or recover. Omit only with a single session. Inspect with --scope ID, get ID, click ID, invoke ID, set ID JSON, text ID STRING, select ID JSON or seek ID NUMBER. Wait polls a predicate, expect evaluates immediately. For a string containing digits pass a quoted JSON string, e.g. `rig-verify expect counter.step equals '"5"'`. Use `note "observation"` and `skip "reason"` while active.
* Finish stops the child group, finalizes both outputs and removes private state. Stop records interruption. Default idle expiry is 600 seconds, set --idle SECONDS at start. Early exit, signal, credential loss and timeouts fail the run. After an uncatchable supervisor kill use `rig-verify recover --session ID` to finalize saved events and remove stale state. Recovery refuses a live PID. A lost display or blocked local sockets require a Linux environment permitting Unix sockets and the chosen compositor or X server. Never point at the user's desktop.
* Except help and version, stdout is JSON. Startup returns session, report, metrics and status. Actions return JSON nodes, arrays, values or an error string under error. Exit 0 means the request succeeded, 1 indicates failed run status and 2 indicates a request or usage error. An action failure persists through later successful checks. Read results.json for failed steps, including failed launches. A supervisor can finish automatically before another request. Inspect its previously returned directory.
* Runtime directories are 0700 under /tmp, scoped by UID and workspace device/inode. The app gets disposable HOME, XDG and temp paths. Inherited session bus and display routes are removed. Nested Wayland runs inside a private compositor with Unix peer-credential checks. Session control uses Unix peer credentials. Run only trusted software. Display isolation provides no filesystem, network or code sandbox. Application files in the working directory persist. Keep the executable in the foreground. Detached descendants that deliberately escape process groups are outside lifecycle guarantees.
* Delete only reviewed, completed run directories to discard evidence. Remove managed symlinks and their versioned files under ~/.local/bin if uninstalling. Do not remove other sessions or existing tools.

## Evidence and comparisons

Default output is `.scratch/APP/verification/TICKET-STEM/RUN-ID/`. Defaults are standalone and unticketed. --out DIRECTORY replaces the verification root within this workspace. Use simple ASCII slugs and avoid parent components and symlinks. Each new run has a private directory and its own Git ignore file. Keep earlier attempts. Copy the full directory for regeneration or just report.html for offline viewing. `rig-verify report RUN_DIRECTORY` rebuilds from results.json and assets.

Use --plan examples/plan.json or a similar object with goal, criteria keyed by slug, and manual strings in order. Markdown is never executed or parsed. Associate --criterion SLUG with run, compare or an interactive action. Each required criterion needs a passing assertion or verified click. A note, skip, inspection, action or image alone cannot satisfy it. Record optional unavailable checks with skip. All failures remain visible. Missing required checks keep tickets ready. Only the user's acceptance moves verify to done. A failed manual check reopens the same ticket. Report checkboxes are transient.

[Schema](schemas/results.json) describes the incremental snapshot. For instance a step can be `{"ms":241,"kind":"exit","expected":0,"actual":"exit status: 0","status":"passed","criterion":"generate"}`. Logs are separate, truncated to 64 KiB each at finalization. Structured redaction checks nested credential fields including access_token, refreshToken, client-secret, apiKey and Authorization. Text redaction covers common labelled secrets and bearer tokens. Avoid credentials and private research in commands, fixtures, output and images. Arbitrary secret strings and pixels cannot be reliably scrubbed. The HTML embeds PNGs, local CSS and native controls only. It can be opened via file://.

```sh
rig-verify compare baseline.png candidate.png --region 0,0,320,200 --tolerance 3 --ratio 0.01
rig-verify run --previous .scratch/demo/verification/01-counter/RUN-ID --max-ms 2000 --max-kib 131072 -- python3 examples/generate.py
```

### Visual regression across runs

Capture the same states with unique, stable captions in two passing GUI runs. Use an approved baseline and provide the directories containing results.json, inside the workspace.

```sh
rig-verify compare "$BASE_RUN" "$NEW_RUN" --visual
rig-verify compare "$BASE_RUN" "$NEW_RUN" --visual --ignore '0,0,80,20;100,0,40,20' --tolerance 2 --ratio 0.001
```

Captures match by exact stored caption in any order. Empty capture sets, duplicate or unmatched captions, missing images and size mismatches fail. Each pair must pass independently. Open the new report.html to toggle each pair and inspect its difference image. Exit 1 indicates a failed comparison. Neither input run is modified.

For PNGs and runs, --ignore takes one or more semicolon-separated rectangles in image coordinates. Masked pixels are excluded from both the changed count and denominator. At least one pixel must remain. Masks do not hide content in the original screenshots.

Choose the baseline explicitly. PNG dimensions must match. Region uses physical x,y,width,height. A pixel changes if any RGBA channel difference exceeds tolerance (0–255). The changed fraction must be at most ratio (0–1). Defaults are full image, zero tolerance and zero ratio. The report toggles originals and shows the heatmap. Control pointer hover, fonts, scale and UI state for repeatability.

Elapsed milliseconds include setup, launch and interactive time through finalization request, excluding teardown and report writing. Startup milliseconds cover spawn to readiness for start. --max-ms, --max-startup, --max-cpu and --max-kib set inclusive limits. --previous RUN_DIRECTORY shows previous and current metrics together. Linux /proc samples the direct child around every 10 ms for run, 20 ms while idle in start and around actions. CPU is cumulative user plus system ticks in milliseconds, peak memory is observed VmHWM in KiB. Short-lived processes may have missing or underestimated samples. Missing threshold data fails. No build time is inferred and no frame rates are estimated.

Doctor reports device access and host Vulkan adapters via `vulkaninfo --summary` separately from the app's own renderer declared in `hello`. Treat unknown or software results as unavailable hardware evidence. Zero project tests are a coverage gap even with a working runner.

## Recheck

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --examples
scripts/release
bash tests/bootstrap.sh
bash tests/live.sh
```

Use a dedicated checkout with no active sessions. Bootstrap uses disposable SSH keys and HOME. Live tests require `niri` (and `labwc` for headless), `wayland-utils`, and the built `fixtures/egui-demo` binary. They deliberately generate failures, interrupt owned processes and validate reports offline.
