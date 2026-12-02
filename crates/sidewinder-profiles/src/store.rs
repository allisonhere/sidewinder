// SPDX-License-Identifier: GPL-2.0-or-later
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sidewinder_ipc::ProfileWire;

use crate::collection::{Collection, Profile};

/// The file format version this crate reads and writes.
const VERSION: u32 = 1;

/// Why a profile operation failed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// A file could not be read or written.
    #[error("{0}")]
    Io(String),
    /// The profiles file exists but cannot be understood. It has not been
    /// touched.
    #[error("{} is not a usable profiles file ({why}); it was left as it is", path.display())]
    Corrupt {
        /// The file.
        path: PathBuf,
        /// What is wrong with it.
        why: String,
    },
    /// A profile or collection breaks a rule.
    #[error("{0}")]
    Invalid(String),
    /// The last remaining profile cannot be removed.
    #[error("The last profile cannot be removed.")]
    LastProfile,
}

#[derive(Serialize, Deserialize)]
struct FileWire {
    version: u32,
    #[serde(default)]
    active: Option<String>,
    profiles: Vec<ProfileWire>,
}

/// A profiles file on disk.
#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
    /// The last load skipped a profile it could not read. The next save keeps
    /// the file as it was before overwriting it.
    lossy: Arc<AtomicBool>,
}

/// `<config home>/<app>/profiles.json`, where the config home is
/// `xdg_config_home` if it is set and not empty, else `$home/.config`.
pub(crate) fn config_file(xdg_config_home: Option<&str>, home: Option<&str>, app: &str) -> PathBuf {
    let base = match xdg_config_home.filter(|v| !v.is_empty()) {
        Some(xdg) => PathBuf::from(xdg),
        None => PathBuf::from(home.unwrap_or("")).join(".config"),
    };
    base.join(app).join("profiles.json")
}

impl Store {
    /// A store backed by the file at `path`. Nothing is read or created yet.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lossy: Arc::default(),
        }
    }

    /// `$XDG_CONFIG_HOME/sidewinder/profiles.json`, else
    /// `$HOME/.config/sidewinder/profiles.json`.
    #[must_use]
    pub fn default_path() -> PathBuf {
        config_file(
            std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
            std::env::var("HOME").ok().as_deref(),
            "sidewinder",
        )
    }

    /// The file this store reads and writes.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read the collection. A missing file gives [`Collection::seeded`] and
    /// writes nothing. Profiles are sanitised (see [`Collection`]); a profile
    /// whose effect or parameters cannot be read is skipped, and the next
    /// [`save`](Self::save) first copies the file to `<name>.unreadable-<time>.bak`.
    ///
    /// # Errors
    /// [`StoreError::Corrupt`] if the file is empty, is not valid JSON of the
    /// expected shape, or has another `version`; the file is never modified.
    /// [`StoreError::Io`] if it cannot be read. [`StoreError::Invalid`] if no
    /// usable profile remains.
    pub fn load(&self) -> Result<Collection, StoreError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Collection::seeded());
            }
            Err(e) => return Err(io_error("read", &self.path, &e)),
        };
        let corrupt = |why: String| StoreError::Corrupt {
            path: self.path.clone(),
            why,
        };
        let json: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| corrupt(e.to_string()))?;
        match json.get("version").and_then(serde_json::Value::as_u64) {
            Some(v) if v == u64::from(VERSION) => {}
            Some(v) => return Err(corrupt(format!("unknown version {v}"))),
            None => return Err(corrupt("no version".into())),
        }
        let file: FileWire = serde_json::from_value(json).map_err(|e| corrupt(e.to_string()))?;
        let total = file.profiles.len();
        let profiles: Vec<Profile> = file
            .profiles
            .into_iter()
            .filter_map(|wire| {
                Some(Profile {
                    settings: wire.settings.into_settings().ok()?,
                    overrides: wire.overrides.into_overrides().ok()?,
                    id: wire.id,
                    name: wire.name,
                })
            })
            .collect();
        self.lossy.store(profiles.len() < total, Ordering::Release);
        Collection::tidy(profiles, file.active)
    }

    /// Write the collection atomically: a sibling temporary file is written
    /// and synced, then renamed over the target, so the file is always either
    /// the old or the new content. Parent directories are created.
    ///
    /// # Errors
    /// [`StoreError::Io`] if any step fails; the target is then unchanged.
    pub fn save(&self, collection: &Collection) -> Result<(), StoreError> {
        let file = FileWire {
            version: VERSION,
            active: collection.active.clone(),
            profiles: collection.to_wire(),
        };
        let mut text = serde_json::to_string_pretty(&file)
            .map_err(|e| StoreError::Io(format!("Could not encode profiles: {e}")))?;
        text.push('\n');

        let dir = self.path.parent().filter(|d| !d.as_os_str().is_empty());
        if let Some(dir) = dir {
            fs::create_dir_all(dir).map_err(|e| io_error("create", dir, &e))?;
        }
        if self.lossy.load(Ordering::Acquire) && self.path.exists() {
            // The file holds a profile this version could not read. Saving would
            // drop it for good, so keep the file as it is first.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let mut kept = self.path.file_name().unwrap_or_default().to_os_string();
            kept.push(format!(".unreadable-{stamp}.bak"));
            let kept = self.path.with_file_name(kept);
            fs::copy(&self.path, &kept).map_err(|e| io_error("back up", &kept, &e))?;
            self.lossy.store(false, Ordering::Release);
        }
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".tmp-{}", std::process::id()));
        let temp = self.path.with_file_name(name);
        let result = (|| {
            let mut out = fs::File::create(&temp)?;
            out.write_all(text.as_bytes())?;
            out.sync_all()?;
            fs::rename(&temp, &self.path)
        })();
        result.map_err(|e| {
            let _ = fs::remove_file(&temp);
            io_error("write", &self.path, &e)
        })
    }
}

