# Sidewinder design spec (phase 2, first pass)

What is built: the app shell and all five screens (Lighting, Keyboard matrix,
Lightbar, Profiles, Device), on mock data. Nothing is sent to a keyboard. Source of truth for every value below is
`crates/sidewinder-ui/src/theme/` and `widgets/`; this file explains the intent.

Review images: `cargo test -p sidewinder-ui --test render -- --ignored --nocapture`
writes PNGs to `/tmp/sidewinder-review/` (dark, light, minimum size, tiled size,
150% zoom, hover, focus, popup, custom accent).

## Principles

1. The keyboard is the hero. It is drawn from the device definition, to scale.
2. The preview shows what the keyboard will do, including brightness.
3. Limits are visible before they are hit (the brightness floor is hatched).
4. One primary action per screen: **Apply to keyboard**.
5. State is never colour alone: selection adds a check or ring, status adds text.

## Layout

| Region | Content |
|---|---|
| Navigation rail (208 pt, 148 pt below 860 pt window width) | App name and five screens; the logo, 112 pt and centred, sits at the bottom |
| Top bar | Device name, transport chip; on the right the connection chip, then the Appearance gear (rightmost, muted at rest) |
| Content | Screen title, then columns (below) |
| Action bar | Status text left; Revert (secondary) and Apply (primary) right |

**No scrolling at common desktop sizes.** The Lighting screen fits without a
scrollbar at 1280x720, 1366x768, 1280x800, 1440x900, 1280x1024 and 1920x1080,
for every effect (the tallest inspector is Starlight: two colours plus speed).
A test enforces this. Scrolling is only a fallback for windows smaller than that.

Lighting, content width >= 900 pt: left column = keyboard preview + effect grid;
right column (340 pt) = inspector. Below 900 pt the preview goes on top and
effects/inspector share a row (>= 640 pt) or stack.

Two densities, chosen by the height left below the bars:

- Compact (under 800 pt): effect cards are 64 pt (name and colour strip),
  tighter gaps. This is what makes 1280x720 fit.
- Roomy (800 pt and up, i.e. windows about 915 pt tall or more): cards are 96 pt
  and show their description, gaps grow, the keyboard may be a little larger.

Content is capped at 1240 pt wide and centred. At 1280x1024 the page ends about
a quarter of the way above the action bar; the space is left empty on purpose
rather than stretched.

A tiling window manager can hand the app less than its 960x640 minimum (it gave
629 pt wide on this machine). The layout must still work: the rail narrows, bars
truncate instead of overlapping, key legends shrink or drop. Below ~700 pt wide
some narrow keys lose their legend (the tooltip still names them).

## Tokens

- Spacing, 4 pt grid: 4, 8, 12, 16, 24, 32.
- Radii: 6 (controls), 10 (cards).
- Type: Inter Regular and SemiBold. Four sizes, ratio about 1.125: 12 caption,
  14 body and controls, 16 subtitle, 20 title.
- Motion: 0.12 s, only on state changes. Nothing animates while idle, and the
  window repaints only on input or for the 4 s "Applied" flash.

## Colour

All colours are generated in OKLCH from three inputs: background, foreground,
accent. Sources, in order: the Omarchy theme
(`~/.local/state/omarchy/current/theme/colors.toml`, re-read when the window
regains focus), or the built-in dark/light theme. A custom accent always wins.

Roles: `bg` (canvas), `surface` (rail and bars), `raised` (cards, inputs),
`hover`, `pressed`, `border` (quiet), `border_strong` (>= 3:1, for controls),
`text` (>= 7:1), `text_muted` (>= 4.5:1), `text_disabled`, status colours
(>= 4.5:1).

The accent has two roles because they have different contrast jobs:

- `accent` is a **fill** carrying `on_accent` text (>= 4.5:1 in rest, hover and
  pressed). A pale accent such as yellow stays a pale fill with dark text.
- `accent_fg` is the same hue as a **mark** on a surface (slider fill, selection
  outline, focus ring, links), pushed to >= 3:1.

