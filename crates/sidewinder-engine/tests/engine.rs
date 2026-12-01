// SPDX-License-Identifier: GPL-2.0-or-later
//! What the effects draw, how overrides compose and which settings are refused.
#![allow(missing_docs)]

use sidewinder_core::{Rgb, Side};
use sidewinder_engine::effects::{FASTEST_CYCLE_SECONDS, SLOWEST_CYCLE_SECONDS, cycle_seconds};
use sidewinder_engine::{
    DARK_THRESHOLD, EffectId, Frame, Layout, LedKind, MIN_BRIGHTNESS, Overrides, Settings, Value,
    Violation, all, check, compose, hsv, is_dark, sanitize,
};

fn layout() -> Layout {
    Layout::from_device(sidewinder_devices::builtin().first().unwrap())
}

fn settings(effect: EffectId) -> Settings {
    Settings {
        effect,
        ..Settings::default()
    }
}

fn frame_at(effect: EffectId, t: f32) -> Frame {
    compose(&settings(effect), &Overrides::default(), &layout(), t)
}

fn cell(layout: &Layout, row: u8, col: u8) -> usize {
    layout.index(row, col)
}

#[test]
fn the_registry_lists_the_eight_effects_with_unique_ids_and_valid_defaults() {
    let ids: Vec<_> = all().iter().map(|e| e.id().as_str()).collect();
    assert_eq!(
        ids,
        [
            "static",
            "breathing",
            "spectrum",
            "wave",
            "reactive",
            "starlight",
            "rainbow-vertical",
            "direct"
        ]
    );
    for effect in all() {
        assert_eq!(EffectId::parse(effect.id().as_str()), Some(effect.id()));
        for spec in effect.params() {
            // Defaults are valid, and no colour default is black.
            assert_eq!(
                spec.resolve(Some(&spec.default_value())),
                spec.default_value()
            );
            assert_ne!(
                spec.default_value(),
                Value::Colour(Rgb::BLACK),
                "{} {}",
                effect.name(),
                spec.label
            );
        }
    }
    assert_eq!(EffectId::parse("off"), None, "there is no off effect");
}

#[test]
fn every_effect_lights_every_led_and_leaves_gaps_black() {
    let layout = layout();
    for effect in all() {
        for t in [0.0, 1.3, 7.1] {
            let frame = frame_at(effect.id(), t);
            for index in 0..layout.cell_count() {
                if layout.led(index).is_none() {
                    assert_eq!(
                        frame.get(index),
                        Rgb::BLACK,
                        "{} lit a gap at t={t}",
                        effect.name()
                    );
                }
            }
            assert!(
                !is_dark(&frame, &layout, 100),
                "{} at t={t} is dark",
                effect.name()
            );
        }
    }
}

#[test]
fn still_effects_do_not_change_and_animated_ones_do() {
    for effect in all() {
        let (a, b) = (frame_at(effect.id(), 0.0), frame_at(effect.id(), 3.37));
        if effect.animated() {
            assert_ne!(a, b, "{} claims to animate but does not", effect.name());
        } else {
            assert_eq!(a, b, "{} claims to be still but changes", effect.name());
        }
    }
}

#[test]
fn static_fills_everything_with_its_colour() {
    let layout = layout();
    let mut s = settings(EffectId::STATIC);
    s.params.set("colour", Value::Colour(Rgb::new(10, 200, 30)));
    let frame = compose(&s, &Overrides::default(), &layout, 0.0);
    assert!(
        layout
            .leds()
            .all(|(i, _)| frame.get(i) == Rgb::new(10, 200, 30))
    );
}

#[test]
fn vertical_rainbow_colours_each_row_by_the_reference_formula() {
    let layout = layout();
    let frame = frame_at(EffectId::VERTICAL_RAINBOW, 0.0);
    for (index, led) in layout.leds() {
        assert_eq!(frame.get(index), hsv(f32::from(led.row) / 14.0), "{led:?}");
    }
    // Same row, same colour, including the underglow LEDs in that row.
    let esc = frame.get(cell(&layout, 0, 1));
    assert_eq!(frame.get(cell(&layout, 0, 0)), esc);
    assert_ne!(frame.get(cell(&layout, 1, 1)), esc);
}

