# sidewinder — native Rust lighting app

Replacement for `~/Projects/razer-keyboard-ui` (React + Node + patched OpenRGB).
Brand-neutral on purpose: more keyboards and brands are expected later.

Status: phases 0 to 5 are built. The window, daemon and `sidewinderctl` run on
the BlackWidow V4 Pro 75%. Open: retiring the old Node app and its parity pass
(section 9), then phase 8 (more keyboards, plan below). The old app keeps running
until the parity checklist passes.

## 1. Goals

1. A native Wayland window with a UI that holds up to a 40-year UX designer's eye.
2. Same features as today: effects, keyboard matrix painting, lightbar, profiles,
   device info, accent colour. Same safety rules. Same saved profiles.
3. Easy to add **more keyboards** and **more effects** without touching UI code.
4. OLED support is **designed for now, built later** (section 7). Nothing in the
   first releases may make it harder.
5. Drop Node, Chromium and, eventually, OpenRGB.

Non-goals for now: Windows/macOS, firmware, macros, key remapping, a plugin
marketplace.

## 2. Decisions, with the reasons

| Decision | Choice | Why |
|---|---|---|
| GUI toolkit | **egui via `eframe`** (wgpu renderer) | Custom per-key painting is first-class; colour picker, sliders and tabs are built in; fast iteration. Fallback: iced. See the earlier research. |
| Process model | **Daemon + UI**, separate processes | The vertical rainbow is software-driven today (`rainbow-animation.mjs`). It must keep running when the window is closed, and menu/bar shortcuts must work without the UI. |
| Safety enforcement | **In the daemon only** | One place enforces brightness >= 35, no `off`, no black. The UI shows the rules; it cannot bypass them. |
| Device access | **Backend trait, two impls** | Ship the UI on a known-good path first (OpenRGB SDK), then add direct HID behind the same trait. Never port the protocol and the UI in one jump. |
| Effects | **Typed-parameter effect trait** | An effect declares its parameters (colour, range, enum, bool). The UI builds the controls from that. New effect = new Rust type, zero UI code. |
| Devices | **Data files + driver trait** | A device is a data file (IDs, matrix, key geometry, capabilities) plus a protocol driver id. New keyboard of a known family = a data file. |
| IPC | Unix socket, JSON lines, `$XDG_RUNTIME_DIR/sidewinder.sock` | Simple, debuggable with `socat`. A small `sidewinderctl` CLI replaces the `curl` calls in the Omarchy menu script and the Noctalia plugin. |
| Profile store | Same file, add a schema version | `~/.config/razer-keyboard-ui/profiles.json` keeps working; migrate to `~/.config/sidewinder/` on first run, leave the old file untouched. |

### Licence: GPL-2.0-or-later (decided)

OpenRGB's Razer driver and OpenRazer are GPL-2.0, so porting from them makes the
Rust driver a derived work. The whole workspace is GPL-2.0-or-later (`LICENSE` is
the GPL v2 text; each crate sets `license = "GPL-2.0-or-later"` and each source
file carries an SPDX header). `razer-oled` stays `MIT OR Apache-2.0`; combined
with this workspace the result is GPL.

## 3. Architecture

```mermaid
flowchart LR
  UI[sidewinder-ui egui] -- JSON lines --> D[sidewinderd daemon]
  CLI[sidewinderctl menu / Noctalia] -- JSON lines --> D
  D --> E[sidewinder-engine effects + safety]
  E --> B{Backend trait}
  B --> O[OpenRGB SDK backend phase 1-3]
  B --> H[Razer HID backend phase 4+]
  H --> T[razer-hid transport]
  T -.later.-> OL[razer-oled display]
```

Workspace crates (`~/Projects/sidewinder/crates/`):

| Crate | Contents | Depends on |
|---|---|---|
| `sidewinder-core` | Types: `Device`, `Capabilities`, `LedMap`, `Frame`, `Color`, `Profile`, `EffectParam`. No I/O. | none |
| `sidewinder-devices` | Device definition files (TOML) and the loader. | core |
| `sidewinder-engine` | Effect trait, built-in effects, tick loop, safety clamps. Pure functions of `(params, time) -> Frame`, so the UI can run the same code for an exact live preview. | core |
| `sidewinder-backend` | `Backend` trait + OpenRGB SDK client (port of `openrgb-sdk-client.mjs`). | core |
| `razer-hid` | 90-byte Chroma report, hidraw transport, extended-matrix builders. Extracted from `razer-oled/src/protocol.rs` and `device.rs`; later `razer-oled` depends on it. | none |
| `sidewinderd` | Daemon: owns the device, runs the engine, serves the socket, re-enumeration watch (port of `reenumeration-watch.mjs`). | all above |
| `sidewinderctl` | CLI: `apply-profile <name>`, `status`, `list`. | core |
| `sidewinder-ui` | egui app. Talks to the daemon only. | core, engine (preview) |

