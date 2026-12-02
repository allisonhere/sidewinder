// SPDX-License-Identifier: GPL-2.0-or-later
//! The Device screen: the keyboard's hardware facts, how it is connected and
//! the safety rules the app enforces. Everything here is read-only; the
//! connection values are mock values until a backend exists.

use std::time::Duration;

use egui::{Align, Button, Id, Layout, RichText, TextStyle, Ui, Vec2};
use sidewinder_core::{DeviceDef, LayoutStatus, Transport, UsbId};

use super::Outcome;
use crate::model::MIN_BRIGHTNESS;
use crate::service::Connection;
use crate::theme::tokens::{size, space};
use crate::theme::{color, palette, semibold};
use crate::updates::{Status, Updates, current_version};
use crate::widgets::{ChipTone, card, chip, primary_button, section_label};
use sidewinder_update::InstallKind;

const CONTENT_MAX_WIDTH: f32 = 1240.0;
/// From this content width the cards sit in two columns.
const WIDE_FROM: f32 = 900.0;
/// Width of the muted label column in a definition list.
const LABEL_WIDTH: f32 = 104.0;
/// Minimum height of a definition-list row, so rows with chips and rows with
/// plain text share one rhythm.
const ROW_HEIGHT: f32 = 22.0;
/// How long the copy button reads "Copied".
const COPIED_FOR: Duration = Duration::from_secs(2);
const COPY_BUTTON_WIDTH: f32 = 120.0;

/// Where the keyboard's connection is reported as unavailable in this phase.
const NOT_CONNECTED: &str = "Not connected (design preview)";
const BATTERY_REASON: &str = "This keyboard does not expose its battery level on Linux.";
const BACKEND: &str = "OpenRGB, started on demand";
const TRANSPORT_UNKNOWN: &str = "Not reported yet";
const SPEED_HINT: &str = "Bounds still need hardware testing.";

/// Draw the screen. Returns whether the page scrolls, which only happens in a
/// window smaller than the layout is designed for.
pub fn show(
    ui: &mut Ui,
    device: &DeviceDef,
    connection: &Connection,
    updates: &mut Updates,
) -> Outcome {
    let output = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let available = ui.available_width();
            let width = available.min(CONTENT_MAX_WIDTH);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((available - width) / 2.0).max(0.0));
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(width);
                        content(ui, device, connection, updates);
                    },
                );
            });
        });
    Outcome {
        overflows: output.content_size.y > output.inner_rect.height() + 0.5,
        apply: false,
    }
}

/// The text "Copy details" puts on the clipboard: the Keyboard and Connection
/// facts as plain lines, for a bug report.
#[must_use]
pub fn details_text(device: &DeviceDef) -> String {
    let usb = device
        .usb
        .iter()
        .map(|id| format!("{} ({})", usb_id_text(id), transport_text(id.transport)))
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = vec![
        "Keyboard".to_owned(),
        format!("Name: {}", device.name),
        format!("Vendor: {}", vendor_text(device)),
        format!("USB ids: {usb}"),
        format!("Driver: {}", device.driver),
        format!("Matrix: {}", matrix_text(device)),
        format!("LEDs: {}", counts_text(device)),
        format!(
            "Hardware effects: {}",
            device
                .hw_effects
                .iter()
                .map(|id| effect_name(id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    ];
    for id in &device.hw_effects {
        if let Some(range) = device.speed.get(id) {
            let provisional = if range.provisional {
                " (provisional)"
            } else {
                ""
            };
            lines.push(format!(
                "Speed, {}: {}{provisional}",
                effect_name(id).to_lowercase(),
                speed_text(range.fastest, range.slowest)
            ));
        }
    }
    lines.push(format!("Key layout: {}", layout_text(device.layout_status)));
    for display in &device.displays {
        lines.push(format!("Display: {}", display_text(display)));
    }
    lines.extend([
        String::new(),
        "Connection".to_owned(),
        format!("Status: {NOT_CONNECTED}"),
        format!("Transport: {TRANSPORT_UNKNOWN}"),
        "Battery: Not reported".to_owned(),
        format!("Backend: {BACKEND}"),
    ]);
    lines.join("\n")
}

fn content(ui: &mut Ui, device: &DeviceDef, connection: &Connection, updates: &mut Updates) {
    let p = palette(ui.ctx());
    ui.add_space(super::TITLE_TOP);
    egui::Sides::new().shrink_left().truncate().show(
        ui,
        |ui| {
            ui.label(
                RichText::new("Device")
                    .text_style(TextStyle::Heading)
                    .color(color(p.text)),
            );
        },
        |ui| copy_button(ui, device),
    );
    ui.add_space(space::SM);

    let gap = space::LG;
    let available = ui.available_width();
    if available >= WIDE_FROM {
        let left = ((available - gap) / 2.0).floor();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, left, |ui| {
                keyboard_card(ui, device);
                if updates.needs_attention() {
                    ui.add_space(gap);
                    updates_card(ui, updates);
                }
            });
            column(ui, available - gap - left, |ui| {
                connection_card(ui, connection);
                ui.add_space(gap);
                safety_card(ui);
            });
        });
    } else {
        keyboard_card(ui, device);
        if updates.needs_attention() {
            ui.add_space(gap);
            updates_card(ui, updates);
        }
        ui.add_space(gap);
        connection_card(ui, connection);
        ui.add_space(gap);
        safety_card(ui);
    }
    ui.add_space(space::SM);
}