#[test]
fn vertical_rainbow_speed_sets_the_cycle_and_the_picture_repeats_each_cycle() {
    assert_eq!(cycle_seconds(0), SLOWEST_CYCLE_SECONDS);
    assert_eq!(cycle_seconds(100), FASTEST_CYCLE_SECONDS);
    assert_eq!(cycle_seconds(500), FASTEST_CYCLE_SECONDS, "clamped");
    let mut s = settings(EffectId::VERTICAL_RAINBOW);
    s.params.set("speed", Value::Int(100));
    let layout = layout();
    let at = |t| compose(&s, &Overrides::default(), &layout, t);
    assert_eq!(at(0.0), at(5.0), "one full cycle at top speed is 5 seconds");
    assert_ne!(at(0.0), at(2.5));
}

#[test]
fn wave_moves_in_the_chosen_direction() {
    let layout = layout();
    let mut right = settings(EffectId::WAVE);
    right.params.set("direction", Value::Choice("right"));
    let mut left = right.clone();
    left.params.set("direction", Value::Choice("left"));
    let (esc, f12) = (cell(&layout, 0, 1), cell(&layout, 0, 13));
    let at = |s: &Settings, t| compose(s, &Overrides::default(), &layout, t);
    // A fixed hue moves right if the pattern at a later time at x equals the
    // pattern at an earlier time further left.
    let r0 = at(&right, 0.0);
    let r1 = at(&right, 1.0);
    let l1 = at(&left, 1.0);
    assert_ne!(r1.get(esc), r0.get(esc));
    assert_ne!(
        r1.get(f12),
        l1.get(f12),
        "left and right differ once time passes"
    );
    assert_eq!(
        at(&right, 0.0),
        at(&left, 0.0),
        "they start from the same picture"
    );
}

#[test]
fn spectrum_shows_one_colour_at_a_time() {
    let layout = layout();
    let frame = frame_at(EffectId::SPECTRUM, 4.2);
    let first = frame.get(cell(&layout, 0, 1));
    assert!(layout.leds().all(|(i, _)| frame.get(i) == first));
}

#[test]
fn reactive_lights_a_few_keys_over_a_dim_board_and_repeats_exactly() {
    let layout = layout();
    let frame = frame_at(EffectId::REACTIVE, 3.3);
    let peak = |c: Rgb| c.r.max(c.g).max(c.b);
    let dim = layout
        .leds()
        .map(|(i, _)| peak(frame.get(i)))
        .min()
        .unwrap();
    let lit = layout
        .leds()
        .filter(|(i, _)| peak(frame.get(*i)) > dim + 40)
        .count();
    assert!((1..=4).contains(&lit), "{lit} keys lit");
    assert_eq!(frame, frame_at(EffectId::REACTIVE, 3.3));
}

#[test]
fn starlight_sparkles_a_minority_of_leds() {
    let layout = layout();
    let mut most = 0;
    for step in 0..40 {
        let frame = frame_at(EffectId::STARLIGHT, step as f32 * 0.37);
        let bright = layout.leds().filter(|(i, _)| {
            let c = frame.get(*i);
            c.r.max(c.g).max(c.b) > 128
        });
        most = most.max(bright.count());
    }
    assert!(
        (3..=40).contains(&most),
        "at most {most} LEDs bright at once"
    );
}

#[test]
fn breathing_swells_and_alternates_its_two_colours() {
    let layout = layout();
    let mut s = settings(EffectId::BREATHING);
    s.params.set("colour", Value::Colour(Rgb::new(255, 0, 0)));
    s.params.set("colour2", Value::Colour(Rgb::new(0, 0, 255)));
    let at = |t| compose(&s, &Overrides::default(), &layout, t).get(cell(&layout, 0, 1));
    assert!(
        at(0.0).r < at(2.0).r,
        "red swells toward the middle of the first breath"
    );
    assert!(at(6.0).b > at(6.0).r, "the second breath is blue");
    assert!(at(2.0).r > 200 && at(0.0).r >= 30, "never fully dark");
}

