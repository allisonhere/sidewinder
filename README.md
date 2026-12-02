<p align="center"><img src="packaging/icons/256x256/sidewinder.png" alt="Sidewinder logo" width="160"></p>

# Sidewinder

Native lighting control for Razer keyboards on Linux. A Rust daemon owns the
keyboard, a small egui window and a command-line tool talk to it, and the
effects are written once and shared by all three.

> **Status: early.** Two keyboards. The Razer BlackWidow V4 Pro 75% (USB
> `1532:02B3` wired, `02B4` wireless) has run firmware effects, per-key colours,
> underglow and the streamed vertical rainbow on real hardware. The Razer Huntsman
> Elite (`1532:0226`) has run the streamed vertical rainbow; its other effects and
> its edge lighting are not confirmed or not supported yet. The OLED display, a
> direct USB driver and further keyboard models are planned; see [PLAN.md](PLAN.md).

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
| `sidewinder-update` | Release check, download and install |
| `sidewinderd` | The daemon: apply, stream, recover, profiles |
| `sidewinderctl` | Command-line client |
| `sidewinder-ui` | The window |

Adding a keyboard of a known family means adding a definition file and listing it
in `sidewinder-devices`; adding an effect means adding one Rust type, and the
window builds its controls from the effect's parameter list. The daemon and the
window pick the definition of the keyboard that is plugged in, by USB id, when
they start.

## Requirements

- Linux. Rust 1.95 or newer only to build from source.
- [OpenRGB](https://openrgb.org) with the Razer patches Sidewinder needs: the
  BlackWidow V4 Pro 75% modes, and Reactive and Starlight on the Huntsman Elite.
  Stock OpenRGB lacks them, so those effects fail. Build the patched copy (needs
  Qt 6 and OpenRGB's usual build dependencies):

  ```sh
  scripts/install.sh --openrgb     # clones and builds it to ~/Projects/OpenRGB, then installs Sidewinder
  ```

  or by hand:

  ```sh
  git clone https://github.com/allisonhere/OpenRGB-sidewinder ~/Projects/OpenRGB
  cd ~/Projects/OpenRGB && mkdir -p build && cd build && qmake6 ../OpenRGB.pro && make -j"$(nproc)"
  ```

  Sidewinder finds it at `~/Projects/OpenRGB/build/openrgb`, else it uses
  `openrgb` from your `PATH`. The backend is a thin layer, and a direct USB
  driver is planned to remove this dependency.
- A udev rule that lets your user open the keyboard's `hidraw` device.

## Install

Pick one. Each updates differently.

**Arch / Omarchy package (AUR).** Updated by your package manager (`yay -Syu`).
The PKGBUILDs are in [`packaging/arch/`](packaging/arch/README.md): `sidewinder`
builds the latest release, `sidewinder-git` builds `main`. They depend on the
`openrgb` package.

**Release download.** Needs no Rust. Download `sidewinder-vX.Y.Z-x86_64-linux.tar.gz`
from the [releases page](https://github.com/allisonhere/sidewinder/releases),
unpack it and run `scripts/install.sh`. Releases after that update from the
window (an "Update" chip appears; install it from the Device screen) or with
`sidewinderctl update`.

**From source.** Needs Rust 1.95 or newer:

```sh
scripts/install.sh            # build, install to ~/.local/bin, add the systemd user unit
scripts/install.sh --enable   # also start sidewinderd now and at login
```

Update with `git pull` and `scripts/install.sh` again.

The installer restarts a running `sidewinderd` so it picks up the new program.
That stops a streamed effect, such as Vertical rainbow; the keyboard keeps its
last frame.

The daemon runs OpenRGB from `~/Projects/OpenRGB/build/openrgb` if that file
exists, else `openrgb` from your `PATH` (or pass `--openrgb PATH`). Installing
also adds a launcher, a desktop entry with the Sidewinder icon (from
`packaging/icons/`) and, if you use Omarchy, rows in its menu.

### Updates

The window checks GitHub once a day for a newer release and shows an "Update"
chip. You can turn that off, or check now, in the appearance menu (the gear). Nothing is installed until you
press **Install update**, and an update is only installed over a copy that
`scripts/install.sh` put in `~/.local/bin`: package installs and source builds
only get a notice. Downloads are checked against the release's `SHA256SUMS`.

Publishing a release: set the same version in `Cargo.toml` and push the tag
`vX.Y.Z`; `.github/workflows/release.yml` builds and attaches the files.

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