/// Lay out `add` in a column of exactly `width`.
fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn copy_button(ui: &mut Ui, device: &DeviceDef) {
    let id = Id::new("device-copied-at");
    let now = ui.input(|input| input.time);
    let copied_at: Option<f64> = ui.data(|data| data.get_temp(id));
    let remaining = copied_at.map(|at| COPIED_FOR.as_secs_f64() - (now - at));
    let showing = remaining.is_some_and(|left| left > 0.0);
    if let Some(left) = remaining.filter(|left| *left > 0.0) {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(left));
    }
    let label = if showing { "Copied" } else { "Copy details" };
    let response = ui
        .add(Button::new(label).min_size(Vec2::new(COPY_BUTTON_WIDTH, 32.0)))
        .on_hover_text("Copy the keyboard and connection details for a bug report");
    if response.clicked() {
        ui.ctx().copy_text(details_text(device));
        ui.data_mut(|data| data.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
}

fn keyboard_card(ui: &mut Ui, device: &DeviceDef) {
    let p = palette(ui.ctx());
    card(ui, |ui| {
        section_label(ui, "Keyboard");
        ui.add_space(space::SM);
        ui.spacing_mut().item_spacing.y = space::XS;

        text_row(ui, "Name", &device.name);
        text_row(ui, "Vendor", &vendor_text(device));
        row(ui, "USB ids", |ui| {
            for id in &device.usb {
                line(ui, |ui| {
                    ui.label(
                        RichText::new(usb_id_text(id))
                            .monospace()
                            .size(size::BODY)
                            .color(color(p.text)),
                    );
                    chip(ui, transport_text(id.transport), ChipTone::Neutral);
                });
            }
        });
        text_row(ui, "Driver", &device.driver);
        text_row(ui, "Matrix", &matrix_text(device));
        text_row(ui, "LEDs", &counts_text(device));
        text_row(ui, "Key layout", layout_text(device.layout_status));

        ui.add_space(space::XS);
        ui.separator();
        ui.add_space(space::XS);

        row(ui, "Effects", |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(space::SM, space::XS);
            ui.spacing_mut().interact_size.y = ROW_HEIGHT;
            ui.horizontal_wrapped(|ui| {
                for id in &device.hw_effects {
                    chip(ui, &effect_name(id), ChipTone::Neutral);
                }
            });
        });
        let ranges: Vec<_> = device
            .hw_effects
            .iter()
            .filter_map(|id| device.speed.get(id).map(|range| (id, range)))
            .collect();
        if !ranges.is_empty() {
            ui.label(
                RichText::new("Speed ranges, raw device values")
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
            );
            for (id, range) in ranges {
                row(ui, &effect_name(id), |ui| {
                    line(ui, |ui| {
                        ui.label(
                            RichText::new(speed_text(range.fastest, range.slowest))
                                .size(size::BODY)
                                .color(color(p.text)),
                        );
                        if range.provisional {
                            chip(ui, "Provisional", ChipTone::Notice).on_hover_text(SPEED_HINT);
                        }
                    });
                });
            }
        }

        if !device.displays.is_empty() {
            ui.add_space(space::XS);
            ui.separator();
            ui.add_space(space::XS);
            for display in &device.displays {
                ui.add(
                    egui::Label::new(
                        RichText::new(display_text(display))
                            .size(size::BODY)
                            .color(color(p.text_muted)),
                    )
                    .truncate(),
                );
            }
        }
    });
}