#[test]
fn custom_keys_applies_painted_keys_and_underglow_but_other_effects_ignore_keys() {
    let layout = layout();
    let mut overrides = Overrides::default();
    overrides.keys.insert((0, 1), Rgb::new(255, 0, 0));
    overrides
        .underglow
        .insert((Side::Left, 0), Rgb::new(0, 255, 0));
    let esc = cell(&layout, 0, 1);
    let left0 = layout
        .leds()
        .find(|(_, l)| {
            matches!(
                l.kind,
                LedKind::Underglow {
                    side: Side::Left,
                    index: 0
                }
            )
        })
        .unwrap()
        .0;

    let direct = compose(&settings(EffectId::DIRECT), &overrides, &layout, 0.0);
    assert_eq!(direct.get(esc), Rgb::new(255, 0, 0));
    assert_eq!(direct.get(left0), Rgb::new(0, 255, 0));
    assert_eq!(
        direct.get(cell(&layout, 0, 2)),
        Rgb::new(0, 0xaa, 0xff),
        "other keys keep the base colour"
    );

    let steady = compose(&settings(EffectId::STATIC), &overrides, &layout, 0.0);
    assert_eq!(
        steady.get(esc),
        Rgb::new(0, 0xaa, 0xff),
        "static ignores painted keys"
    );
    assert_eq!(
        steady.get(left0),
        Rgb::new(0, 255, 0),
        "static carries custom underglow"
    );

    let wave = compose(&settings(EffectId::WAVE), &overrides, &layout, 0.0);
    let plain = compose(
        &settings(EffectId::WAVE),
        &Overrides::default(),
        &layout,
        0.0,
    );
    assert_eq!(wave, plain, "firmware effects run the whole board");
}

#[test]
fn settings_below_the_brightness_floor_are_refused_and_the_floor_is_allowed() {
    let mut s = Settings {
        brightness: MIN_BRIGHTNESS - 1,
        ..Settings::default()
    };
    assert_eq!(
        check(&s, &Overrides::default()),
        Err(Violation::BrightnessTooLow { got: 34 })
    );
    s.brightness = MIN_BRIGHTNESS;
    assert_eq!(check(&s, &Overrides::default()), Ok(()));
}

#[test]
fn black_colours_are_refused_wherever_they_appear() {
    let mut s = Settings::default();
    s.params.set("colour", Value::Colour(Rgb::BLACK));
    assert!(matches!(
        check(&s, &Overrides::default()),
        Err(Violation::BlackColour { .. })
    ));

    // A black value in a parameter the current effect does not read is harmless.
    let mut other = settings(EffectId::SPECTRUM);
    other.params.set("colour", Value::Colour(Rgb::BLACK));
    assert_eq!(check(&other, &Overrides::default()), Ok(()));

    let mut painted = Overrides::default();
    painted.keys.insert((0, 1), Rgb::BLACK);
    assert!(matches!(
        check(&Settings::default(), &painted),
        Err(Violation::BlackColour { .. })
    ));
    let mut glow = Overrides::default();
    glow.underglow.insert((Side::Right, 3), Rgb::BLACK);
    assert!(matches!(
        check(&Settings::default(), &glow),
        Err(Violation::BlackColour { .. })
    ));
}

#[test]
fn sanitizing_makes_unsafe_stored_settings_safe() {
    let mut s = Settings {
        brightness: 28,
        ..Settings::default()
    };
    s.params.set("colour", Value::Colour(Rgb::BLACK));
    let mut overrides = Overrides::default();
    overrides.keys.insert((0, 1), Rgb::BLACK);
    overrides.keys.insert((0, 2), Rgb::new(1, 2, 3));
    sanitize(&mut s, &mut overrides);
    assert_eq!(
        s.brightness, MIN_BRIGHTNESS,
        "the old Night Desk value 28 is raised"
    );
    assert_eq!(check(&s, &overrides), Ok(()));
    assert_eq!(overrides.keys.len(), 1);
}

#[test]
fn a_dark_frame_is_detected_by_what_the_user_would_see() {
    let layout = layout();
    let black = Frame::new(&layout);
    assert!(is_dark(&black, &layout, 100));
    let mut dim = Frame::new(&layout);
    dim.set(cell(&layout, 0, 1), Rgb::new(DARK_THRESHOLD, 0, 0));
    assert!(!is_dark(&dim, &layout, 100));
    assert!(
        is_dark(&dim, &layout, 50),
        "halved by brightness it drops under the threshold"
    );
}
