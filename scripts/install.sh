#!/usr/bin/env bash
# Install sidewinder for the current user.
#
# Two modes, chosen by whether bin/sidewinder-ui sits next to scripts/:
#   release mode  (unpacked release tarball) installs the prebuilt bin/*
#   source mode   (git checkout) runs cargo build and installs target/release/*
#
#   scripts/install.sh            install the programs and the systemd user unit
#   scripts/install.sh --enable   also enable and start sidewinderd
#
# Installing changes nothing on the keyboard. Starting sidewinderd does not
# either: it sends lighting only when a client asks.
set -euo pipefail
cd "$(dirname "$0")/.."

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

if [[ "${1:-}" == "--enable" ]]; then
    systemctl --user enable --now sidewinderd.service
    echo "sidewinderd is running. Try: sidewinderctl status"
else
    echo "Installed to $bin. To run the daemon now and at login:"
    echo "  systemctl --user enable --now sidewinderd.service"
fi
