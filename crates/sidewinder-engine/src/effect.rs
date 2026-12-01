// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::Rgb;

use crate::effects;
use crate::frame::Frame;
use crate::layout::{Layout, LedKind};
use crate::params::{ParamKind, ParamSpec, Params, Value};

/// Identifies an effect. Only the registry can hand one out, so an id always
/// names a real effect. The text form is stable and stored in profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EffectId(&'static str);

impl EffectId {
    /// One steady colour.
    pub const STATIC: Self = Self("static");
    /// Fade in and out.
    pub const BREATHING: Self = Self("breathing");
    /// Cycle through all colours.
    pub const SPECTRUM: Self = Self("spectrum");
    /// A colour wave.
    pub const WAVE: Self = Self("wave");
    /// Keys light when pressed.
    pub const REACTIVE: Self = Self("reactive");
    /// Random sparkles.
    pub const STARLIGHT: Self = Self("starlight");
    /// A rainbow scrolling down the board.
    pub const VERTICAL_RAINBOW: Self = Self("rainbow-vertical");
    /// Per-key colours.
    pub const DIRECT: Self = Self("direct");

    /// The stable text id.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// Look an id up by its text form.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        all().iter().map(|e| e.id()).find(|id| id.0 == text)
    }

    /// The effect this id names.
    #[must_use]
    pub fn effect(self) -> &'static dyn Effect {
        find(self).expect("an EffectId always names a registered effect")
    }
}

/// Where an effect runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The keyboard's firmware runs it. The engine renders it only to show a
    /// preview, and consumers send a single command.
    Firmware,
    /// The engine computes every frame and the daemon streams them.
    Software,
}

/// Everything an effect may read while rendering one frame.
#[derive(Clone, Copy)]
pub struct RenderContext<'a> {
    /// The effect being rendered, to resolve parameter defaults.
    pub effect: &'a dyn Effect,
    /// The keyboard's LEDs.
    pub layout: &'a Layout,
    /// Stored parameter values.
    pub params: &'a Params,
    /// Seconds since the effect started.
    pub time: f32,
}

impl RenderContext<'_> {
    fn spec(&self, id: &str) -> Option<&'static ParamSpec> {
        self.effect.params().iter().find(|spec| spec.id == id)
    }

    /// A colour parameter. An id the effect does not declare, or a stored value
    /// of the wrong type, gives white rather than black.
    #[must_use]
    pub fn colour(&self, id: &str) -> Rgb {
        match self.spec(id).map(|spec| self.params.value(spec)) {
            Some(Value::Colour(c)) => c,
            _ => Rgb::WHITE,
        }
    }

    /// A number parameter, clamped to its range. Unknown ids give 0.
    #[must_use]
    pub fn int(&self, id: &str) -> i32 {
        match self.spec(id).map(|spec| self.params.value(spec)) {
            Some(Value::Int(n)) => n,
            _ => 0,
        }
    }

    /// A number parameter as 0..1 across its range (0 is the minimum).
    #[must_use]
    pub fn unit(&self, id: &str) -> f32 {
        match self.spec(id) {
            Some(ParamSpec {
                kind: ParamKind::Slider { min, max, .. },
                ..
            }) if max > min => (self.int(id) - min) as f32 / (max - min) as f32,
            _ => 0.0,
        }
    }

    /// The id of the chosen option. Unknown ids give an empty string.
    #[must_use]
    pub fn choice(&self, id: &str) -> &'static str {
        match self.spec(id).map(|spec| self.params.value(spec)) {
            Some(Value::Choice(option)) => option,
            _ => "",
        }
    }
}

/// A lighting effect: a pure function of parameters, time and layout.
pub trait Effect: Sync + Send {
    /// Identifier.
    fn id(&self) -> EffectId;
    /// Name shown to the user.
    fn name(&self) -> &'static str;
    /// One-line description.
    fn blurb(&self) -> &'static str;
    /// Where it runs.
    fn kind(&self) -> Kind;
    /// The parameters it reads, in display order.
    fn params(&self) -> &'static [ParamSpec];
    /// Whether the picture changes over time. A UI repaints a still effect once.
    fn animated(&self) -> bool {
        false
    }
    /// Whether painted keys may replace single keys of this effect's frame.
    fn accepts_key_overrides(&self) -> bool {
        false
    }
    /// Whether custom underglow colours may replace LEDs of this frame.
    fn accepts_underglow_overrides(&self) -> bool {
        false
    }
    /// Draw one frame. Every real LED must be set; gaps stay black.
    fn render(&self, ctx: &RenderContext<'_>, frame: &mut Frame);

    /// Six colours that summarise the effect, for a card. The default samples
    /// the number row of a frame drawn a moment after the start.
    fn swatch(&self, ctx: &RenderContext<'_>) -> [Rgb; 6] {
        let mut frame = Frame::new(ctx.layout);
        self.render(&RenderContext { time: 1.3, ..*ctx }, &mut frame);
        let mut keys: Vec<(usize, f32)> = ctx
            .layout
            .leds()
            .filter(|(_, led)| led.row == 1 && matches!(led.kind, LedKind::Key { .. }))
            .map(|(i, led)| (i, led.x))
            .collect();
        keys.sort_by(|a, b| a.1.total_cmp(&b.1));
        std::array::from_fn(|n| {
            let at = if keys.is_empty() {
                0
            } else {
                n * (keys.len() - 1) / 5
            };
            keys.get(at).map_or(Rgb::BLACK, |(i, _)| frame.get(*i))
        })
    }
}

/// Every effect, in display order.
#[must_use]
pub fn all() -> &'static [&'static dyn Effect] {
    effects::ALL
}

/// The effect with an id.
#[must_use]
pub fn find(id: EffectId) -> Option<&'static dyn Effect> {
    all().iter().copied().find(|effect| effect.id() == id)
}