fn connection_card(ui: &mut Ui, connection: &Connection) {
    let p = palette(ui.ctx());
    card(ui, |ui| {
        section_label(ui, "Connection");
        ui.add_space(space::SM);
        ui.spacing_mut().item_spacing.y = space::XS;

        row(ui, "Status", |ui| {
            let (label, tone, detail) = match connection {
                Connection::Connecting => ("Checking", ChipTone::Neutral, "Asking sidewinderd."),
                Connection::Offline(_) => (
                    "Service not running",
                    ChipTone::Notice,
                    "Start sidewinderd to connect.",
                ),
                Connection::Online(_) if connection.keyboard_found() => (
                    "Connected",
                    ChipTone::Neutral,
                    "sidewinderd is running and sees the keyboard.",
                ),
                Connection::Online(_) => (
                    "Keyboard not found",
                    ChipTone::Notice,
                    "sidewinderd is running; no keyboard on USB.",
                ),
            };
            line(ui, |ui| {
                chip(ui, label, tone);
            });
            ui.label(
                RichText::new(detail)
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
            );
        });
        text_row(ui, "Transport", TRANSPORT_UNKNOWN);
        row(ui, "Battery", |ui| {
            text_pad(ui);
            ui.label(
                RichText::new("Not reported")
                    .size(size::BODY)
                    .color(color(p.text)),
            );
            ui.label(
                RichText::new(BATTERY_REASON)
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
            );
        });
        text_row(ui, "Backend", BACKEND);
    });
}

/// The Updates card: shown only when there is a release to install or news
/// about an install. Checking and the daily-check setting live in the
/// appearance menu, so an idle page keeps its height.
fn updates_card(ui: &mut Ui, updates: &mut Updates) {
    let p = palette(ui.ctx());
    card(ui, |ui| {
        section_label(ui, "Updates");
        ui.add_space(space::SM);
        ui.spacing_mut().item_spacing.y = space::XS;

        let ink = match updates.status {
            Status::Failed(_) => p.error,
            Status::Installing(_) => p.text_muted,
            _ => p.text,
        };
        let text = updates.status.summary();
        row(ui, "Status", |ui| {
            text_pad(ui);
            ui.add(egui::Label::new(RichText::new(text).size(size::BODY).color(color(ink))).wrap());
            if let Some(release) = updates.news() {
                ui.hyperlink_to("What changed", release.page.clone());
            }
            ui.label(
                RichText::new(format!("You have {}.", current_version()))
                    .size(size::CAPTION)
                    .color(color(p.text_muted)),
            );
        });
        if updates.busy() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        if matches!(updates.status, Status::Available(_)) {
            match updates.kind() {
                InstallKind::User => {
                    ui.add_space(space::SM);
                    if primary_button(ui, "Install update").clicked() {
                        updates.install();
                    }
                }
                InstallKind::Packaged => {
                    ui.label(
                        RichText::new(
                            "Installed from a package: update it with your package manager, for example yay -Syu.",
                        )
                        .size(size::CAPTION)
                        .color(color(p.text_muted)),
                    );
                }
                InstallKind::Source => {
                    ui.label(
                        RichText::new("Built from source: git pull, then scripts/install.sh.")
                            .size(size::CAPTION)
                            .color(color(p.text_muted)),
                    );
                }
            }
        }
    });
}

