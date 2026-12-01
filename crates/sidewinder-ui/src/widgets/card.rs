// SPDX-License-Identifier: GPL-2.0-or-later
use egui::{CornerRadius, Frame, InnerResponse, Margin, RichText, Stroke, Ui};

use crate::theme::tokens::{radius, space};
use crate::theme::{color, palette, subtitle};

/// A raised container for one group of related content.
pub fn card<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = palette(ui.ctx());
    Frame::new()
        .fill(color(p.raised))
        .stroke(Stroke::new(1.0, color(p.border)))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(space::LG as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui)
        })
}

/// A heading for a group of controls.
pub fn section_label(ui: &mut Ui, text: &str) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(text)
            .text_style(subtitle())
            .color(color(p.text)),
    );
}

/// A small label for a fact about the current thing, such as "Wired".
pub fn chip(ui: &mut Ui, text: &str, tone: ChipTone) -> egui::Response {
    let p = palette(ui.ctx());
    let (ink, edge) = match tone {
        ChipTone::Neutral => (p.text_muted, p.border_strong),
        ChipTone::Notice => (p.warning, p.warning),
    };
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(crate::theme::tokens::size::CAPTION),
        color(ink),
    );
    let size = galley.size() + egui::Vec2::new(space::MD * 2.0, 6.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(radius::CONTROL),
        Stroke::new(1.0, color(edge)),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color(ink));
    response
}

/// How a [`chip`] should read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipTone {
    /// A plain fact.
    Neutral,
    /// Something the user should notice.
    Notice,
}