These targets are enforced by tests over real Omarchy themes, six accent
presets, and awkward cases (pure black, pure white with yellow, a dim
foreground, a foreground on the wrong side of the theme).

## Components and states

| Component | States drawn | Accessible as |
|---|---|---|
| Primary button | rest, hover, pressed, disabled, focus | button |
| Navigation row | rest, hover, pressed, current (tint + left bar + bold), focus | selectable |
| Effect card | rest, hover, pressed, selected (outline + check), focus | radio button |
| Slider | rest, hover, dragging, focus; hatched unavailable zone and tick | slider with value |
| Segmented control | rest, hover, selected (raised + outline + bold), focus | radio buttons |
| Colour field | preset swatches (ring when chosen), hex input with inline error | radio buttons, text input |
| Keyboard preview | per-key tooltip with the key name; hover outline | described as a whole |

Slider keyboard use: arrows +-1, Shift+arrows and Page keys +-10, Home/End to the
ends of the allowed range.

## Wording

Sentence case. A button names its action ("Apply to keyboard", "Revert"). Errors
say what is wrong where the user is looking ("Use six hex digits, like #00aaff").
Status line: "Changes not applied yet" / "Applied" / "Matches the last applied
settings".

## Decisions made without you (please overrule)

1. Only effects that work today are listed. The old app also showed Ripple, Fire,
   Wheel, Audio Meter and Ambient as "prototype"; they are gone until they work.
2. "Direct / Custom Matrix" became **Custom keys**, which points to the Matrix tab.
3. Firmware vs software is a small tag in the inspector header (tooltip explains), not a badge on each card.
4. Apply is always enabled (resending the same settings is useful after the
   keyboard restarts); Revert is disabled when nothing is pending.
5. Key widths are standard ANSI units, not measured (`layout_status = provisional`).

## Open for your critique

- Is the dark key fill with a halo the right look for a lit key, or should lit
  keys be flatter?
- Do the swatch presets plus a hex field suffice, or do you want a full picker
  (an OKLCH plane) in an inspector popover?
- Navigation as a text-only rail, or icons plus labels? (Still text only; the logo and the Appearance gear are the only pictures.)
- At 1280x1024 the lower quarter of the page is empty. Leave it, or fill it (a larger keyboard, or a summary strip)?
- Which effects need a richer control than a colour and two sliders?

## The other screens

All fit without scrolling at the six sizes (a test per screen) and have an
ignored render test that writes review PNGs (`matrix_render`, `lightbar_render`,
`profiles_render`, `device_render`).

- **Keyboard matrix.** The keyboard is the editing surface: click or drag to
  paint, right-click erases, arrows plus Space paint from the keyboard, Pick takes
  a key's colour, Undo/Redo (Ctrl+Z, Ctrl+Shift+Z) with one step per stroke. A
  fast drag is interpolated so no key between two frames is skipped. Unpainted
  keys use a base colour, so leaving keys alone never makes the board dark. A
  banner explains that painted keys are only sent with Custom keys and offers it.
- **Lightbar.** Two schematic strips of nine segments (placement is unknown, so
  they are numbered, not positioned). Click, Shift+click or drag selects; arrows,
  Home/End, Space, Ctrl+A, Esc work. A segment that follows the effect is hatched
  and says "Effect"; selection is an outline plus a check. Mirror to the other
  side. Black is refused with an inline message.
- **Profiles.** Saved profiles with a live preview. "Use profile" loads and
  applies in one action (like the Omarchy quick-apply menu); it is the only
  primary button. Rename in place, duplicate, delete behind a confirmation, update
  from the current settings with a short Undo. The last profile cannot be deleted.
  Stored brightness is never below 35 and primary colours are never black.
- **Device.** Facts from the device definition (USB ids, matrix, counts, effects,
  speed ranges with a Provisional tag), a clearly mocked connection card, and the
  safety rules with the reason for each. "Copy details" puts a plain-text summary
  on the clipboard.

More decisions made without you:

6. Matrix: unpainted keys use a base colour instead of "off".
7. Profiles: "Use profile" applies immediately; the profile the service last
   applied, with nothing applied since, is "Active".
