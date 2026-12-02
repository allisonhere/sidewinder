// SPDX-License-Identifier: GPL-2.0-or-later
use sidewinder_core::Rgb;
use sidewinder_engine::{EffectId, Overrides, Params, Settings, Value, check, sanitize};
use sidewinder_ipc::{OverridesWire, ProfileWire, SettingsWire};

use crate::store::StoreError;

/// The longest profile name, in characters.
/// The most profiles kept. With painted keys they must all fit one reply of the
/// protocol ([`sidewinder_ipc::MAX_LINE`]).
pub const MAX_PROFILES: usize = 100;

const MAX_NAME_CHARS: usize = 40;

/// One saved look: an effect with its settings, plus painted keys and
/// underglow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Stable id: lower-case letters, digits and `-`.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// Effect, parameters and brightness.
    pub settings: Settings,
    /// Painted keys and custom underglow.
    pub overrides: Overrides,
}

impl Profile {
    /// The wire form, as stored in files and sent over the socket.
    #[must_use]
    pub fn to_wire(&self) -> ProfileWire {
        ProfileWire {
            id: self.id.clone(),
            name: self.name.clone(),
            settings: SettingsWire::from_settings(&self.settings),
            overrides: OverridesWire::from_overrides(&self.overrides),
        }
    }
}

/// Profiles in display order, and the id of the active one, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// The profiles. Never empty when it comes from [`crate::Store::load`].
    pub profiles: Vec<Profile>,
    /// Id of the profile last applied, if it still exists.
    pub active: Option<String>,
}