## 4. Device model (more keyboards later)

A device definition is data. The real file is
`crates/sidewinder-devices/data/razer-blackwidow-v4-pro-75.toml`; its shape:

```toml
id = "razer-blackwidow-v4-pro-75"
driver = "razer-extended-matrix"
layout_status = "provisional"                 # widths not yet measured
usb = [ { vid = 0x1532, pid = 0x02B3, transport = "wired" }, ... ]
hw_effects = ["static", "breathing", "spectrum", "wave", "reactive", "starlight"]
displays = [ { id = "oled", width = 232, height = 64, bpp = 4 } ]   # used in phase 7
underglow = [ { side = "left", index = 0, row = 0, col = 0, openrgb = "Left Underglow 0" }, ... ]

[matrix]            # includes gap cells
rows = 6
cols = 18
[speed.wave]        # raw bytes, lower = faster
fastest = 0x10
slowest = 0xF0
provisional = true

[[rows]]            # row index = matrix row; keys run left to right
keys = [ { label = "Esc", col = 1, w = 1, openrgb = "Key: Escape" }, ... ]
```

Rules carried over from `HANDOFF.md` (they cost real debugging time):

- The wire-protocol LED array **includes gap cells**; the CLI's printed list does
  not. `DeviceDef::led_table()` builds the array from the definition, and a test
  checks it cell-for-cell against a dump read from the real keyboard.
- Wave speed range is still a placeholder pending hardware-edge tests.

Correction found in phase 1: the electrical matrix and the physical layout
agree. Delete, Page Up, Page Down and Insert are one right-hand column in rows
1-4 (the real matrix puts them there, and a standard 75% board has them there).
The old React UI drew them one row higher, so `led-layout.mjs`'s "visual vs
electrical" correction was compensating for a wrong drawing. The new definition
needs no such correction. Key widths are standard ANSI units and **provisional**:
rows 1-5 sum to exactly 16u, but nothing is measured against the board yet.
Underglow cells are real; their physical placement is unknown, so UIs draw them
as a schematic strip.

Sources for further Razer keyboards: OpenRGB `RazerDevices.cpp` (224 PIDs in
`RazerDevices.h`; V4 family already listed: V4, V4 Pro, V4 X, V4 75%, V4 TKL,
V4 Low-profile TKL, wired and wireless). Other brands plug in by adding a driver
crate that implements `Backend`/`Driver` and a data file.

## 5. Effects

Today's catalog (`src/App.tsx`): static, breathing, spectrum, wave, reactive,
starlight, rainbow-vertical, direct (all working); ripple, fire, wheel, audio,
ambient (prototype only, not backed by hardware).

```rust
trait Effect {
    fn id(&self) -> &'static str;
    fn params(&self) -> &[ParamSpec];            // colour | f32 range+unit | enum | bool
    fn kind(&self) -> Kind;                      // Hardware | Software
    fn render(&self, p: &Params, t: Duration, leds: &LedMap) -> Frame;
}
```

