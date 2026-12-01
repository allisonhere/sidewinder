// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::{DeviceDef, Rgb};
use sidewinder_engine::{Effect, EffectId, Kind, Settings, Value};

use crate::BackendError;

/// The speed sent for an effect that has no speed parameter (breathing and
/// spectrum cycling here). The old server always sent one; this is its default.
const DEFAULT_SPEED: &str = "50";

/// The OpenRGB command-line arguments that select `settings`' firmware effect
/// on `device`, starting with `--device`. They are the arguments the old Node
/// server sent; [`OpenRgbBackend`](crate::OpenRgbBackend) puts
/// `--noautoconnect` in front.
///
/// Colours are six uppercase hex digits without `#`. The first colour is the
/// effect's `colour` parameter, the second its `colour2`, the speed its
/// `speed` (an effect without one gets 50, as the old server did); unset values resolve to the
/// effect's defaults. Brightness is the
/// settings' percentage, capped at 100.
///
/// The wave's direction parameter is deliberately not sent: the old server
/// never sent it and the OpenRGB mode for it is not verified on this keyboard.
///
/// # Errors
/// [`BackendError::Unsupported`] when the device has no OpenRGB name, or the
/// effect is not a plain firmware effect (software effects and per-key
/// "direct" colours are streamed with `send_frame`).
pub fn firmware_args(device: &DeviceDef, settings: &Settings) -> Result<Vec<String>, BackendError> {
    let name = device.openrgb_name.as_deref().ok_or_else(|| {
        BackendError::Unsupported(format!(
            "device `{}` has no OpenRGB name to select it with",
            device.id
        ))
    })?;
    let effect = settings.effect.effect();
    if effect.kind() != Kind::Firmware
        || effect.accepts_key_overrides()
        || settings.effect == EffectId::DIRECT
    {
        return Err(BackendError::Unsupported(format!(
            "effect `{}` is not sent as a firmware command; stream it as frames",
            settings.effect.as_str()
        )));
    }

    let mut args = vec!["--device".to_owned(), name.to_owned(), "--mode".to_owned()];
    let brightness = settings.brightness.min(100).to_string();
    let primary = || colour(effect, settings, "colour");
    let both = || -> Result<String, BackendError> {
        Ok(format!(
            "{},{}",
            colour(effect, settings, "colour")?,
            colour(effect, settings, "colour2")?
        ))
    };
    let speed = || {
        if effect.params().iter().any(|spec| spec.id == "speed") {
            number(effect, settings, "speed")
        } else {
            Ok(DEFAULT_SPEED.to_owned())
        }
    };
    let mut push = |parts: &[&str]| args.extend(parts.iter().map(|part| (*part).to_owned()));
    match settings.effect {
        EffectId::STATIC => push(&[
            "static",
            "--color",
            &primary()?,
            "--brightness",
            &brightness,
        ]),
        EffectId::BREATHING => push(&[
            "breathing",
            "--color",
            &both()?,
            "--brightness",
            &brightness,
            "--speed",
            &speed()?,
        ]),
        EffectId::SPECTRUM => push(&[
            "spectrum cycle",
            "--brightness",
            &brightness,
            "--speed",
            &speed()?,
        ]),
        EffectId::WAVE => push(&["wave", "--brightness", &brightness, "--speed", &speed()?]),
        EffectId::REACTIVE => push(&[
            "reactive",
            "--color",
            &primary()?,
            "--brightness",
            &brightness,
            "--speed",
            &speed()?,
        ]),
        EffectId::STARLIGHT => push(&[
            "starlight",
            "--color",
            &both()?,
            "--brightness",
            &brightness,
            "--speed",
            &speed()?,
        ]),
        other => {
            return Err(BackendError::Unsupported(format!(
                "effect `{}` has no OpenRGB mode",
                other.as_str()
            )));
        }
    }
    Ok(args)
}

/// The stored or default value of parameter `id` of `effect`.
fn value(effect: &dyn Effect, settings: &Settings, id: &str) -> Result<Value, BackendError> {
    let spec = effect
        .params()
        .iter()
        .find(|spec| spec.id == id)
        .ok_or_else(|| {
            BackendError::Unsupported(format!(
                "effect `{}` has no `{id}` parameter",
                effect.id().as_str()
            ))
        })?;
    Ok(settings.params.value(spec))
}

fn colour(effect: &dyn Effect, settings: &Settings, id: &str) -> Result<String, BackendError> {
    match value(effect, settings, id)? {
        Value::Colour(Rgb { r, g, b }) => Ok(format!("{r:02X}{g:02X}{b:02X}")),
        _ => Err(BackendError::Unsupported(format!(
            "parameter `{id}` is not a colour"
        ))),
    }
}

