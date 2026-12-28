//! GitHub desktop packages live side by side. A failed transfer or extraction
//! never replaces the selected game or writes to an original install.
use super::*;
use semver::Version;
use sha2::{Digest, Sha256};
use std::io::{self, Cursor, Write};
const REPO: &str = "TamsynnImogen/STA64";
const LIMIT: u64 = 512 * 1024 * 1024;

pub fn platform() -> String {
    format!("{}-{}", env::consts::OS, env::consts::ARCH)
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub size: u64,
    url: String,
    digest: String,
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(if limit == LIMIT {
            300
        } else {
            15
        })))
        .build()
        .into();
    Ok(agent
        .get(url)
        .header("User-Agent", "STA64-launcher")
        .call()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?)
}

fn parse(item: &Value) -> Option<Release> {
    if item["draft"].as_bool()? {
        return None;
    }
    let tag = item["tag_name"].as_str()?;
    let version = match tag {
        "Alpha1.0" => "1.0.0-alpha",
        _ => tag.strip_prefix('v').unwrap_or(tag),
    };
    Version::parse(version).ok()?;
    let ext = if cfg!(target_os = "linux") {
        "tar.gz"
    } else {
        "zip"
    };
    let suffix = format!("-{}.{ext}", platform());
    let asset = item["assets"].as_array()?.iter().find(|a| {
        a["name"]
            .as_str()
            .is_some_and(|name| name.starts_with("sta64-") && name.ends_with(&suffix))
    })?;
    let url = asset["browser_download_url"].as_str()?;
    if !url.starts_with(&format!(
        "https://github.com/{REPO}/releases/download/{tag}/"
    )) {
        return None;
    }
    let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Release {
        version: version.into(),
        date: item["published_at"].as_str()?.get(..10)?.into(),
        size: asset["size"].as_u64()?,
        url: url.into(),
        digest: digest.into(),
    })
}

pub fn fetch() -> Result<Vec<Release>> {
    let bytes = get(
        &format!("https://api.github.com/repos/{REPO}/releases?per_page=100"),
        8 * 1024 * 1024,
    )
    .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
        match e.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::StatusCode(401 | 403 | 404)) => {
                "The release catalogue is private or unavailable. You can use an installed engine."
                    .into()
            }
            _ => e,
        }
    })?;
    let mut releases: Vec<_> = serde_json::from_slice::<Vec<Value>>(&bytes)?
        .iter()
        .filter_map(parse)
        .collect();
    releases.sort_by_cached_key(|r| std::cmp::Reverse(Version::parse(&r.version).unwrap()));
    Ok(releases)
}

pub fn newer(version: &str, current: &str) -> bool {
    match (Version::parse(version), Version::parse(current)) {
        (Ok(v), Ok(c)) => v.cmp_precedence(&c).is_gt(),
        _ => false,
    }
}

pub fn binary(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) { "sta64.exe" } else { "sta64" })
}

pub fn managed(root: &Path, version: &str) -> Option<PathBuf> {
    Version::parse(version).ok()?;
    let dir = root.join(version);
    let executable = binary(&dir);
    executable.is_file().then_some(executable)
}

/// Installed versions remain selectable when release discovery is unavailable.
pub fn installed(root: &Path) -> Vec<Version> {
    let mut versions: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let version = Version::parse(name).ok()?;
            binary(&entry.path()).is_file().then_some(version)
        })
        .collect();
    versions.sort_unstable_by(|a, b| b.cmp(a));
    versions
}

pub fn select_installed(root: &Path, version: &str) -> Result<()> {
    managed(root, version).ok_or("The installed engine is no longer available.")?;
    let mut selection = tempfile::NamedTempFile::new_in(root)?;
    selection.write_all(version.as_bytes())?;
    selection.persist(root.join("active"))?;
    Ok(())
}

fn extract(bytes: Vec<u8>, stage: &Path) -> Result<()> {
    // Only copy the two desktop binaries. Archive paths never become output paths.
    let mut remaining = LIMIT;
    let mut copy = |path: &Path, source: &mut dyn Read| -> Result<()> {
        let Some(name) = path.file_name() else {
            return Ok(());
        };
        let allowed = if cfg!(windows) {
            ["sta64.exe", "sta64-maintenance.exe"]
        } else {
            ["sta64", "sta64-maintenance"]
        };
        if !allowed.iter().any(|n| name == *n) {
            return Ok(());
        }
        let mut out = fs::File::create_new(stage.join(name))?;
        let n = io::copy(&mut source.take(remaining + 1), &mut out)?;
        remaining = remaining.checked_sub(n).ok_or("Release too large")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            out.set_permissions(fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    };
    if cfg!(target_os = "linux") {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(bytes)));
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.header().entry_type().is_file() {
                let path = entry.path()?.into_owned();
                copy(&path, &mut entry)?;
            }
        }
    } else {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            if file.is_file() {
                copy(&PathBuf::from(file.name()), &mut file)?;
            }
        }
    }
    if !binary(stage).is_file() {
        return Err("Missing STA64 executable".into());
    }
    Ok(())
}