8. Lightbar: "Sync with keyboard" from the old app became "Use effect colour" for
   the selection plus "Sync all with keyboard" (clear every custom colour). Say if
   you meant something else.
9. Device: key count is derived (81), not the 84 I quoted earlier.

More for your critique:

- Matrix: painted keys are told apart from base keys only by colour; add a small
  mark on painted keys?
- Lightbar: LEDs are numbered 1-9 (the vendor's 0-8).
- Profiles: no key is "Active" until one is used.

## Engine-driven UI

The preview and the effect controls come from `sidewinder-engine`, not from UI
code:

- **Preview.** Every keyboard drawing (Lighting, Profiles) is the engine's frame
  for the document at the current time, with painted keys and custom underglow
  laid over by the same `compose()` the daemon will use.
- **Motion.** Animated effects redraw at about 30 frames a second only while
  they are on screen; a still effect (Static, Custom keys) lets the window idle.
  The Appearance menu (the gear in the top bar) has "Animate previews"; off shows one still frame and nothing
  repaints on its own. Reactive and Starlight cannot know your key presses or the
  firmware's randomness, so the preview simulates them with a fixed pattern.
- **Controls.** The inspector builds one control per `ParamSpec` of the chosen
  effect: a colour gets swatches plus hex, a slider gets a labelled slider, a
  choice gets a segmented control. A new effect with new parameters needs no UI
  code. Effects that share a parameter id (such as `colour`) share its value, so
  switching effect keeps your colour. Custom keys uses the same `colour` as its
  base colour.
- **Safety.** The brightness floor and the no-black rule live in the engine
  (`check`, `sanitize`). The UI refuses a black colour where it is typed;
  profiles run through `sanitize` when stored.

## The keyboard service

The window never talks to the keyboard. It asks `sidewinderd` over a socket,
on a worker thread, so a slow keyboard never freezes the window.

- **Top bar.** One chip says what the app knows: "Connected", "Keyboard not
  found" (the service runs, the keyboard is not on USB) or "Service not
  running" (hover for the command). Nothing shows while the first answer is
  pending. The Device screen repeats it in words.
- **Apply.** The button is disabled while an apply is in flight; the bar says
  "Applying\u2026", then "Applied to the keyboard", or "Not applied:" followed by
  the service's own sentence in the error colour. The draft keeps its changes
  after a failure, and Apply can be tried again.
- **Start state.** The first time the service reports what the keyboard shows
  (for example after `sidewinderctl apply ...`), the window starts from it,
  unless you have already changed something. Painted keys and underglow are not
  known to the service's status, so they start empty.
- **Profiles.** The service owns the profiles, so the window, `sidewinderctl`
  and the Omarchy quick-apply menu share one list. The window reads it when the
  service first answers and again after every save, delete or "Use profile".
  "Use profile" asks the service to apply that profile, and "Active" is the
  service's own marker: any other apply clears it. A refused change (the
  profile file is damaged, a name is taken) shows the service's sentence in the
  Profiles title row and the list is read again to match. Without the service
  the Profiles screen shows how to start it instead of a list.
- **Polling.** The window asks for status every 3 seconds, which is also what
  wakes an otherwise idle window.

## What the window remembers

`~/.config/sidewinder/ui.json` holds the theme source and mode, the accent (and
the custom accent colour), "Animate previews", and the draft you were editing,
including painted keys and custom underglow. It is written about 0.4 seconds
after a change, so a drag writes once, and is read at the next start.

- The draft is not what the keyboard shows. When the service first reports the
  keyboard's settings, a restored draft that matches them counts as applied; one
  that differs stays "Changes not applied yet".
- A value in the file passes the same safety rules as everything else: a
  brightness below 35% or a black colour is made safe on reading.
- A file that cannot be read is copied to `ui.json.corrupt` and ignored.
- The window looks at the Omarchy theme every 1.5 seconds and switches when it
  changes, focused or not.

## Not built yet

A full icon set (only the logo and the Appearance gear exist); the lit-key halo
and the other open questions above; a second keyboard model; the OLED.