fn seed(
    id: &str,
    name: &str,
    effect: EffectId,
    brightness: u8,
    values: &[(&'static str, Value)],
) -> Profile {
    let mut params = Params::new();
    for (key, value) in values {
        params.set(key, value.clone());
    }
    Profile {
        id: id.to_owned(),
        name: name.to_owned(),
        settings: canonical(Settings {
            effect,
            params,
            brightness,
        }),
        overrides: Overrides::default(),
    }
}

/// Settings with exactly the parameters the effect declares, stored or
/// default, so that a collection compares equal after a save and load.
pub(crate) fn canonical(settings: Settings) -> Settings {
    let wire = SettingsWire::from_settings(&settings);
    match wire.into_settings() {
        Ok(canonical) => canonical,
        // Unreachable for a registered effect: the wire form was just made
        // from valid values. Keep the input rather than lose the profile.
        Err(_) => settings,
    }
}

impl Collection {
    /// The four default profiles, none active. Mirrors the old app's
    /// defaults; "Night Desk" is at the brightness floor (35) rather than its
    /// historical 28, which is below it.
    #[must_use]
    pub fn seeded() -> Self {
        let colour =
            |hex: &str| Value::Colour(hex.parse::<Rgb>().expect("seed colours are valid hex"));
        Self {
            profiles: vec![
                seed(
                    "daily",
                    "Allie Daily",
                    EffectId::STATIC,
                    72,
                    &[("colour", colour("#00d5ff"))],
                ),
                seed(
                    "night",
                    "Night Desk",
                    EffectId::BREATHING,
                    35,
                    &[
                        ("colour", colour("#a78bfa")),
                        ("colour2", colour("#ff375f")),
                    ],
                ),
                seed(
                    "focus",
                    "Focus Wave",
                    EffectId::WAVE,
                    55,
                    &[("speed", Value::Int(56))],
                ),
                seed("rainbow", "Allie's Rainbow", EffectId::SPECTRUM, 100, &[]),
            ],
            active: None,
        }
    }

    /// The profile whose id is exactly `id_or_name`, else the one whose name
    /// equals it ignoring case.
    #[must_use]
    pub fn find(&self, id_or_name: &str) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.id == id_or_name)
            .or_else(|| {
                self.profiles
                    .iter()
                    .find(|p| p.name.to_lowercase() == id_or_name.to_lowercase())
            })
    }

    /// Replace the profile with the same id, or append. The profile is
    /// validated first and the collection is unchanged on error.
    ///
    /// # Errors
    /// [`StoreError::Invalid`] for an empty or over-long name, a name used by
    /// another profile (ignoring case), an id that is empty or has characters
    /// other than `a-z`, `0-9` and `-`, settings that break the safety rules, or
    /// a new profile when [`MAX_PROFILES`] are kept already.
    pub fn upsert(&mut self, mut profile: Profile) -> Result<(), StoreError> {
        let name = profile.name.trim();
        if name.is_empty() {
            return Err(StoreError::Invalid("The profile name is empty.".into()));
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(StoreError::Invalid(format!(
                "The profile name is longer than {MAX_NAME_CHARS} characters."
            )));
        }
        if !valid_id(&profile.id) {
            return Err(StoreError::Invalid(format!(
                "`{}` is not a valid profile id; use lower-case letters, digits and `-`.",
                profile.id
            )));
        }
        check(&profile.settings, &profile.overrides)
            .map_err(|violation| StoreError::Invalid(violation.to_string()))?;
        let lower = name.to_lowercase();
        if self
            .profiles
            .iter()
            .any(|p| p.id != profile.id && p.name.to_lowercase() == lower)
        {
            return Err(StoreError::Invalid(format!(
                "Another profile is already named \"{name}\"."
            )));
        }
        profile.name = name.to_owned();
        profile.settings = canonical(profile.settings);
        if let Some(slot) = self.profiles.iter_mut().find(|p| p.id == profile.id) {
            *slot = profile;
        } else if self.profiles.len() >= MAX_PROFILES {
            return Err(StoreError::Invalid(format!(
                "You can keep up to {MAX_PROFILES} profiles. Delete one first."
            )));
        } else {
            self.profiles.push(profile);
        }
        Ok(())
    }

    /// Delete the profile with `id`. If it was active, nothing is active
    /// afterwards.
    ///
    /// # Errors
    /// [`StoreError::LastProfile`] if it is the only profile left.
    /// [`StoreError::Invalid`] if no profile has that id.
    pub fn remove(&mut self, id: &str) -> Result<(), StoreError> {
        let index = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| StoreError::Invalid(format!("No profile has the id `{id}`.")))?;
        if self.profiles.len() == 1 {
            return Err(StoreError::LastProfile);
        }
        self.profiles.remove(index);
        if self.active.as_deref() == Some(id) {
            self.active = None;
        }
        Ok(())
    }

    /// The profiles in wire form.
    #[must_use]
    pub fn to_wire(&self) -> Vec<ProfileWire> {
        self.profiles.iter().map(Profile::to_wire).collect()
    }

    /// Turn profiles of unknown quality into a safe collection: ids made
    /// valid and unique, blank names replaced by `Profile N`, settings
    /// sanitised, and `active` dropped unless it names a profile.
    ///
    /// # Errors
    /// [`StoreError::Invalid`] if there are no profiles.
    pub(crate) fn tidy(profiles: Vec<Profile>, active: Option<String>) -> Result<Self, StoreError> {
        if profiles.is_empty() {
            return Err(StoreError::Invalid("There are no usable profiles.".into()));
        }
        let mut out: Vec<Profile> = Vec::with_capacity(profiles.len());
        for (index, mut profile) in profiles.into_iter().enumerate() {
            let position = index + 1;
            let mut base = slug(&profile.id);
            if base.is_empty() {
                base = slug(&profile.name);
            }
            if base.is_empty() {
                base = format!("profile-{position}");
            }
            let mut id = base.clone();
            let mut n = 2;
            while out.iter().any(|p| p.id == id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            profile.id = id;
            let name = profile.name.trim();
            profile.name = if name.is_empty() {
                format!("Profile {position}")
            } else {
                name.to_owned()
            };
            sanitize(&mut profile.settings, &mut profile.overrides);
            profile.settings = canonical(profile.settings);
            out.push(profile);
        }
        let active = active.filter(|id| out.iter().any(|p| &p.id == id));
        Ok(Self {
            profiles: out,
            active,
        })
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Lower-case `text`, turn runs of other characters into one `-`, trim `-`.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str, name: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            settings: Settings::default(),
            overrides: Overrides::default(),
        }
    }

    fn invalid(result: Result<(), StoreError>) -> String {
        match result {
            Err(StoreError::Invalid(why)) => why,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_collection_stops_growing_at_the_cap_but_existing_profiles_can_still_change() {
        let mut c = Collection::seeded();
        for n in 0..(MAX_PROFILES - c.profiles.len()) {
            c.upsert(profile(&format!("p{n}"), &format!("Profile {n}")))
                .unwrap();
        }
        assert_eq!(c.profiles.len(), MAX_PROFILES);
        let why = invalid(c.upsert(profile("one-more", "One more")));
        assert!(why.contains("100"), "{why}");
        assert_eq!(c.profiles.len(), MAX_PROFILES);
        c.upsert(profile("p0", "Renamed")).unwrap();
        assert_eq!(c.find("p0").unwrap().name, "Renamed");
    }

    #[test]
    fn seeded_has_the_four_defaults_and_night_is_at_the_floor() {
        let c = Collection::seeded();
        let ids: Vec<_> = c.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["daily", "night", "focus", "rainbow"]);
        assert_eq!(c.active, None);
        assert_eq!(c.find("night").unwrap().settings.brightness, 35);
        assert_eq!(
            c.find("night").unwrap().settings.effect,
            EffectId::BREATHING
        );
        assert_eq!(c.find("rainbow").unwrap().name, "Allie's Rainbow");
        for p in &c.profiles {
            assert_eq!(check(&p.settings, &p.overrides), Ok(()));
        }
    }

    #[test]
    fn upsert_rejects_bad_profiles_and_leaves_the_collection_alone() {
        let mut c = Collection::seeded();
        let before = c.clone();
        assert!(invalid(c.upsert(profile("x", "   "))).contains("empty"));
        assert!(invalid(c.upsert(profile("x", &"a".repeat(41)))).contains("40"));
        c.upsert(profile("x", &"a".repeat(40))).unwrap();
        c.remove("x").unwrap();
        for bad in ["", "Has Caps", "under_score", "é"] {
            assert!(
                invalid(c.upsert(profile(bad, "Fine"))).contains("id"),
                "{bad}"
            );
        }
        let mut dim = profile("dim", "Dim");
        dim.settings.brightness = 20;
        assert!(invalid(c.upsert(dim)).contains("20%"));
        assert!(invalid(c.upsert(profile("new", "night desk"))).contains("already"));
        assert_eq!(c, before);
    }

    #[test]
    fn a_profile_may_keep_its_own_name_with_different_case() {
        let mut c = Collection::seeded();
        let mut p = c.find("night").unwrap().clone();
        p.name = "NIGHT DESK".into();
        c.upsert(p).unwrap();
        assert_eq!(c.profiles.len(), 4);
        assert_eq!(c.profiles[1].name, "NIGHT DESK");
    }

    #[test]
    fn upsert_appends_new_ids() {
        let mut c = Collection::seeded();
        c.upsert(profile("extra", "Extra")).unwrap();
        assert_eq!(c.profiles.last().unwrap().id, "extra");
    }

    #[test]
    fn remove_refuses_the_last_profile_and_clears_active() {
        let mut c = Collection::seeded();
        c.active = Some("focus".into());
        c.remove("focus").unwrap();
        assert_eq!(c.active, None);
        c.active = Some("daily".into());
        c.remove("night").unwrap();
        assert_eq!(c.active.as_deref(), Some("daily"));
        c.remove("rainbow").unwrap();
        assert!(matches!(c.remove("daily"), Err(StoreError::LastProfile)));
        assert_eq!(c.profiles.len(), 1);
    }

    #[test]
    fn find_prefers_id_then_matches_name_ignoring_case() {
        let mut c = Collection::seeded();
        assert_eq!(c.find("focus wave").unwrap().id, "focus");
        assert_eq!(c.find("ALLIE'S RAINBOW").unwrap().id, "rainbow");
        // A profile whose name equals another's id loses to the id match.
        c.profiles[0].name = "night".into();
        assert_eq!(c.find("night").unwrap().id, "night");
        assert!(c.find("nope").is_none());
    }

    #[test]
    fn tidy_fixes_ids_names_and_active() {
        let mut a = profile("Same", "");
        a.settings.brightness = 10;
        let b = profile("same", "B");
        let c = profile("", "Hello World!");
        let d = profile("---", "");
        let out = Collection::tidy(vec![a, b, c, d], Some("same-2".into())).unwrap();
        let ids: Vec<_> = out.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["same", "same-2", "hello-world", "profile-4"]);
        assert_eq!(out.profiles[0].name, "Profile 1");
        assert_eq!(out.profiles[0].settings.brightness, 35);
        assert_eq!(out.active.as_deref(), Some("same-2"));
        let gone = Collection::tidy(vec![profile("a", "A")], Some("zzz".into())).unwrap();
        assert_eq!(gone.active, None);
        assert!(Collection::tidy(vec![], None).is_err());
    }
}
