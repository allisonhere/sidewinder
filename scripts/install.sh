#!/usr/bin/env bash
# Install sidewinder for the current user.
#
# Two modes, chosen by whether bin/sidewinder-ui sits next to scripts/:
#   release mode  (unpacked release tarball) installs the prebuilt bin/*
#   source mode   (git checkout) runs cargo build and installs target/release/*
#
#   scripts/install.sh            install the programs and the systemd user unit
#   scripts/install.sh --enable   also enable and start sidewinderd
#   scripts/install.sh --openrgb  also build the patched OpenRGB (see below)
#
# --openrgb clones https://github.com/allisonhere/OpenRGB-sidewinder into
# ~/Projects/OpenRGB (if that directory is absent) and builds it with qmake6.
# Stock OpenRGB lacks the Razer patches Sidewinder needs (BlackWidow V4 Pro 75%
# modes; Reactive and Starlight on the Huntsman Elite). sidewinderd runs
# ~/Projects/OpenRGB/build/openrgb in preference to `openrgb` from PATH. An
# existing ~/Projects/OpenRGB is built as it is, never pulled or modified.
#
# Installing changes nothing on the keyboard. Starting sidewinderd does not
# either: it sends lighting only when a client asks.
set -euo pipefail
cd "$(dirname "$0")/.."

enable=0
openrgb=0
for arg in "$@"; do
    case "$arg" in
        --enable) enable=1 ;;
        --openrgb) openrgb=1 ;;
        *) echo "usage: scripts/install.sh [--enable] [--openrgb]" >&2; exit 2 ;;
    esac
done

if (( openrgb )); then
    rgb_dir="$HOME/Projects/OpenRGB"
    command -v qmake6 >/dev/null || { echo "qmake6 not found: install Qt 6 and OpenRGB's build dependencies first" >&2; exit 1; }
    if [[ ! -d "$rgb_dir" ]]; then
        mkdir -p "$(dirname "$rgb_dir")"
        git clone https://github.com/allisonhere/OpenRGB-sidewinder "$rgb_dir"
    fi
    # Refuse a checkout without the Huntsman Elite patch: it would build but fail on apply.
    if ! sed -n '/::SupportsReactive/,/^}/p' "$rgb_dir/Controllers/RazerController/RazerController/RazerController.cpp" \
        | grep -q RAZER_HUNTSMAN_ELITE_PID; then
        echo "$rgb_dir is stock OpenRGB (no Huntsman Elite patch); move it aside and rerun" >&2
        exit 1
    fi
    mkdir -p "$rgb_dir/build"
    (cd "$rgb_dir/build" && qmake6 ../OpenRGB.pro && make -j"$(nproc)")
fi

if [[ -x bin/sidewinder-ui ]]; then
    src=bin
else
    cargo build --release -p sidewinder-ui -p sidewinderd -p sidewinderctl
    src=target/release
fi

bin="$HOME/.local/bin"
unit_dir="$HOME/.config/systemd/user"
mkdir -p "$bin" "$unit_dir"
# Install through a temporary name so a running program is replaced, not overwritten.
for program in sidewinder-ui sidewinderd sidewinderctl; do
    install -m 0755 "$src/$program" "$bin/$program.new"
    mv -f "$bin/$program.new" "$bin/$program"
done
install -m 0644 packaging/sidewinderd.service "$unit_dir/sidewinderd.service"
systemctl --user daemon-reload
# Pick up the new binary if the daemon is running (no-op otherwise). A restart
# stops a streamed effect, but the keyboard keeps its last frame.
systemctl --user try-restart sidewinderd.service 2>/dev/null || true

# Launcher, Omarchy quick-apply menu and desktop entry.
for script in sidewinder sidewinder-lighting-menu; do
    install -m 0755 "packaging/$script" "$bin/$script"
done
mkdir -p "$HOME/.local/share/applications"
install -m 0644 packaging/sidewinder.desktop "$HOME/.local/share/applications/sidewinder.desktop"
for size in 256x256 512x512; do
    icon_dir="$HOME/.local/share/icons/hicolor/$size/apps"
    mkdir -p "$icon_dir"
    install -m 0644 "packaging/icons/$size/sidewinder.png" "$icon_dir/sidewinder.png"
done
gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
python3 packaging/menu-extension.py

if (( enable )); then
    systemctl --user enable --now sidewinderd.service
    echo "sidewinderd is running. Try: sidewinderctl status"
else
    echo "Installed to $bin. To run the daemon now and at login:"
    echo "  systemctl --user enable --now sidewinderd.service"
fi