pub(crate) fn io_error(action: &str, path: &Path, e: &std::io::Error) -> StoreError {
    StoreError::Io(format!("Could not {action} {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidewinder_core::{Rgb, Side};
    use sidewinder_engine::{EffectId, Value};

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("nested/profiles.json"));
        (dir, store)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn save_then_load_round_trips_including_overrides() {
        let (_dir, store) = store();
        let mut c = Collection::seeded();
        c.active = Some("focus".into());
        let mut p = c.find("daily").unwrap().clone();
        p.id = "painted".into();
        p.name = "Painted".into();
        p.settings.effect = EffectId::DIRECT;
        p.settings
            .params
            .set("colour", Value::Colour(Rgb::new(1, 2, 3)));
        p.overrides.keys.insert((2, 5), Rgb::new(9, 8, 7));
        p.overrides
            .underglow
            .insert((Side::Right, 3), Rgb::new(4, 5, 6));
        c.upsert(p).unwrap();
        store.save(&c).unwrap();
        assert_eq!(store.load().unwrap(), c);
        let text = fs::read_to_string(store.path()).unwrap();
        assert!(text.ends_with("}\n"));
        assert!(text.contains("\"version\": 1"));
    }

    #[test]
    fn a_missing_file_is_seeded_and_nothing_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("sub/profiles.json"));
        assert_eq!(store.load().unwrap(), Collection::seeded());
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn unreadable_files_are_corrupt_and_left_untouched() {
        let cases: [&[u8]; 6] = [
            b"",
            b"  \n",
            b"{ not json",
            br#"{"version": 2, "active": null, "profiles": []}"#,
            br#"{"active": null, "profiles": []}"#,
            br#"{"version": 1, "profiles": "x"}"#,
        ];
        for bytes in cases {
            let (_dir, store) = store();
            fs::create_dir_all(store.path().parent().unwrap()).unwrap();
            fs::write(store.path(), bytes).unwrap();
            assert!(
                matches!(store.load(), Err(StoreError::Corrupt { .. })),
                "{}",
                String::from_utf8_lossy(bytes)
            );
            assert_eq!(fs::read(store.path()).unwrap(), bytes);
        }
    }

    fn write_json(store: &Store, json: &str) {
        fs::create_dir_all(store.path().parent().unwrap()).unwrap();
        fs::write(store.path(), json).unwrap();
    }

    #[test]
    fn unsafe_stored_values_are_sanitised_on_load() {
        let (_dir, store) = store();
        write_json(
            &store,
            r##"{"version":1,"active":"a","profiles":[
              {"id":"a","name":"A","settings":{"effect":"static","brightness":10,
                "params":{"colour":"#000000"}},
               "overrides":{"keys":{"1,1":"#000000","1,2":"#ffffff"},"underglow":{"left:0":"#000000"}}}]}"##,
        );
        let c = store.load().unwrap();
        let p = &c.profiles[0];
        assert_eq!(p.settings.brightness, 35);
        assert_eq!(
            p.settings.params.get("colour"),
            Some(&Value::Colour(Rgb::new(0, 170, 255)))
        );
        assert_eq!(p.overrides.keys.len(), 1);
        assert!(p.overrides.underglow.is_empty());
    }

    #[test]
    fn duplicate_ids_blank_names_unknown_effects_and_stale_active_are_handled() {
        let (_dir, store) = store();
        let profile = |id: &str, name: &str, effect: &str| {
            format!(
                r#"{{"id":"{id}","name":"{name}","settings":{{"effect":"{effect}","brightness":50}}}}"#
            )
        };
        write_json(
            &store,
            &format!(
                r#"{{"version":1,"active":"gone","profiles":[{},{},{}]}}"#,
                profile("x", "One", "static"),
                profile("y", "Skipped", "no-such-effect"),
                profile("x", " ", "wave"),
            ),
        );
        let c = store.load().unwrap();
        let ids: Vec<_> = c.profiles.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["x", "x-2"]);
        assert_eq!(c.profiles[1].name, "Profile 2");
        assert_eq!(c.active, None);
    }

    #[test]
    fn a_file_with_only_unknown_effects_is_invalid() {
        let (_dir, store) = store();
        write_json(
            &store,
            r#"{"version":1,"profiles":[{"id":"a","name":"A","settings":{"effect":"zzz","brightness":50}}]}"#,
        );
        assert!(matches!(store.load(), Err(StoreError::Invalid(_))));
    }

    #[test]
    fn save_replaces_an_existing_file_and_leaves_no_temp_file() {
        let (_dir, store) = store();
        write_json(&store, "old contents");
        let mut c = Collection::seeded();
        store.save(&c).unwrap();
        c.remove("daily").unwrap();
        store.save(&c).unwrap();
        assert_eq!(store.load().unwrap(), c);
        assert_eq!(names(store.path().parent().unwrap()), ["profiles.json"]);
    }

    #[test]
    fn a_failed_save_keeps_the_old_file() {
        let (_dir, store) = store();
        store.save(&Collection::seeded()).unwrap();
        let before = fs::read(store.path()).unwrap();
        // Make the temp path unusable: a directory squats on its name.
        let temp = store
            .path()
            .with_file_name(format!("profiles.json.tmp-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();
        assert!(matches!(
            store.save(&Collection::seeded()),
            Err(StoreError::Io(_))
        ));
        assert_eq!(fs::read(store.path()).unwrap(), before);
    }

    #[test]
    fn config_paths_prefer_xdg_then_home() {
        assert_eq!(
            config_file(Some("/x"), Some("/h"), "sidewinder"),
            PathBuf::from("/x/sidewinder/profiles.json")
        );
        assert_eq!(
            config_file(Some(""), Some("/h"), "sidewinder"),
            PathBuf::from("/h/.config/sidewinder/profiles.json")
        );
        assert_eq!(
            config_file(None, Some("/h"), "razer-keyboard-ui"),
            PathBuf::from("/h/.config/razer-keyboard-ui/profiles.json")
        );
    }

    #[test]
    fn saving_after_a_load_that_skipped_a_profile_keeps_the_original_file_once() {
        let (dir, store) = store();
        let nested = dir.path().join("nested");
        fs::create_dir_all(&nested).unwrap();
        let text = r#"{"version":1,"active":null,"profiles":[
            {"id":"ok","name":"Ok","settings":{"effect":"static","brightness":60}},
            {"id":"future","name":"Future","settings":{"effect":"hologram","brightness":60}}]}"#;
        fs::write(store.path(), text).unwrap();

        let loaded = store.load().unwrap();
        assert_eq!(loaded.profiles.len(), 1, "the unreadable one is skipped");
        store.save(&loaded).unwrap();
        store.save(&loaded).unwrap();

        let backups: Vec<_> = fs::read_dir(&nested)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".unreadable-"))
            .collect();
        assert_eq!(backups.len(), 1, "one backup, however often it is saved");
        assert_eq!(fs::read_to_string(backups[0].path()).unwrap(), text);
        assert!(
            !fs::read_to_string(store.path())
                .unwrap()
                .contains("hologram")
        );
    }

    #[test]
    fn a_clean_load_makes_no_backup() {
        let (dir, store) = store();
        store.save(&Collection::seeded()).unwrap();
        let loaded = store.load().unwrap();
        store.save(&loaded).unwrap();
        let count = fs::read_dir(dir.path().join("nested")).unwrap().count();
        assert_eq!(count, 1, "only profiles.json");
    }
}
