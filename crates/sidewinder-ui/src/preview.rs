// SPDX-License-Identifier: GPL-2.0-or-later
//! Connects the engine to the screens: a cached layout per device and the frame
//! the keyboard would show right now, so every preview is exactly what the
//! daemon will send.

use std::sync::Arc;
use std::time::Duration;

use egui::{Context, Id};
use sidewinder_core::{DeviceDef, Rgb};
use sidewinder_engine::{Effect, Frame, Layout, Params, RenderContext, compose};

use crate::model::Document;

/// Preview frame rate while something is animating.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);
/// The moment shown when animation is off: a representative still frame.
const STILL_TIME: f32 = 1.3;

/// The engine layout of a device, built once per device and kept in egui memory.
#[must_use]
pub fn layout(ctx: &Context, device: &DeviceDef) -> Arc<Layout> {
    let id = Id::new(("engine-layout", &device.id));
    if let Some(layout) = ctx.data(|data| data.get_temp::<Arc<Layout>>(id)) {
        return layout;
    }
    let layout = Arc::new(Layout::from_device(device));
    ctx.data_mut(|data| data.insert_temp(id, Arc::clone(&layout)));
    layout
}

fn animation_id() -> Id {
    Id::new("preview-animation")
}

/// Whether previews animate. On unless switched off.
#[must_use]
pub fn animation_enabled(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(animation_id()))
        .unwrap_or(true)
}

/// Turn preview animation on or off (reduced motion, or tests that need the
/// UI to settle).
pub fn set_animation(ctx: &Context, on: bool) {
    ctx.data_mut(|data| data.insert_temp(animation_id(), on));
}

/// The time to render at: the clock while animating, a fixed moment otherwise.
#[must_use]
pub fn preview_time(ctx: &Context) -> f32 {
    if animation_enabled(ctx) {
        ctx.input(|input| input.time) as f32
    } else {
        STILL_TIME
    }
}

/// The frame the document shows now, at full brightness. Asks for the next
/// repaint only while the effect really moves.
#[must_use]
pub fn current_frame(ctx: &Context, device: &DeviceDef, doc: &Document) -> (Frame, Arc<Layout>) {
    let layout = layout(ctx, device);
    let effect = doc.lighting.effect.effect();
    if effect.animated() && animation_enabled(ctx) {
        ctx.request_repaint_after(FRAME_INTERVAL);
    }
    let frame = compose(&doc.lighting, &doc.overrides(), &layout, preview_time(ctx));
    (frame, layout)
}

/// Six colours summarising an effect for its card.
#[must_use]
pub fn card_stops(layout: &Layout, effect: &dyn Effect, params: &Params) -> [Rgb; 6] {
    effect.swatch(&RenderContext {
        effect,
        layout,
        params,
        time: 0.0,
    })
}

/// What the effect itself shows on one underglow LED, ignoring any custom
/// colour chosen for it. The Lightbar screen shows this for LEDs that follow
/// the effect.
#[must_use]
pub fn effect_underglow_colour(
    ctx: &Context,
    device: &DeviceDef,
    doc: &Document,
    side: sidewinder_core::Side,
    index: u8,
) -> Rgb {
    let layout = layout(ctx, device);
    let mut bare = doc.overrides();
    bare.underglow.clear();
    let frame = compose(&doc.lighting, &bare, &layout, preview_time(ctx));
    device
        .underglow
        .iter()
        .find(|led| led.side == side && led.index == index)
        .map_or(Rgb::BLACK, |led| frame.get(layout.index(led.row, led.col)))
}