- **Hardware** effects are sent as one firmware command; the engine only validates.
- **Software** effects run in the daemon at ~70 ms ticks (today's rainbow cadence),
  mapped through `LedMap`. The UI runs the *same* `render` for preview, so what you
  see is what the keyboard does.
- The safety clamp sits after `render` (floor 35, no black frame, no `off`).
- Later, user effects via a script or WASM host. The `render` signature is chosen
  so that is possible. Not in scope for v1.

## 6. UI design

You are the design authority. I propose; you critique. Work happens in this order:
**spec -> static mock screens in egui (no device) -> your review -> wiring.**

### 6.1 Principles

1. **Direct manipulation.** Click, drag-select and paint keys on the keyboard
   itself. The keyboard is the hero, never a form.
2. **What you see is what it does.** Live preview from the shared engine; the
   on-screen keyboard and the real one match.
3. **Safe by construction.** The brightness floor is drawn on the slider as a
   non-draggable zone with a one-line reason, not a surprise error toast.
4. **Honest state.** Every control shows applied / pending / failed. No
   "staging" language (your earlier preference stays: single Apply action).
5. **Calm.** One accent, restrained motion, no gradients on the Lightbar page
   (carried over), nothing animating while idle.

### 6.2 Spec to produce before any code

- **Design tokens:** 4/8 px grid, type scale (one family, 4 sizes), radii,
  elevation, palette generated in OKLCH so tints and states stay perceptually even.
- **Appearance (decided):**
  - *Theme source:* **Omarchy** (default) or **Manual** (Dark / Light).
  - *Omarchy source (verified on this machine):*
    `~/.local/state/omarchy/current/theme/colors.toml` holds `accent`, `selection`,
    `background`, `foreground` and `color0`..`color15`. A light theme adds
    `mode = "light"`; no `mode` means dark. Reload when
    `~/.local/state/omarchy/current/theme.generation` changes.
  - *Accent:* **Theme** (default) or **Custom** (presets + picker). Custom always
    wins over the theme accent and is stored in the sidewinder config.
  - *Guardrails:* every generated palette is checked for WCAG AA; if a theme's
    accent fails contrast on its own background, nudge its lightness and show
    the original value in the picker. No Omarchy files -> built-in dark.
  - Idea, not in scope: Omarchy themes also ship `theme/keyboard.rgb` (one hex
    colour). A "follow Omarchy theme" lighting profile could use it later.
- **Component states:** default, hover, pressed, focus-visible, disabled, error,
  for every control. Visible keyboard focus ring.
- **Screens and the empty/error/loading versions of each:** Lighting (effects +
  inspector), Keyboard Matrix, Lightbar, Profiles, Device, OLED (hidden for now).
  Device disconnected, daemon not running, hidraw permission denied.
- **Keyboard behaviour:** full keyboard navigation, shortcuts (apply, undo/redo,
  select all, eyedropper), tooltips that state the shortcut.
- **Accessibility:** WCAG AA contrast on the generated palette, AccessKit enabled,
  reduced-motion respected, scale 100-200% on HiDPI.
- **Undo/redo** for matrix painting and profile edits.

### 6.3 Tooling

- `egui_kittest` for snapshot tests of each component state.
- Screenshots of the **real window** on Hyprland (`grim`) for your review rounds.
- Optional agent skills (low install counts, so I would read each `SKILL.md`
  before installing, and only on your say-so):
  - `gregorycarnegie/egui-agent-skills@egui` (71 installs)
  - `gregorycarnegie/egui-agent-skills@egui-ui-design` (77)
  - `gregorycarnegie/egui-agent-skills@egui-kittest` (46)
  - `gregorycarnegie/egui-agent-skills@egui-review` (52)
  - Install form: `npx skills add gregorycarnegie/egui-agent-skills@egui -g -y`
  - I found no well-established desktop-native UX skill; the big ones
    (`uxpilot-ai/frontend-design-skill@ui-design`, 188K) target the web.

### 6.4 Known egui costs to design around

- Repaints every frame unless told otherwise: use `request_repaint_after` and
  repaint only on change, so an idle window uses ~0 CPU.
- Accessibility is weaker than web UIs: test with a screen reader early.
- Text rendering and widget polish need custom styling to look "designed".
  Budget real time for the theme, not just widgets.

## 7. OLED (later, designed for now)

Your `~/Projects/razer-oled` stays untouched until you say go. Its worktree is
dirty on purpose (`handoff.md`); I will not reset or reformat it.

What we do now so it is cheap later:

1. `DeviceDef.displays: Vec<DisplaySpec { id, width, height, bpp }>` (done in
   phase 1). The BlackWidow V4 Pro 75% entry is `oled`, `232x64`, 4 bpp. The UI
   shows an OLED tab only if the list is non-empty.
2. A `FrameSource` trait (`render(t) -> Image`) with the planned sources: PC stats,
   clock, image, GIF, now-playing. Rendering is plain Rust image code, no GUI
   dependency (replaces the browser canvas in `renderStatsFrame`).
3. `razer-hid` is extracted from `razer-oled` (report layout, hidraw transport,
   checksum, block sender) so lighting and OLED share one transport.

Later phase: make `razer-oled` a library + CLI, wire `sidewinderd` to it, add the
OLED tab, then move the remaining capture tooling under this workspace's `tools/`.
Interface notes from `docs/handoff.md`: Chroma/OLED feature reports on USB
interface 3; image upload on interface 5, endpoint 7, 64-byte blocks, cmd
`0x12`/`0x13`; selector `0x01` shows the uploaded image.

## 8. Phases

Each phase ends with something you can see. Hardware lighting commands are sent
**only when you ask**, as today (`SAFETY.md`).

| # | Phase | Output | Hardware? |
|---|---|---|---|
| 0 | Licence decision, name, repo, check script (`fmt`, `clippy`, `test`) | Workspace builds, **done** | No |
| 1 | `sidewinder-core` + device definition for the V4 Pro 75% + layout geometry | Loader + 12 tests, layout rendered to SVG, **done** | No (read-only SDK query) |
| 2 | **Design spec + egui mock screens** (static data, fake device) | **Done.** Shell and all five screens, `DESIGN.md`, review renders; the design has been revised from your feedback since (logo, Appearance gear). | No |
| 3 | Engine: port the 8 working effects, safety clamp, shared preview | **Done.** `sidewinder-engine`: 8 effects with typed parameter specs, `compose()` with per-LED overrides, safety rules; the UI preview and inspector now run on it, animated. | No |
| 4 | Backend (OpenRGB SDK) + `sidewinderd` + socket + `sidewinderctl` + profile store | **Done.** 4a: `sidewinder-ipc`, `sidewinder-backend` (OpenRGB CLI for firmware effects, SDK for frames, recording and dry-run backends), `sidewinder-profiles` (versioned store, legacy import), `sidewinderd`, `sidewinderctl`, tested against fakes. 4b (`5fd79ae`): lazy `openrgb --server` supervisor, recovery, re-enumeration watcher. First run on the keyboard confirmed (see "Phase 4a" below); painted keys and underglow frames are not tried on hardware yet. | Only on your ask |
| 5 | UI wired to daemon; parity checklist; Omarchy menu + Noctalia switch to `sidewinderctl` | **Done except retiring the Node app.** Apply and Profiles go through `sidewinderd`; `scripts/install.sh` installs the daemon unit, launcher, quick-apply menu and the Omarchy menu rows. **Open:** disable `razer-keyboard-ui.service` (your call), a parity pass against the old web app. | Only on your ask |
| 6 | `razer-hid` direct backend, effect by effect, each verified by you on the keyboard | OpenRGB becomes optional | Yes, each step agreed |
| 7 | OLED integration (section 7) | OLED tab | Yes |
| 8 | Second device / extra effects (proves extensibility); plan in "Phase 8 plan" below | A second data file works | Needs the hardware |

Phase 2 is deliberately **before** any wiring: you review the design while it is
still cheap to change.

## 9. Parity checklist (must pass before replacing the old app)

- Effects: static, breathing, spectrum, wave (+direction, speed), reactive,
  starlight, direct, vertical rainbow (+speed, gradient span).
- Keyboard matrix painting with primary/secondary colours; lightbar solid colours;
  single Apply that combines keyboard + lightbar only for static/direct.
- Profiles: create, rename, delete, apply, active marker, import of the existing
  `profiles.json`.
- Wired/wireless awareness; device info; accent colour; battery status where known.
- Safety: floor 35, no `off`, no black, **no lighting command on launch, service
  start or page load**; no `/api/rescue-light` equivalent.
- Recovery: re-enumeration/resume watch; a dead or blind backend self-heals and
  never leaves the keyboard dark (retry + fallback shape from `HANDOFF.md`).
- `razer-lighting-menu` and the Noctalia plugin still work (via `sidewinderctl`).
- Service installs with one script, no version-pinned node path problem.

## 10. Risks

| Risk | Mitigation |
|---|---|
| Keyboard goes dark during development | Phases 1-3 touch no hardware. Later phases need your go-ahead per step. Restore payload stays in `SAFETY.md`. |
| Direct HID port diverges from OpenRGB's behaviour | Phase 6 is last among lighting work and runs effect by effect with you watching. OpenRGB stays as fallback. |
| Restarting the backend blanks the keyboard (seen today) | Daemon owns the device for its whole life; UI restarts never touch it. Direct HID removes the OpenRGB re-init. |
| egui looks "tool-ish" | Design tokens + custom theme first (Phase 2); judged by you before wiring. |
| Wayland/Hyprland behaviour unverified | Prototype on this machine in Phase 2 before committing further. |
| Licence tangle | Resolved: GPL-2.0-or-later (section 2). Keep SPDX headers on every file. |
| Scope creep from "more keyboards and effects" | Extensibility is limited to data files + the effect trait in v1; no scripting host yet. |

## 11. Decisions made

Decided (2026-12-01):

1. Licence: **GPL-2.0-or-later** for the whole workspace.
2. Appearance: **dark and light from day one**, following the Omarchy theme by
   default, with a user-selectable accent that overrides the theme accent (6.2).
3. Name: **sidewinder**.
4. Agent skills installed globally (`~/.agents/skills/`): `egui`, `egui-ui-design`,
   `egui-kittest`, `egui-review`, from `gregorycarnegie/egui-agent-skills` at commit
   `82b3295`. They target egui 0.36, whose API differs from what models usually
   write (`App::ui`, `Panel`, `Frame::NONE`), so check `Cargo.lock` against 0.36 at
   the start of phase 2.

egui is pinned to **0.36** (not the newer 0.38) so the installed skills' API tables are accurate; revisit when 0.36 is behind by more than one release.

No open questions.


## Phase 4a: what is checked and what is not

Checked by tests, with no hardware: the wire format and protocol; the argument
list for every firmware effect (same as the Node server's); the OpenRGB SDK
packets byte for byte against a fake server, including refusing a frame whose
cell count differs from the controller's LED count; the daemon's rules (no
lighting at start, safety refusals before anything is sent, one command per
apply, a stream stopped by the next apply, a failed stream reported, profile
changes stored atomically, a damaged profile file left untouched).

First run on the keyboard (`sidewinderctl apply static --colour 00aaff --brightness 65`): the command exited 0, status showed it applied, and you confirmed the keyboard turned solid blue. Not checked until you say so, because each needs the real keyboard:
1. Frames (`direct`, painted keys, underglow, the vertical rainbow) reach the
   board while it is in a firmware mode. **Verified for one `direct` frame:** the
   server started on demand, saw the keyboard, and the board turned orange (you
   called it a light orange). The streamed vertical rainbow also ran from `sidewinderd`
   (about 0.4% CPU) and you confirmed it showed. Painted keys and underglow are
   not tried yet.
2. ~~The SDK parsing of a real controller reply~~ Verified: `status` found the keyboard through the live OpenRGB server.
3. Wave direction is not sent (the Node server never did).

`sidewinderd --backend dry-run` runs the whole daemon with no backend, printing
what it would send. Use it to try `sidewinderctl` or the UI first.

## Review follow-ups

From the daemon review: a profile the loader cannot read is backed up instead of
dropped, the number of profiles is capped, and the watcher restarts a source that
exits. All three were done in `b3a9e0a`.

## Phase 8 plan: more keyboards

Goal: support the popular Razer boards for other users, without a hand-written
layout for every model.

1. **Device selection.** `sidewinderd` (`main.rs`) and the window (`app.rs`) take
   `builtin().first()`. Pick the definition for the connected USB id
   (`find_by_usb` / `is_connected`) and let the window ask the daemon which one it
   chose. Check the Lightbar and Device screens for a board without underglow or
   OLED. Several boards at once needs a picker and can wait.
2. **Generic fallback.** A keyboard OpenRGB knows but we have no definition for is
   drawn as a plain grid from the live LED list. Lighting, effects and profiles
   work; key shapes are approximate and the screen says the layout is unverified.
3. **Generator.** One command builds a draft definition from an OpenRGB SDK dump
   (LED names, matrix) and openrazer's `keyboards.py` (USB ids, matrix size, the
   effect methods each model supports). A person with the board checks it before
   it is committed. Key widths stay `provisional`.
4. **Curated set.** Ship checked definitions for the common families (BlackWidow
   V3/V4, Huntsman V2/V3) as people with the hardware confirm them.

Sources and what each gives: OpenRGB `Controllers/RazerController/RazerDevices.cpp`
(GPL-2.0-or-later; matrix and LED layout as edits to a base layout, no key
widths); openrazer `daemon/openrazer_daemon/hardware/keyboards.py`
(GPL-2.0-or-later; USB ids, matrix size, effect methods, no LED names; its
`DEVICE_IMAGE` URLs belong to Razer and are not used). Keep the SPDX header and
credit the source in any file derived from them. The openrazer kernel driver is
also the reference for the direct HID protocol (phase 6).

Every new board starts unverified; only a keyboard someone has run counts as
supported. Hardware commands are still sent only on request.

## Window assets

`media/images/sidewinder.png` is the source art. `packaging/icons/{256x256,512x512}/`
are the sizes `scripts/install.sh` copies into the hicolor icon theme; the 256 px
copy is also embedded as the window icon and drawn at 112 pt in the navigation
rail. The Appearance control is a painted gear in the top bar.