fn safety_card(ui: &mut Ui) {
    let rules: [(String, &str); 5] = [
        (
            format!("Brightness never goes below {MIN_BRIGHTNESS}%"),
            "So the keys always stay visible.",
        ),
        (
            "\u{201c}Off\u{201d} is never sent".to_owned(),
            "A dark board looks like a broken keyboard.",
        ),
        (
            "Pure black is never sent".to_owned(),
            "Black lights nothing, which is the same as off.",
        ),
        (
            "Nothing is sent when the app starts or a page opens".to_owned(),
            "Looking around never changes your keyboard.",
        ),
        (
            "Every apply is an explicit action".to_owned(),
            "Settings reach the keyboard only when you choose Apply to keyboard.",
        ),
    ];
    let p = palette(ui.ctx());
    card(ui, |ui| {
        section_label(ui, "Safety rules");
        ui.add_space(space::XS);
        for (index, (rule, reason)) in rules.iter().enumerate() {
            if index > 0 {
                ui.add_space(space::XS);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = space::SM;
                let (mark, _) =
                    ui.allocate_exact_size(Vec2::new(space::SM, 20.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(mark.center(), 2.5, color(p.accent_fg));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(rule)
                                .font(semibold(size::BODY))
                                .color(color(p.text)),
                        )
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(*reason)
                                .size(size::CAPTION)
                                .color(color(p.text_muted)),
                        )
                        .wrap(),
                    );
                });
            });
        }
    });
}

/// One definition-list row: a muted label column and a value that fills the
/// rest of the width.
fn row(ui: &mut Ui, label: &str, add_value: impl FnOnce(&mut Ui)) {
    let p = palette(ui.ctx());
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = space::MD;
        ui.allocate_ui_with_layout(
            Vec2::new(LABEL_WIDTH, 0.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(LABEL_WIDTH);
                ui.spacing_mut().item_spacing.y = 2.0;
                text_pad(ui);
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .size(size::BODY)
                            .color(color(p.text_muted)),
                    )
                    .wrap(),
                );
            },
        );
        let width = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 2.0;
            add_value(ui);
        });
    });
}

/// A single [`ROW_HEIGHT`] line with its content centred vertically.
fn line(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ROW_HEIGHT),
        Layout::left_to_right(Align::Center),
        add,
    );
}

/// Centre one line of body text in a [`ROW_HEIGHT`] row.
fn text_pad(ui: &mut Ui) {
    let line = ui.text_style_height(&TextStyle::Body);
    ui.add_space(((ROW_HEIGHT - line) / 2.0).max(0.0));
}

/// A row whose value is one line of text. A value that does not fit wraps.
fn text_row(ui: &mut Ui, label: &str, value: &str) {
    let p = palette(ui.ctx());
    row(ui, label, |ui| {
        text_pad(ui);
        ui.add(egui::Label::new(RichText::new(value).size(size::BODY).color(color(p.text))).wrap());
    });
}

fn vendor_text(device: &DeviceDef) -> String {
    capitalise(&device.vendor)
}

fn usb_id_text(id: &UsbId) -> String {
    format!("{:04X}:{:04X}", id.vid, id.pid)
}

fn transport_text(transport: Transport) -> &'static str {
    match transport {
        Transport::Wired => "Wired",
        Transport::Wireless => "Wireless",
    }
}

fn matrix_text(device: &DeviceDef) -> String {
    let (rows, cols) = (u32::from(device.matrix.rows), u32::from(device.matrix.cols));
    format!("{rows} x {cols}, {} cells", rows * cols)
}

fn counts_text(device: &DeviceDef) -> String {
    let keys: usize = device.rows.iter().map(|row| row.keys.len()).sum();
    let underglow = device.underglow.len();
    format!(
        "{keys} {}, {underglow} underglow {}",
        if keys == 1 { "key" } else { "keys" },
        if underglow == 1 { "LED" } else { "LEDs" }
    )
}

fn layout_text(status: LayoutStatus) -> &'static str {
    match status {
        LayoutStatus::Provisional => {
            "Key sizes are standard ANSI units, not yet measured on this board."
        }
        LayoutStatus::Verified => "Key sizes were measured on this board.",
    }
}

fn speed_text(fastest: u32, slowest: u32) -> String {
    format!("{fastest} (fastest) to {slowest} (slowest)")
}

fn display_text(display: &sidewinder_core::DisplaySpec) -> String {
    format!(
        "{} display {} x {}, {}-bit: coming later",
        display.id.to_uppercase(),
        display.width,
        display.height,
        display.bpp
    )
}

/// An effect id such as `starlight` as a name: `Starlight`.
fn effect_name(id: &str) -> String {
    capitalise(id)
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}
