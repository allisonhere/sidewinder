<p align="center"><img src="packaging/icons/256x256/sidewinder.png" alt="Sidewinder logo" width="160"></p>

# Sidewinder

Native lighting control for Razer keyboards on Linux. A Rust daemon owns the
keyboard, a small egui window and a command-line tool talk to it, and the
effects are written once and shared by all three.

> **Status: early.** One keyboard so far, the Razer BlackWidow V4 Pro 75%
> (USB `1532:02B3` wired, `02B4` wireless). Firmware effects, per-key colours,
> underglow and the streamed vertical rainbow have run on real hardware. The OLED
> display, a direct USB driver and further keyboard models are planned; see
> [PLAN.md](PLAN.md).

## What it does

- **Lighting:** Static, Breathing, Spectrum cycling, Wave, Reactive, Starlight
  (run by the keyboard's firmware), a vertical rainbow (streamed by the daemon),
  and Custom keys.
- **Keyboard matrix:** paint individual keys; **Lightbar:** colour the 18
  underglow LEDs.
- **Profiles:** saved by the daemon, shared by the window, `sidewinderctl` and a
  quick-apply menu.
- **Look:** dark and light, follows your Omarchy theme, with an accent of your
  choice. The window remembers your draft between runs.

## Safety

A dark keyboard looks like a broken one, so the rules live in the engine and the
daemon, not only in the window:

- Nothing is sent to the keyboard when the app or the daemon starts, or when a
  page opens. Only an explicit apply sends anything.
- Brightness never goes below 35%. "Off" and pure black are never sent, and a
  frame that would leave the board almost dark is skipped.
- If a streamed effect cannot be brought back after a fault, the daemon applies a
  plain static colour instead of leaving the keyboard dark.

## Parts

| Crate | Role |
| --- | --- |
| `sidewinder-core` | Device and colour types, device definition schema |
| `sidewinder-devices` | Built-in device definitions (TOML), USB presence check |
| `sidewinder-engine` | Effects, parameters, composition, safety rules |
| `sidewinder-ipc` | JSON wire format and the daemon's socket protocol |
| `sidewinder-backend` | How commands reach the keyboard (OpenRGB today) |
| `sidewinder-profiles` | Profile storage |
| `sidewinderd` | The daemon: apply, stream, recover, profiles |
| `sidewinderctl` | Command-line client |
| `sidewinder-ui` | The window |

Adding a keyboard of a known family means adding a definition file and listing it
in `sidewinder-devices`; adding an effect means adding one Rust type, and the
window builds its controls from the effect's parameter list. Today the daemon and
the window both use the first built-in definition, so a second keyboard also needs
device selection by the connected USB id (planned, see [PLAN.md](PLAN.md)).

## Requirements

- Linux, Rust 1.95 or newer.
- [OpenRGB](https://openrgb.org) built with support for your keyboard. The
  BlackWidow V4 Pro 75% needed a patched build; the backend is a thin layer, and
  a direct USB driver is planned to remove this dependency.
- A udev rule that lets your user open the keyboard's `hidraw` device.

## Install

```sh
scripts/install.sh            # build, install to ~/.local/bin, add the systemd user unit
scripts/install.sh --enable   # also start sidewinderd now and at login
```

The daemon looks for OpenRGB at `~/Projects/OpenRGB/build/openrgb`; change the
path in `packaging/sidewinderd.service` (or pass `--openrgb`). Installing also
adds a launcher, a desktop entry with the Sidewinder icon (from
`packaging/icons/`) and, if you use Omarchy, rows in its menu.

## Use

```sh
sidewinder                                   # open the window
sidewinderctl status
sidewinderctl profiles
sidewinderctl apply-profile "Night Desk"
sidewinderctl apply static --colour 00aaff --brightness 65
sidewinderctl apply direct --colour 00aaff --key 2,5=ff0000 --underglow left:0=ff0000
```

`sidewinderd --backend dry-run` runs the whole daemon without touching a
keyboard and prints what it would send.

## Develop

```sh
./scripts/check.sh   # cargo fmt --check, clippy -D warnings, cargo test --workspace
```

Tests never touch hardware: they use a recording backend, fake `openrgb`
programs and fake SDK servers. [DESIGN.md](DESIGN.md) explains the interface
decisions; [PLAN.md](PLAN.md) the architecture and what is verified on hardware.

## Licence

GPL-2.0-or-later (see [LICENSE](LICENSE)). The bundled Inter fonts are under the
SIL Open Font License (`crates/sidewinder-ui/assets/fonts/Inter-LICENSE-OFL.txt`).