pub fn install(release: &Release, root: &Path) -> Result<()> {
    install_with(release, root, || get(&release.url, LIMIT))
}

fn install_with(
    release: &Release,
    root: &Path,
    download: impl FnOnce() -> Result<Vec<u8>>,
) -> Result<()> {
    fs::create_dir_all(root)?;
    if managed(root, &release.version).is_none() {
        let bytes = download()?;
        if bytes.len() as u64 != release.size
            || Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                != release.digest
        {
            return Err("The download did not match the GitHub release.".into());
        }
        let stage = tempfile::tempdir_in(root)?;
        extract(bytes, stage.path())?;
        fs::rename(stage.path(), root.join(&release.version))?;
    }
    select_installed(root, &release.version)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_published_compatible_assets_with_checksums_are_offered() {
        let ext = if cfg!(target_os = "linux") {
            "tar.gz"
        } else {
            "zip"
        };
        let name = format!("sta64-1.2.0-{}.{ext}", platform());
        let mut item = serde_json::json!({
            "draft":false,"tag_name":"v1.2.0","published_at":"2026-01-02T10:00:00Z",
            "assets":[{"name":name,"size":128,"digest":format!("sha256:{}","a".repeat(64)),
                "browser_download_url":format!("https://github.com/{REPO}/releases/download/v1.2.0/{name}")}]
        });
        assert_eq!(parse(&item).unwrap().version, "1.2.0");
        item["draft"] = true.into();
        assert!(parse(&item).is_none());
        item["draft"] = false.into();
        item["assets"][0]["name"] = "sta64-unrelated.zip".into();
        assert!(parse(&item).is_none());
        item["assets"][0]["name"] = name.into();
        item["assets"][0]["digest"] = Value::Null;
        assert!(parse(&item).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn extract_only_the_desktop_binaries() {
        let dir = tempfile::tempdir().unwrap();
        let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gzip);
        for name in ["pkg/sta64", "pkg/sta64-maintenance", "pkg/extra"] {
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_cksum();
            tar.append_data(&mut header, name, &b"test"[..]).unwrap();
        }
        let bytes = tar.into_inner().unwrap().finish().unwrap();
        extract(bytes, dir.path()).unwrap();
        assert_eq!(fs::read(binary(dir.path())).unwrap(), b"test");
        assert!(dir.path().join("sta64-maintenance").is_file());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn offline_selection_uses_complete_local_versions_and_preserves_the_last_choice_on_error() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for name in ["1.0.9", "1.0.10", "broken", "1.0.11"] {
            let dir = root.join(name);
            fs::create_dir(&dir).unwrap();
            if name != "1.0.11" {
                fs::write(binary(&dir), b"test").unwrap();
            }
        }
        let listing: Vec<_> = installed(root).iter().map(ToString::to_string).collect();
        assert_eq!(listing, ["1.0.10", "1.0.9"]);
        for version in listing {
            select_installed(root, &version).unwrap();
            assert_eq!(fs::read_to_string(root.join("active")).unwrap(), version);
        }
        assert!(select_installed(root, "1.0.11").is_err());
        assert_eq!(fs::read_to_string(root.join("active")).unwrap(), "1.0.9");
    }

    #[test]
    fn interrupted_and_invalid_packages_preserve_the_installed_game() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("1.0.1")).unwrap();
        fs::write(binary(&root.join("1.0.1")), b"existing").unwrap();
        select_installed(root, "1.0.1").unwrap();
        let bytes = b"damaged archive".to_vec();
        let release = Release {
            version: "1.0.2".into(),
            date: String::new(),
            size: bytes.len() as u64,
            url: String::new(),
            digest: "9c1ffd3f4bf237c91310fe2a7eb26d5be1687bb63948a9cabb960b2eeb6a916b".into(),
        };
        assert!(install_with(&release, root, || Err("interrupted".into())).is_err());
        assert!(install_with(&release, root, || Ok(vec![0; bytes.len()])).is_err());
        assert!(install_with(&release, root, || Ok(bytes)).is_err());
        assert_eq!(fs::read_to_string(root.join("active")).unwrap(), "1.0.1");
        assert_eq!(fs::read(binary(&root.join("1.0.1"))).unwrap(), b"existing");
        assert_eq!(fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn compare_versions() {
        assert!(newer("1.0.10-alpha", "1.0.9-alpha"));
        assert!(!newer("1.0.3-alpha", "1.0.3-alpha+dev"));
        assert!(!newer("1.0.3-alpha", "1.0.3"));
    }
    #[test]
    fn reject_invalid_version_paths() {
        assert!(managed(Path::new("."), "../elsewhere").is_none());
    }
}
