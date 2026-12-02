// SPDX-License-Identifier: GPL-2.0-or-later
//! Check for, download and install new sidewinder releases.
//!
//! A release is a GitHub release whose tag is `vX.Y.Z` and which carries
//! `sidewinder-vX.Y.Z-<arch>-linux.tar.gz` and `SHA256SUMS`. Installing
//! downloads the tarball, checks its SHA-256 against `SHA256SUMS`, unpacks it
//! and runs the `scripts/install.sh` inside, the same script that installs from
//! source. Nothing here talks to the keyboard.
//!
//! The checksum guards against a damaged or truncated download. It does not
//! guard against someone who can change the release itself, since both files
//! come from the same place.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The GitHub repository releases are published in.
pub const REPOSITORY: &str = "allisonhere/sidewinder";
/// The version of this build.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// How long the release lookup may take.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a download may take.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// The biggest release tarball accepted.
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;
/// The checksum file is a few lines; anything bigger is not one.
const MAX_SUMS: u64 = 64 * 1024;

/// Why an update step failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// GitHub could not be reached or answered with an error.
    #[error("cannot reach the update server: {0}")]
    Network(String),
    /// GitHub's answer was not what the updater expects.
    #[error("unexpected answer from the update server: {0}")]
    Format(String),
    /// The release has no build for this machine.
    #[error("release {tag} has no download for this machine ({wanted})")]
    NoDownload {
        /// The release tag.
        tag: String,
        /// The file name looked for.
        wanted: String,
    },
    /// The download does not match its checksum.
    #[error("the download is damaged: checksum {found} does not match {expected}")]
    Checksum {
        /// What `SHA256SUMS` says.
        expected: String,
        /// What was downloaded.
        found: String,
    },
    /// Unpacking or running the installer failed.
    #[error("install failed: {0}")]
    Install(String),
}

/// A file attached to a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// File name.
    pub name: String,
    /// Where to download it.
    pub url: String,
}

/// A published release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The version, without the `v`.
    pub version: Version,
    /// The tag, for example `v0.2.0`.
    pub tag: String,
    /// The release page.
    pub page: String,
    /// The tarball for this machine and the checksum file, if the release has them.
    pub download: Option<(Asset, Asset)>,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
}

/// The tarball name for `version` on this machine.
#[must_use]
pub fn tarball_name(version: &Version) -> String {
    format!(
        "sidewinder-v{version}-{}-{}.tar.gz",
        std::env::consts::ARCH,
        std::env::consts::OS
    )
}

/// Read a release out of GitHub's JSON.
///
/// # Errors
/// [`Error::Format`] when the text is not a release or its tag is not `vX.Y.Z`.
pub fn parse_release(json: &str) -> Result<Release, Error> {
    let raw: ReleaseJson = serde_json::from_str(json).map_err(|e| Error::Format(e.to_string()))?;
    let version = Version::parse(raw.tag_name.trim_start_matches('v'))
        .map_err(|e| Error::Format(format!("tag `{}`: {e}", raw.tag_name)))?;
    let wanted = tarball_name(&version);
    let find = |name: &str| {
        raw.assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| Asset {
                name: asset.name.clone(),
                url: asset.browser_download_url.clone(),
            })
    };
    let download = find(&wanted).zip(find("SHA256SUMS"));
    Ok(Release {
        version,
        tag: raw.tag_name,
        page: raw.html_url,
        download,
    })
}

/// How this copy of sidewinder was installed, which decides who updates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// In `~/.local/bin`, put there by `install.sh`: the updater may replace it.
    User,
    /// Under `/usr`: the package manager owns it.
    Packaged,
    /// Anywhere else, such as a `target/` directory of a source checkout.
    Source,
}

/// Classify the program at `exe` for a user whose home is `home`.
#[must_use]
pub fn classify(exe: &Path, home: &Path) -> InstallKind {
    if exe.starts_with(home.join(".local/bin")) {
        InstallKind::User
    } else if exe.starts_with("/usr") {
        InstallKind::Packaged
    } else {
        InstallKind::Source
    }
}

/// How the running program was installed.
#[must_use]
pub fn install_kind() -> InstallKind {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    std::env::current_exe().map_or(InstallKind::Source, |exe| classify(&exe, &home))
}

/// The update server. [`Updater::github`] is the real one; tests point it at a
/// local server.
#[derive(Debug, Clone)]
pub struct Updater {
    latest_url: String,
}

impl Updater {
    /// The project's GitHub releases.
    #[must_use]
    pub fn github() -> Self {
        Self::with_latest_url(format!(
            "https://api.github.com/repos/{REPOSITORY}/releases/latest"
        ))
    }

