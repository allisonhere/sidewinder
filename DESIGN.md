# Sidewinder design spec (phase 2, first pass)

What is built: the app shell and the Lighting screen, on mock data. Nothing is
sent to a keyboard. Source of truth for every value below is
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
| Navigation rail (208 pt, 148 pt below 860 pt window width) | App name, five screens, Appearance |
| Top bar | Device name, transport chip, "Design preview" chip |
| Content | Screen title, then columns (below) |
| Action bar | Status text left; Revert (secondary) and Apply (primary) right |

Lighting, content width >= 900 pt: left column = keyboard preview + effect grid;
right column (340 pt) = inspector. Every control is visible without scrolling at
1180x760. Below 900 pt the preview goes on top and effects/inspector share a row
(>= 640 pt) or stack. Content is capped at 1240 pt and centred.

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
3. Firmware vs software is stated in the inspector, not as a badge on each card.
4. Apply is always enabled (resending the same settings is useful after the
   keyboard restarts); Revert is disabled when nothing is pending.
5. Key widths are standard ANSI units, not measured (`layout_status = provisional`).

## Open for your critique

- Is the dark key fill with a halo the right look for a lit key, or should lit
  keys be flatter?
- Do the swatch presets plus a hex field suffice, or do you want a full picker
  (an OKLCH plane) in an inspector popover?
- Navigation as a text-only rail, or icons plus labels? (No icon set chosen yet.)
- Should the inspector scroll with the page or stay pinned?
- Which effects need a richer control than a colour and two sliders?

## Not built yet

Matrix, Lightbar, Profiles and Device screens (empty states only); animation;
the shared effect engine (the preview uses a still-frame stand-in); live follow
of an Omarchy theme switch while the window stays focused; persistence of the
appearance settings; icons.