fn number(effect: &dyn Effect, settings: &Settings, id: &str) -> Result<String, BackendError> {
    match value(effect, settings, id)? {
        Value::Int(n) => Ok(n.to_string()),
        _ => Err(BackendError::Unsupported(format!(
            "parameter `{id}` is not a number"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use sidewinder_engine::Params;

    use super::*;

    fn device() -> DeviceDef {
        sidewinder_devices::builtin()[0].clone()
    }

    fn settings(effect: EffectId, brightness: u8, params: &[(&'static str, Value)]) -> Settings {
        let mut stored = Params::new();
        for (id, value) in params {
            stored.set(id, value.clone());
        }
        Settings {
            effect,
            params: stored,
            brightness,
        }
    }

    fn args(settings: &Settings) -> Vec<String> {
        firmware_args(&device(), settings).unwrap()
    }

    fn expected(rest: &[&str]) -> Vec<String> {
        ["--device", "Blackwidow V4 Pro 75%"]
            .iter()
            .chain(rest)
            .map(|s| (*s).to_owned())
            .collect()
    }

    const TEAL: Value = Value::Colour(Rgb::new(0x0a, 0xbc, 0xde));
    const PINK: Value = Value::Colour(Rgb::new(0xff, 0x00, 0x7f));

    #[test]
    fn every_firmware_effect_maps_to_the_arguments_the_old_server_sent() {
        let both = [
            ("colour", TEAL),
            ("colour2", PINK),
            ("speed", Value::Int(70)),
        ];
        let table: [(EffectId, Vec<String>); 6] = [
            (
                EffectId::STATIC,
                expected(&[
                    "--mode",
                    "static",
                    "--color",
                    "0ABCDE",
                    "--brightness",
                    "80",
                ]),
            ),
            (
                EffectId::BREATHING,
                expected(&[
                    "--mode",
                    "breathing",
                    "--color",
                    "0ABCDE,FF007F",
                    "--brightness",
                    "80",
                    "--speed",
                    "50",
                ]),
            ),
            (
                EffectId::SPECTRUM,
                expected(&[
                    "--mode",
                    "spectrum cycle",
                    "--brightness",
                    "80",
                    "--speed",
                    "50",
                ]),
            ),
            (
                EffectId::WAVE,
                expected(&["--mode", "wave", "--brightness", "80", "--speed", "70"]),
            ),
            (
                EffectId::REACTIVE,
                expected(&[
                    "--mode",
                    "reactive",
                    "--color",
                    "0ABCDE",
                    "--brightness",
                    "80",
                    "--speed",
                    "70",
                ]),
            ),
            (
                EffectId::STARLIGHT,
                expected(&[
                    "--mode",
                    "starlight",
                    "--color",
                    "0ABCDE,FF007F",
                    "--brightness",
                    "80",
                    "--speed",
                    "70",
                ]),
            ),
        ];
        for (effect, want) in table {
            assert_eq!(args(&settings(effect, 80, &both)), want, "{effect:?}");
        }
    }

    #[test]
    fn unset_parameters_use_the_effect_defaults() {
        // Defaults: #00aaff, #ff375f, speed 50.
        assert_eq!(
            args(&settings(EffectId::STATIC, 65, &[])),
            expected(&[
                "--mode",
                "static",
                "--color",
                "00AAFF",
                "--brightness",
                "65"
            ])
        );
        assert_eq!(
            args(&settings(EffectId::STARLIGHT, 65, &[])),
            expected(&[
                "--mode",
                "starlight",
                "--color",
                "00AAFF,FF375F",
                "--brightness",
                "65",
                "--speed",
                "50",
            ])
        );
    }

    #[test]
    fn a_speed_outside_the_slider_range_is_clamped_like_everywhere_else() {
        let wave = settings(EffectId::WAVE, 65, &[("speed", Value::Int(900))]);
        assert_eq!(args(&wave)[7], "100");
    }

    #[test]
    fn the_wave_direction_is_never_sent() {
        let wave = settings(EffectId::WAVE, 65, &[("direction", Value::Choice("left"))]);
        assert_eq!(args(&wave), args(&settings(EffectId::WAVE, 65, &[])));
    }

    #[test]
    fn brightness_is_passed_through_and_capped_at_one_hundred() {
        for (given, sent) in [(35, "35"), (100, "100"), (255, "100")] {
            let static_ = settings(EffectId::STATIC, given, &[]);
            assert_eq!(args(&static_).last().unwrap(), sent);
        }
    }

    #[test]
    fn colour_text_is_six_uppercase_digits_with_leading_zeros_and_no_hash() {
        let dark_blue = [("colour", Value::Colour(Rgb::new(0, 1, 0x0f)))];
        assert_eq!(
            args(&settings(EffectId::STATIC, 65, &dark_blue))[5],
            "00010F"
        );
    }

    #[test]
    fn software_and_per_key_effects_are_unsupported() {
        for effect in [EffectId::VERTICAL_RAINBOW, EffectId::DIRECT] {
            assert!(
                matches!(
                    firmware_args(&device(), &settings(effect, 65, &[])),
                    Err(BackendError::Unsupported(_))
                ),
                "{effect:?}"
            );
        }
    }

    #[test]
    fn a_device_without_an_openrgb_name_is_unsupported() {
        let mut nameless = device();
        nameless.openrgb_name = None;
        assert!(matches!(
            firmware_args(&nameless, &Settings::default()),
            Err(BackendError::Unsupported(_))
        ));
    }
}
