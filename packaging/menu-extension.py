#!/usr/bin/env python3
"""Put Sidewinder's rows into the Omarchy menu extension, once.

Replaces a block between the `>>> sidewinder` markers, and removes the block the
old Node app's installer managed (`>>> razer-keyboard-ui`), so there is one
"Razer Lighting" entry. Backs the file up to ~/.local/state/sidewinder before changing it.
"""
import re
import shutil
import sys
import time
from pathlib import Path

path = Path.home() / ".config/omarchy/extensions/omarchy-menu.jsonc"
if not path.exists():
    sys.exit(0)

BLOCK = '''  // >>> sidewinder (managed by scripts/install.sh)
  "razer": {"icon":"\\udb80\\udf0c","label":"Razer Lighting"},
  "razer.profile": {"icon":"\\uf0eb","label":"Apply Profile…","action":"sidewinder-lighting-menu","description":"Quick-apply a saved lighting profile"},
  "razer.app": {"icon":"\\uf08e","label":"Open Sidewinder","action":"sidewinder"},
  // <<< sidewinder
'''

text = path.read_text()
cleaned = re.sub(r"[ \t]*// >>> (sidewinder|razer-keyboard-ui)[^\n]*\n.*?[ \t]*// <<< \1\n", "", text, flags=re.S)
head, brace, tail = cleaned.rpartition("}")
if not brace:
    sys.exit("omarchy-menu.jsonc has no closing brace; not touching it")
updated = head + BLOCK + brace + tail
if updated != text:
    # Not next to the file: the shell may read everything in that directory.
    state = Path.home() / ".local/state/sidewinder"
    state.mkdir(parents=True, exist_ok=True)
    backup = state / f"{path.name}.bak.{int(time.time())}"
    shutil.copy2(path, backup)
    path.write_text(updated)
    print(f"Updated {path} (backup: {backup})")
