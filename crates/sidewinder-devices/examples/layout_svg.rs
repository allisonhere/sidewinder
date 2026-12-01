// SPDX-License-Identifier: GPL-2.0-or-later
//! Print an SVG of a built-in device's key layout: `cargo run -p
//! sidewinder-devices --example layout_svg [device-id] > layout.svg`.
#![allow(missing_docs)]

use std::fmt::Write as _;

use sidewinder_core::{DeviceDef, Side};

const UNIT: f32 = 48.0;
const PAD: f32 = 24.0;
const GAP: f32 = 3.0;

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn render(def: &DeviceDef) -> String {
    let (width, height) = def.layout_extent();
    let strip_y = PAD + height * UNIT + 28.0;
    let total_w = PAD * 2.0 + width * UNIT;
    let total_h = strip_y + 2.0 * 30.0 + PAD;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w} {total_h}" font-family="sans-serif" font-size="12">"##
    );
    let _ = writeln!(
        svg,
        r##"<rect width="100%" height="100%" fill="#14161a"/>"##
    );
    let _ = writeln!(
        svg,
        r##"<text x="{PAD}" y="16" fill="#9aa0a6">{} ({:?} layout)</text>"##,
        escape(&def.name),
        def.layout_status
    );
    for rect in def.key_rects() {
        let x = PAD + rect.x * UNIT + GAP / 2.0;
        let y = PAD + rect.y * UNIT + GAP / 2.0;
        let _ = writeln!(
            svg,
            r##"<rect x="{x}" y="{y}" width="{}" height="{}" rx="5" fill="#2a2e35" stroke="#444b55"/>"##,
            rect.w * UNIT - GAP,
            rect.h * UNIT - GAP
        );
        let _ = writeln!(
            svg,
            r##"<text x="{}" y="{}" fill="#e8eaed" text-anchor="middle">{}</text>"##,
            x + (rect.w * UNIT - GAP) / 2.0,
            y + (rect.h * UNIT - GAP) / 2.0 + 4.0,
            escape(&rect.key.label)
        );
    }
    // Underglow is schematic: draw each strip in index order.
    for (strip, side) in [Side::Left, Side::Right].into_iter().enumerate() {
        let y = strip_y + strip as f32 * 30.0;
        let _ = writeln!(
            svg,
            r##"<text x="{PAD}" y="{}" fill="#9aa0a6">underglow {side:?}</text>"##,
            y + 4.0
        );
        let mut leds: Vec<_> = def
            .underglow
            .iter()
            .filter(|led| led.side == side)
            .collect();
        leds.sort_by_key(|led| led.index);
        for led in leds {
            let _ = writeln!(
                svg,
                r##"<circle cx="{}" cy="{y}" r="9" fill="#00aaff"/><text x="{}" y="{}" fill="#04121a" text-anchor="middle">{}</text>"##,
                PAD + 130.0 + f32::from(led.index) * 26.0,
                PAD + 130.0 + f32::from(led.index) * 26.0,
                y + 4.0,
                led.index
            );
        }
    }
    svg.push_str("</svg>\n");
    svg
}

fn main() {
    let wanted = std::env::args().nth(1);
    let defs = sidewinder_devices::builtin();
    let def = match &wanted {
        Some(id) => defs.iter().find(|def| &def.id == id).unwrap_or_else(|| {
            eprintln!("no built-in device `{id}`");
            std::process::exit(2);
        }),
        None => &defs[0],
    };
    print!("{}", render(def));
}
