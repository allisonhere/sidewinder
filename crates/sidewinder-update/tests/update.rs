// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use semver::Version;
use sha2::{Digest, Sha256};
use sidewinder_update::{
    Error, InstallKind, Updater, checksum_for, classify, parse_release, tarball_name,
};

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

/// A release's JSON for `tag` with the assets this machine needs.
fn release_json(base: &str, tag: &str, with_assets: bool) -> String {
    let version = v(tag.trim_start_matches('v'));
    let tarball = tarball_name(&version);
    let assets = if with_assets {
        format!(
            r#"[{{"name":"{tarball}","browser_download_url":"{base}/{tarball}"}},
                {{"name":"SHA256SUMS","browser_download_url":"{base}/SHA256SUMS"}}]"#
        )
    } else {
        "[]".to_owned()
    };
    format!(r#"{{"tag_name":"{tag}","html_url":"{base}/page","assets":{assets}}}"#)
}

/// A gzip tarball with `top/scripts/install.sh` running `script`.
fn tarball_with_installer(top: &str, script: &str) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(script.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    builder
        .append_data(
            &mut header,
            format!("{top}/scripts/install.sh"),
            script.as_bytes(),
        )
        .unwrap();
    let tar_bytes = builder.into_inner().unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(&tar_bytes).unwrap();
    encoder.finish().unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Serve `routes` (path to body) on a local port until the process ends.
fn serve(routes: HashMap<String, Vec<u8>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let routes = Arc::new(routes);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let routes = Arc::clone(&routes);
            thread::spawn(move || {
                let mut stream = stream.unwrap();
                let mut request = [0_u8; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let text = String::from_utf8_lossy(&request[..read]);
                let path = text.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (status, body) = match routes.get(&path) {
                    Some(body) => ("200 OK", body.as_slice()),
                    None => ("404 Not Found", b"missing".as_slice()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            });
        }
    });
    base
}

#[test]
fn a_release_with_both_files_is_installable() {
    let json = release_json("https://example.test", "v0.2.0", true);
    let release = parse_release(&json).unwrap();
    assert_eq!(release.version, v("0.2.0"));
    assert_eq!(release.tag, "v0.2.0");
    let (tarball, sums) = release.download.unwrap();
    assert_eq!(tarball.name, tarball_name(&v("0.2.0")));
    assert_eq!(sums.name, "SHA256SUMS");
}

#[test]
fn a_release_without_a_build_for_this_machine_is_still_reported() {
    let json = release_json("https://example.test", "v0.2.0", false);
    assert!(parse_release(&json).unwrap().download.is_none());
}

#[test]
fn a_tag_that_is_not_a_version_is_rejected() {
    let json = release_json("https://example.test", "v0.2.0", true).replace("v0.2.0", "nightly");
    assert!(matches!(parse_release(&json), Err(Error::Format(_))));
}

#[test]
fn checksums_are_found_by_file_name() {
    let sums = "aaa  other.tar.gz\nbbb *sidewinder.tar.gz\n";
    assert_eq!(
        checksum_for(sums, "sidewinder.tar.gz").as_deref(),
        Some("bbb")
    );
    assert_eq!(checksum_for(sums, "missing"), None);
}

#[test]
fn the_install_location_decides_who_updates() {
    let home = Path::new("/home/a");
    assert_eq!(
        classify(Path::new("/home/a/.local/bin/sidewinder-ui"), home),
        InstallKind::User
    );
    assert_eq!(
        classify(Path::new("/usr/bin/sidewinder-ui"), home),
        InstallKind::Packaged
    );
    assert_eq!(
        classify(
            Path::new("/home/a/src/sidewinder/target/release/sidewinder-ui"),
            home
        ),
        InstallKind::Source
    );
}

#[test]
fn only_a_newer_release_is_offered() {
    let json = release_json("http://unused", "v0.2.0", true);
    let base = serve(HashMap::from([("/latest".to_owned(), json.into_bytes())]));
    let updater = Updater::with_latest_url(format!("{base}/latest"));
    assert_eq!(
        updater.check(&v("0.1.0")).unwrap().unwrap().version,
        v("0.2.0")
    );
    assert!(updater.check(&v("0.2.0")).unwrap().is_none());
    assert!(updater.check(&v("0.3.0")).unwrap().is_none());
}

#[test]
fn a_failed_lookup_is_a_network_error() {
    let base = serve(HashMap::new());
    let updater = Updater::with_latest_url(format!("{base}/latest"));
    assert!(matches!(updater.check(&v("0.1.0")), Err(Error::Network(_))));
}

/// Serve release 0.2.0 whose installer writes `marker` and whose tarball hash
/// in SHA256SUMS is `listed` (or the real one when `None`).
fn serve_release(marker: &Path, listed: Option<&str>) -> Updater {
    let script = format!("#!/usr/bin/env bash\nset -e\npwd > {}\n", marker.display());
    let tarball = tarball_with_installer("sidewinder-v0.2.0", &script);
    let name = tarball_name(&v("0.2.0"));
    let hash = listed.map_or_else(|| sha256(&tarball), str::to_owned);
    let base = serve(HashMap::from([
        (format!("/{name}"), tarball),
        (
            "/SHA256SUMS".to_owned(),
            format!("{hash}  {name}\n").into_bytes(),
        ),
    ]));
    let json = release_json(&base, "v0.2.0", true);
    let latest = serve(HashMap::from([("/latest".to_owned(), json.into_bytes())]));
    Updater::with_latest_url(format!("{latest}/latest"))
}

#[test]
fn installing_runs_the_installer_from_the_unpacked_release() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let updater = serve_release(&marker, None);
    let release = updater.check(&v("0.1.0")).unwrap().unwrap();
    updater.install(&release).unwrap();
    let cwd = std::fs::read_to_string(&marker).unwrap();
    assert!(cwd.trim_end().ends_with("sidewinder-v0.2.0"), "{cwd}");
}

#[test]
fn a_download_that_does_not_match_its_checksum_is_never_installed() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let updater = serve_release(&marker, Some(&"0".repeat(64)));
    let release = updater.check(&v("0.1.0")).unwrap().unwrap();
    assert!(matches!(
        updater.install(&release),
        Err(Error::Checksum { .. })
    ));
    assert!(!marker.exists(), "the installer must not run");
}

#[test]
fn a_failing_installer_reports_what_it_said() {
    let script = "#!/usr/bin/env bash\necho 'disk full' >&2\nexit 3\n";
    let tarball = tarball_with_installer("sidewinder-v0.2.0", script);
    let name = tarball_name(&v("0.2.0"));
    let base = serve(HashMap::from([
        (format!("/{name}"), tarball.clone()),
        (
            "/SHA256SUMS".to_owned(),
            format!("{}  {name}\n", sha256(&tarball)).into_bytes(),
        ),
    ]));
    let release = parse_release(&release_json(&base, "v0.2.0", true)).unwrap();
    let error = Updater::github().install(&release).unwrap_err();
    assert!(
        matches!(&error, Error::Install(text) if text.contains("disk full")),
        "{error}"
    );
}

#[test]
fn installing_a_release_with_no_download_says_so() {
    let release = parse_release(&release_json("http://x", "v0.2.0", false)).unwrap();
    assert!(matches!(
        Updater::github().install(&release),
        Err(Error::NoDownload { .. })
    ));
}