    /// An updater that asks `latest_url` for the newest release.
    #[must_use]
    pub fn with_latest_url(latest_url: String) -> Self {
        Self { latest_url }
    }

    /// The newest release, if it is newer than `current`.
    ///
    /// # Errors
    /// [`Error::Network`] or [`Error::Format`] when the lookup fails.
    pub fn check(&self, current: &Version) -> Result<Option<Release>, Error> {
        let mut response = agent(LOOKUP_TIMEOUT)
            .get(&self.latest_url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| Error::Network(e.to_string()))?;
        let text = response
            .body_mut()
            .with_config()
            .limit(MAX_SUMS * 16)
            .read_to_string()
            .map_err(|e| Error::Network(e.to_string()))?;
        let release = parse_release(&text)?;
        Ok((release.version > *current).then_some(release))
    }

    /// Download, verify and install `release`, then return.
    ///
    /// The running programs are replaced on disk, not stopped; the daemon is
    /// restarted by the installer, the window keeps running its old code until
    /// it is reopened.
    ///
    /// # Errors
    /// Any [`Error`]: no download for this machine, a network failure, a
    /// checksum mismatch, or a failing installer.
    pub fn install(&self, release: &Release) -> Result<(), Error> {
        let (tarball, sums) = release.download.as_ref().ok_or_else(|| Error::NoDownload {
            tag: release.tag.clone(),
            wanted: tarball_name(&release.version),
        })?;
        let work = tempfile::tempdir().map_err(|e| Error::Install(e.to_string()))?;

        let sums_text = String::from_utf8(download(&sums.url, MAX_SUMS)?)
            .map_err(|e| Error::Format(e.to_string()))?;
        let expected = checksum_for(&sums_text, &tarball.name).ok_or_else(|| {
            Error::Format(format!("SHA256SUMS has no entry for {}", tarball.name))
        })?;
        let archive = work.path().join("release.tar.gz");
        let found = download_to(&tarball.url, MAX_DOWNLOAD, &archive)?;
        if !found.eq_ignore_ascii_case(&expected) {
            return Err(Error::Checksum { expected, found });
        }

        let root = work.path().join("unpacked");
        unpack(&archive, &root)?;
        run_installer(&root)
    }
}

/// The hash `SHA256SUMS` lists for `file`.
#[must_use]
pub fn checksum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        // `sha256sum` marks binary files with a leading `*`.
        (name.trim().trim_start_matches('*') == file).then(|| hash.to_owned())
    })
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(format!("sidewinder-update/{CURRENT}"))
        .build()
        .into()
}

/// Download a small file into memory.
fn download(url: &str, limit: u64) -> Result<Vec<u8>, Error> {
    let mut response = agent(LOOKUP_TIMEOUT)
        .get(url)
        .call()
        .map_err(|e| Error::Network(e.to_string()))?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|e| Error::Network(e.to_string()))
}

/// Download `url` into `path`, returning the SHA-256 of what was written.
fn download_to(url: &str, limit: u64, path: &Path) -> Result<String, Error> {
    let mut response = agent(DOWNLOAD_TIMEOUT)
        .get(url)
        .call()
        .map_err(|e| Error::Network(e.to_string()))?;
    let mut reader = response.body_mut().with_config().limit(limit).reader();
    let mut file = std::fs::File::create(path).map_err(|e| Error::Install(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|e| Error::Network(e.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        io::Write::write_all(&mut file, &buffer[..read])
            .map_err(|e| Error::Install(e.to_string()))?;
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn unpack(archive: &Path, into: &Path) -> Result<(), Error> {
    let file = std::fs::File::open(archive).map_err(|e| Error::Install(e.to_string()))?;
    std::fs::create_dir_all(into).map_err(|e| Error::Install(e.to_string()))?;
    tar::Archive::new(flate2::read::GzDecoder::new(file))
        .unpack(into)
        .map_err(|e| Error::Install(format!("cannot unpack the release: {e}")))
}

/// Run `scripts/install.sh` of the single directory in `root`.
fn run_installer(root: &Path) -> Result<(), Error> {
    let top = std::fs::read_dir(root)
        .map_err(|e| Error::Install(e.to_string()))?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.join("scripts/install.sh").is_file())
        .ok_or_else(|| Error::Install("the release has no scripts/install.sh".to_owned()))?;
    let output = Command::new("bash")
        .arg(top.join("scripts/install.sh"))
        .current_dir(&top)
        .output()
        .map_err(|e| Error::Install(format!("cannot run the installer: {e}")))?;
    if output.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if text.is_empty() {
        text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    Err(Error::Install(format!("{}: {text}", output.status)))
}
