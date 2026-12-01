// SPDX-License-Identifier: GPL-2.0-or-later
//! What a user can do and see on the Device screen, through the accessibility
//! tree, plus the bug-report text builder.
#![allow(missing_docs)]

mod common;

use egui::{OutputCommand, Vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sidewinder_core::DeviceDef;
use sidewinder_ui::model::MIN_BRIGHTNESS;
use sidewinder_ui::screens::device::details_text;
use sidewinder_ui::theme::{AccentChoice, ThemeInput};
use sidewinder_ui::{App, Screen};

fn device() -> &'static DeviceDef {
    &sidewinder_devices::builtin()[0]
}

fn open(size: Vec2) -> Harness<'static, App> {
    let mut h = common::harness_with(size, ThemeInput::FALLBACK_DARK, AccentChoice::Theme);
    h.state_mut().open(Screen::Device);
    h.run();
    h
}

#[test]
fn shows_the_hardware_facts_from_the_definition() {
    let h = open(Vec2::new(1280.0, 800.0));
    let d = device();
    for id in &d.usb {
        let text = format!("{:04X}:{:04X}", id.vid, id.pid);
        assert!(h.query_by_label(&text).is_some(), "{text}");
    }
    assert!(h.query_by_label("6 x 18, 108 cells").is_some());
    let keys: usize = d.rows.iter().map(|row| row.keys.len()).sum();
    let counts = format!("{keys} keys, {} underglow LEDs", d.underglow.len());
    assert!(h.query_by_label(&counts).is_some());
    assert!(h.query_by_label(&d.driver).is_some());
    assert!(
        h.query_by_label("Key sizes are standard ANSI units, not yet measured on this board.")
            .is_some()
    );
    assert!(
        h.query_by_label("OLED display 232 x 64, 4-bit: coming later")
            .is_some()
    );
    // Only effects with a range show one; the provisional one is flagged.
    assert!(h.query_by_label("16 (fastest) to 240 (slowest)").is_some());
    assert_eq!(h.query_all_by_label("Provisional").count(), 1);
}

#[test]
fn says_plainly_that_nothing_is_connected() {
    let h = open(Vec2::new(1280.0, 800.0));
    assert!(h.query_by_label("Not connected").is_some());
    assert!(
        h.query_by_label("Design preview: no keyboard is connected")
            .is_some()
    );
    assert!(h.query_by_label("Not reported").is_some());
    assert!(
        h.query_by_label("This keyboard does not expose its battery level on Linux.")
            .is_some()
    );
    assert!(
        h.query_by_label("OpenRGB server: not started (design preview)")
            .is_some()
    );
}

#[test]
fn lists_the_safety_rules_with_the_real_brightness_floor() {
    let h = open(Vec2::new(1280.0, 800.0));
    let floor = format!("Brightness never goes below {MIN_BRIGHTNESS}%");
    assert!(h.query_by_label(&floor).is_some());
    assert!(h.query_by_label("Pure black is never sent").is_some());
    assert!(
        h.query_by_label("Every apply is an explicit action")
            .is_some()
    );
}

#[test]
fn copy_details_copies_the_summary_and_confirms_briefly() {
    let mut h = open(Vec2::new(1280.0, 800.0));
    h.get_by_label("Copy details").click();
    h.step();
    let copied: Vec<_> = h
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied, vec![details_text(device())]);
    h.step();
    assert!(h.query_by_label("Copied").is_some());
    assert!(h.query_by_label("Copy details").is_none());
}

#[test]
fn details_text_has_everything_a_bug_report_needs() {
    let d = device();
    let text = details_text(d);
    assert!(text.contains(&d.name));
    for id in &d.usb {
        assert!(text.contains(&format!("{:04X}:{:04X}", id.vid, id.pid)));
    }
    assert!(text.contains("6 x 18, 108 cells"));
    let keys: usize = d.rows.iter().map(|row| row.keys.len()).sum();
    assert!(text.contains(&format!(
        "{keys} keys, {} underglow LEDs",
        d.underglow.len()
    )));
    assert!(text.contains("Wired") && text.contains("Wireless"));
    assert!(text.contains("Speed, wave: 16 (fastest) to 240 (slowest) (provisional)"));
    assert!(text.contains(NOT_CONNECTED));
}

const NOT_CONNECTED: &str = "Not connected (design preview)";

#[test]
fn fits_without_scrolling_at_common_sizes() {
    for (w, h) in common::FIT_SIZES {
        let harness = open(Vec2::new(w, h));
        assert!(!harness.state().overflows(), "{w}x{h} scrolls");
    }
}

#[test]
fn a_narrow_window_scrolls_instead_of_clipping() {
    let h = open(Vec2::new(629.0, 691.0));
    assert!(h.state().overflows());
    assert!(h.query_by_label("Copy details").is_some());
    assert!(h.query_by_label("Pure black is never sent").is_some());
}
