//! Signed channel catalogues. Only the fixed desktop pair is executable.
//! No update writes into the shipped installation.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{Cursor, Read},
};
use zip::ZipArchive;

// Only diagnostics, preferences and managed mods are shared. Never infer
// authority over the old unscoped version pointer from a new installation.
pub fn installation(root: &Path) -> Result<PathBuf> {
    let bootstrap = env::var_os("STA64_BOOTSTRAP")
        .map(PathBuf::from)
        .unwrap_or(env::current_exe()?);
    let dir = scope(root, &bootstrap.canonicalize()?);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn scope(root: &Path, bootstrap: &Path) -> PathBuf {
    root.join("installations")
        .join(digest(bootstrap.as_os_str().as_encoded_bytes()))
}
fn writer(root: &Path) -> Result<File> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("update.lock"))?;
    file.try_lock()
        .map_err(|_| "Another update is in progress")?;
    Ok(file)
}
fn queue(root: &Path, target: &str) -> Result<()> {
    save(
        &root.join("next.json"),
        json!({"id":target,"from":history(root)[0],"queued":now()}),
    )
}
fn pending(root: &Path) -> Option<String> {
    let info = read(&root.join("next.json"));
    let id = info["id"].as_str()?;
    let time = info["queued"].as_u64()?;
    let history = history(root);
    (info["from"] == history[0]
        && id != history[0]
        && (valid_hash(id) || id == "base" && history.iter().any(|v| v == "base"))
        && now().checked_sub(time)? <= 7 * 86400)
        .then(|| id.to_owned())
}
pub fn queued(root: &Path) -> bool {
    pending(root).is_some()
}

const MAX: u64 = 512 * 1024 * 1024;
pub fn agent(seconds: u64, redirect: bool) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .max_redirects(if redirect { 4 } else { 0 })
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}
pub fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    if !url.starts_with("https://") || url.contains('@') {
        return Err("Expected an HTTPS download without credentials".into());
    }
    Ok(agent(if limit > 1024 * 1024 { 300 } else { 10 }, true)
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?)
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub id: String,
    pub version: String,
    pub target: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub notes: String,
    #[serde(default)]
    pub compatibility: String,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub dependencies: std::collections::BTreeMap<String, String>,
}
fn platform() -> String {
    format!("{}-{}", env::consts::OS, env::consts::ARCH)
}
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn decode(feed: &[u8], key: &str) -> Result<Vec<Release>> {
    let wrapper: Value = serde_json::from_slice(feed)?;
    let payload = STANDARD.decode(wrapper["payload"].as_str().ok_or("Missing catalogue")?)?;
    let sig = STANDARD.decode(wrapper["signature"].as_str().ok_or("Unsigned catalogue")?)?;
    let key: [u8; 32] = STANDARD
        .decode(key)?
        .try_into()
        .map_err(|_| "Invalid pinned key")?;
    VerifyingKey::from_bytes(&key)?.verify_strict(&payload, &Signature::from_slice(&sig)?)?;
    Ok(serde_json::from_slice(&payload)?)
}
fn admits(channel: &str, v: &Version) -> bool {
    let tag = v.pre.split('.').next().unwrap_or("");
    match channel {
        "stable" => tag.is_empty(),
        "beta" => matches!(tag, "" | "rc" | "beta"),
        "alpha" => matches!(tag, "" | "rc" | "beta" | "alpha"),
        "nightly" => matches!(tag, "" | "rc" | "beta" | "alpha" | "nightly"),
        _ => false,
    }
}
pub fn choose(
    entries: Vec<Release>,
    id: &str,
    channel: &str,
    current: &Version,
) -> Option<Release> {
    entries
        .into_iter()
        .filter_map(|r| {
            let v = Version::parse(&r.version).ok()?;
            (r.id == id
                && (r.target == platform() || (id != "sta64" && r.target == "any"))
                && r.size > 0
                && r.size <= MAX
                && valid_hash(&r.sha256)
                && admits(channel, &v)
                && v.cmp_precedence(current).is_gt())
            .then_some((v, r))
        })
        .max_by(|a, b| a.0.cmp_precedence(&b.0))
        .map(|(_, r)| r)
}
// Compare complete path components so a similarly named sibling never wins.
// Windows canonicalizes a drive path to \\?\C:\... while sysinfo returns C:\.
// Match only those two forms of the same local drive, retaining nested mounts.
fn on_mount(real: &Path, mount: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let mut path = real.components();
        let mut volume = mount.components();
        if let (Some(Component::Prefix(a)), Some(Component::Prefix(b))) =
            (path.next(), volume.next())
            && let (Prefix::VerbatimDisk(drive), Prefix::Disk(letter)) = (a.kind(), b.kind())
        {
            return drive.eq_ignore_ascii_case(&letter)
                && mount.is_absolute()
                && path.as_path().starts_with(volume.as_path());
        }
    }
    real.starts_with(mount)
}

pub fn space(dir: &Path, required: u64) -> Result<()> {
    let real = dir.canonicalize()?;
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk = disks
        .iter()
        .filter(|d| on_mount(&real, d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .ok_or("Cannot check free space")?;
    if disk.available_space() < required.saturating_add(16 * 1024 * 1024) {
        return Err("Insufficient space for staging and backup".into());
    }
    Ok(())
}
pub fn checked(bytes: &[u8], r: &Release) -> Result<()> {
    if bytes.len() as u64 != r.size || digest(bytes) != r.sha256 {
        return Err("Package size or SHA-256 mismatch".into());
    }
    Ok(())
}
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = File::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn key() -> Result<&'static str> {
    option_env!("STA64_UPDATE_KEY")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "No update signing key configured".into())
}
fn catalogue(root: &Path, settings: &Settings) -> Result<Option<Release>> {
    let entries = decode(&fs::read(root.join("catalogue.json"))?, key()?)?;
    Ok(choose(
        entries,
        "sta64",
        &settings.channel,
        &Version::parse(version())?,
    ))
}
fn names() -> [String; 2] {
    ["sta64", "sta64-maintenance"].map(|s| format!("{s}{}", env::consts::EXE_SUFFIX))
}
// Read exactly the two expected regular files. Never join an archive path.
fn binaries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
    if archive.len() != 2 {
        return Err("Wrong package inventory".into());
    }
    let mut result = vec![];
    for name in names() {
        let mut file = archive.by_name(&name)?;
        if file
            .unix_mode()
            .is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000))
            || file.name() != name
            || file.is_symlink()
            || !file.is_file()
            || file.size() == 0
            || file.size() > MAX
            || file.compression() != zip::CompressionMethod::Stored
        {
            return Err("Invalid update entry".into());
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        if data.len() as u64 != file.size() {
            return Err("Truncated binary".into());
        }
        result.push((name, data));
    }
    Ok(result)
}
fn stage(root: &Path, r: &Release, feed: &[u8], bytes: &[u8]) -> Result<()> {
    checked(bytes, r)?;
    let dir = root.join(&r.sha256);
    if dir.exists() {
        return verify(&dir, &r.sha256, key()?).map(drop);
    }
    let pair = binaries(bytes)?;
    // Only a writer can stage. Reclaim known partial files left by a killed writer.
    let tmp = root.join(".staging");
    if tmp.is_symlink() {
        return Err("Invalid staging directory".into());
    }
    if tmp.exists() {
        for name in names()
            .into_iter()
            .chain(["package.zip".into(), "catalogue.json".into()])
        {
            let path = tmp.join(name);
            if path.is_file() {
                fs::remove_file(path)?;
            }
        }
        fs::remove_dir(&tmp)?;
    }
    fs::create_dir(&tmp)?;
    for (name, data) in pair {
        let path = tmp.join(name);
        write_new(&path, &data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        }
    }
    write_new(&tmp.join("package.zip"), bytes)?;
    write_new(&tmp.join("catalogue.json"), feed)?;
    fs::rename(tmp, dir)?;
    Ok(())
}
fn verify(dir: &Path, id: &str, public: &str) -> Result<String> {
    if !valid_hash(id) || dir.is_symlink() {
        return Err("Invalid version directory".into());
    }
    let entry = decode(&fs::read(dir.join("catalogue.json"))?, public)?
        .into_iter()
        .find(|r| r.id == "sta64" && r.target == platform() && r.sha256 == id && r.size <= MAX)
        .ok_or("Unauthorised package")?;
    let bytes = fs::read(dir.join("package.zip"))?;
    checked(&bytes, &entry)?;
    for (name, data) in binaries(&bytes)? {
        let path = dir.join(name);
        if path.is_symlink() || fs::read(path)? != data {
            return Err("Installed binary changed".into());
        }
    }
    Ok(entry.version)
}
fn notify(
    root: &Path,
    state: &str,
    label: &str,
    message: &str,
    r: Option<&Release>,
) -> Result<Value> {
    let v = json!({"state":state,"label":label,"message":message,"available":r.is_some(),"offer":r.map(|v|&v.sha256),"notes":r.map(|rel|format!("{}\n{}",rel.notes,rel.compatibility)).unwrap_or_default(),"checked":now()});
    save(&root.join("status.json"), &v)?;
    Ok(status(root))
}
pub fn status(root: &Path) -> Value {
    let mut v = read(&root.join("status.json"));
    if !v.is_object() {
        v = json!({"message":"No recent check"})
    }
    v["rollback"] = json!(history(root).len() > 1);
    v
}
fn check(root: &Path, s: &Settings) -> Result<Value> {
    let url = option_env!("STA64_UPDATE_URL")
        .filter(|v| !v.is_empty())
        .ok_or("No signed feed configured")?;
    let public = key()?;
    let bytes = get(url, 512 * 1024)?;
    decode(&bytes, public)?;
    save(
        &root.join("catalogue.json"),
        serde_json::from_slice::<Value>(&bytes)?,
    )?;
    if let Some(r) = catalogue(root, s)? {
        notify(
            root,
            "available",
            &format!("→ v{}", r.version),
            &format!(
                "Available v{} · {} bytes · {} · {}",
                r.version, r.size, r.target, s.channel
            ),
            Some(&r),
        )
    } else {
        notify(
            root,
            "current",
            "· Current",
            "No newer compatible release",
            None,
        )
    }
}
fn download(root: &Path, s: &Settings, install: bool, offer: &Value) -> Result<Value> {
    if s.pin {
        return Err("Engine pinned in settings".into());
    }
    let r = catalogue(root, s)?.ok_or("Check again for a compatible update")?;
    if offer.as_str() != Some(&r.sha256) {
        return Err("Offer changed. Check updates again before installing.".into());
    }
    let feed = fs::read(root.join("catalogue.json"))?;
    notify(
        root,
        "preparing",
        "· Preparing",
        "Verifying full replacement package",
        None,
    )?;
    if !root.join(&r.sha256).exists() {
        space(root, 3 * r.size)?;
        stage(root, &r, &feed, &get(&r.url, r.size)?)?;
    }
    verify(&root.join(&r.sha256), &r.sha256, key()?)?;
    if install {
        queue(root, &r.sha256)?;
    }
    notify(
        root,
        "preparing",
        if install {
            "· Queued"
        } else {
            "· Downloaded"
        },
        if install {
            "Ready for normal exit"
        } else {
            "Verified download"
        },
        if install { None } else { Some(&r) },
    )
}
pub fn action(root: &Path, s: &Settings, data: &Value) -> Result<Value> {
    let _lock = writer(root)?;
    let result = match data["action"].as_str() {
        Some("check") => check(root, s),
        Some("install") => download(root, s, true, &data["offer"]),
        Some("restore") if !s.pin && history(root).len() > 1 => {
            queue(root, &history(root)[1])?;
            notify(
                root,
                "preparing",
                "· Restoring",
                "Restore queued for normal exit",
                None,
            )
        }
        _ => Err("No action available".into()),
    };
    result.or_else(|e| {
        notify(
            root,
            if data["action"] == "check" {
                "offline"
            } else {
                "failed"
            },
            "· Update unavailable",
            &e.to_string(),
            None,
        )
    })
}
pub fn background(root: &Path, s: &Settings) {
    let root = root.to_owned();
    let s = s.clone();
    std::thread::spawn(move || {
        let last = status(&root);
        let interval = if last["state"] == "offline" {
            1800
        } else {
            21600
        };
        if s.check
            && now().saturating_sub(last["checked"].as_u64().unwrap_or(0)) >= interval
            && let Ok(result) = action(&root, &s, &json!({"action":"check"}))
            && result["available"] == true
            && (s.download || s.install)
            && !s.pin
            && let Ok(_lock) = writer(&root)
            && let Err(e) = download(&root, &s, s.install, &result["offer"])
        {
            let _ = notify(&root, "failed", "· Update failed", &e.to_string(), None);
        }
    });
}

fn history(root: &Path) -> Vec<String> {
    serde_json::from_value::<Vec<String>>(read(&root.join("versions.json")))
        .ok()
        .filter(|v| !v.is_empty() && v.iter().all(|id| id == "base" || valid_hash(id)))
        .unwrap_or_else(|| vec!["base".into()])
}
fn select(root: &Path, id: &str, keep: u8) -> Result<()> {
    let mut versions = history(root);
    versions.retain(|old| old != id);
    versions.insert(0, id.to_owned());
    let obsolete = versions.split_off(versions.len().min(1 + keep as usize));
    save(&root.join("versions.json"), versions)?;
    for old in obsolete.into_iter().filter(|h| valid_hash(h)) {
        let dir = root.join(old);
        if !dir.is_symlink() {
            for name in names()
                .into_iter()
                .chain(["package.zip".into(), "catalogue.json".into()])
            {
                let _ = fs::remove_file(dir.join(name));
            }
            let _ = fs::remove_dir(dir);
        }
    }
    Ok(())
}
fn launch(root: &Path, id: &str, args: &[OsString], trial: bool) -> Result<i32> {
    let mut expected = None;
    let path = if id == "base" {
        PathBuf::from(env::var_os("STA64_BOOTSTRAP").ok_or("Missing base")?)
    } else {
        let dir = root.join(id);
        expected = Some(verify(&dir, id, key()?)?);
        dir.join(&names()[1])
    };
    let mut cmd = Command::new(path);
    cmd.arg("managed").args(args).env_remove("STA64_TRIAL");
    if trial {
        cmd.env("STA64_TRIAL", id)
            .env_remove("STA64_EXPECTED_VERSION");
        if let Some(v) = expected {
            cmd.env("STA64_EXPECTED_VERSION", v);
        }
    }
    Ok(cmd.status()?.code().unwrap_or(1))
}
pub fn boot(shared: &Path, args: Vec<OsString>) -> Result<i32> {
    let root = &installation(shared)?;
    let id = history(root).remove(0);
    if id != "base" {
        let dir = root.join(&id);
        // A valid signature cannot guarantee that the OS will start a
        // helper. Only fall back before spawn: a child that actually ran
        // may already have started a game or reported a crash.
        if key().and_then(|k| verify(&dir, &id, k)).is_ok()
            && let Ok(mut child) = Command::new(dir.join(&names()[1]))
                .arg("managed")
                .args(&args)
                .env("STA64_BOOTSTRAP", env::current_exe()?)
                .spawn()
        {
            return Ok(child.wait()?.code().unwrap_or(1));
        }
        let _ = notify(
            root,
            "failed",
            "· Rolled back",
            "Active package unavailable. Using bundled engine.",
            None,
        );
        if let Ok(_lock) = writer(root)
            && history(root)[0] == id
        {
            // An unwritable history must not prevent a bundled launch.
            let _ = select(root, "base", Settings::load(shared).keep);
        }
    }
    crate::session::supervise(shared, args)
}
// A trial never publishes its pointer before the client has rendered frames.
// If power is lost earlier the bootstrap still selects the old pair.
pub fn confirm(root: &Path, id: &str, keep: u8) -> Result<()> {
    let _lock = writer(root)?;
    if id != "base" && !valid_hash(id) {
        return Err("Invalid trial".into());
    }
    select(root, id, keep)?;
    // The history write is the commit point. A UI cache failure must
    // never cause the supervisor to kill a successfully activated game.
    let _ = notify(root, "installed", "· Installed", "Startup confirmed", None);
    Ok(())
}
pub fn after_exit(root: &Path, args: &[OsString]) -> Result<i32> {
    let next = root.join("next.json");
    if !next.is_file() {
        return Ok(0);
    }
    let Ok(guard) = writer(root) else {
        return Ok(0);
    };
    let candidate = pending(root);
    fs::remove_file(next)?;
    let Some(id) = candidate else {
        notify(
            root,
            "failed",
            "· Update expired",
            "Stale update discarded. Check again.",
            None,
        )?;
        return Ok(0);
    };
    drop(guard);
    let trial = launch(root, &id, args, true);
    if history(root)[0] == id {
        return trial;
    }
    let _ = notify(
        root,
        "failed",
        "· Rolled back",
        "Startup failed. Restored previous engine.",
        None,
    );
    Ok(Command::new(env::current_exe()?)
        .arg("managed")
        .args(args)
        .env_remove("STA64_TRIAL")
        .env("STA64_ROLLBACK", "1")
        .status()?
        .code()
        .unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use zip::{ZipWriter, write::SimpleFileOptions};
    fn package(first: &str) -> Vec<u8> {
        let mut z = ZipWriter::new(Cursor::new(vec![]));
        for name in [first, &names()[1]] {
            z.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
            z.write_all(b"synthetic").unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    fn release(v: &str) -> Release {
        let bytes = package(&names()[0]);
        Release {
            id: "sta64".into(),
            target: platform(),
            version: v.into(),
            size: bytes.len() as u64,
            sha256: digest(&bytes),
            url: "https://example.invalid/update".into(),
            notes: "test".into(),
            compatibility: String::new(),
            dependencies: Default::default(),
            engine: None,
        }
    }
    #[test]
    fn openssl_fixture_matches_wire_format() {
        let key = include_str!("../../../tools/maintenance/example.public").trim();
        let feed = include_bytes!("../../../tools/maintenance/example.signed.json");
        assert_eq!(decode(feed, key).unwrap()[0].version, "1.2.0-alpha.2");
    }
    #[test]
    fn status_cache_is_not_the_activation_commit() {
        let f = Fixture::new();
        let status_path = f.0.join("status.json");
        save(&status_path, "incomplete").unwrap();
        assert_eq!(status(&f.0)["rollback"], false);
        fs::remove_file(&status_path).unwrap();
        fs::create_dir(&status_path).unwrap();
        let id = digest(b"new-pair");
        confirm(&f.0, &id, 1).unwrap();
        assert_eq!(history(&f.0), [id.clone(), "base".to_owned()]);
        assert_eq!(status(&f.0)["rollback"], true);
        // A blocked history, unlike a blocked cache, must fail activation.
        let path = f.0.join("versions.json");
        fs::remove_file(&path).unwrap();
        fs::create_dir(path).unwrap();
        assert!(confirm(&f.0, &id, 1).is_err());
    }

    #[test]
    fn independent_bootstraps_locks_and_stale_requests() {
        let f = Fixture::new();
        let a = scope(&f.0, Path::new("stable"));
        let b = scope(&f.0, Path::new("alpha"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let _guard = writer(&a).unwrap();
        assert!(writer(&a).is_err());
        assert!(writer(&b).is_ok());
        let target = digest(b"pair");
        queue(&a, &target).unwrap();
        assert!(queued(&a) && !queued(&b));
        save(
            &a.join("next.json"),
            json!({"id":target,"from":"base","queued":now()-8*86400}),
        )
        .unwrap();
        assert!(!queued(&a));
        queue(&a, &target).unwrap();
        select(&a, &digest(b"other"), 1).unwrap();
        assert!(!queued(&a));
        assert_eq!(history(&b), vec!["base"]);
        assert!(space(&a, u64::MAX).is_err());
    }
    #[test]
    fn staging_volume_uses_complete_path_components() {
        let staging = Path::new("storage").join("games").join("staging");
        assert!(on_mount(&staging, Path::new("storage")));
        assert!(on_mount(&staging, &Path::new("storage").join("games")));
        assert!(!on_mount(&staging, &Path::new("storage").join("game")));
    }

    #[cfg(windows)]
    #[test]
    fn canonical_staging_drive_matches_the_volume_name() {
        let staging = Path::new(r"\\?\C:\games\maintenance");
        assert!(on_mount(staging, Path::new(r"C:\")));
        assert!(on_mount(staging, Path::new(r"c:\games\")));
        assert!(!on_mount(staging, Path::new(r"C:\game")));
        assert!(!on_mount(staging, Path::new(r"D:\")));
        assert!(!on_mount(staging, Path::new(r"C:")));
        assert!(!on_mount(
            Path::new(r"\\?\UNC\server\share"),
            Path::new(r"C:\")
        ));
    }

    #[test]
    fn channels_and_targets() {
        for (tag, first) in [("", 0), ("-beta.1", 1), ("-alpha.2", 2), ("-nightly.3", 3)] {
            for (i, c) in ["stable", "beta", "alpha", "nightly"].iter().enumerate() {
                assert_eq!(
                    admits(c, &Version::parse(&format!("1.0.0{tag}")).unwrap()),
                    i >= first
                );
            }
        }
        let entries = [
            "1.0.0",
            "1.1.0-beta.2",
            "1.1.0-beta.12",
            "2.0.0-nightly.1",
            "1.3.0-alpha.1",
        ]
        .map(release);
        for (channel, wanted) in [("stable", 0), ("alpha", 4), ("beta", 2), ("nightly", 3)] {
            assert_eq!(
                choose(entries.to_vec(), "sta64", channel, &Version::new(0, 9, 0))
                    .unwrap()
                    .version,
                entries[wanted].version
            );
        }
        let mut other = release("3.0.0");
        other.target = "unsupported".into();
        assert!(choose(vec![other], "sta64", "stable", &Version::new(1, 0, 0)).is_none());
    }
    #[test]
    fn signed_pair_interruption_tamper_and_restore() {
        let tmp = Fixture::new();
        let root = &tmp.0;
        fs::write(root.join("save"), "untouched").unwrap();
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = STANDARD.encode(key.verifying_key().as_bytes());
        let r = release("2.0.0");
        let data = serde_json::to_vec(&[&r]).unwrap();
        let sig = key.sign(&data);
        let feed = serde_json::to_vec(
            &json!({"payload":STANDARD.encode(&data),"signature":STANDARD.encode(sig.to_bytes())}),
        )
        .unwrap();
        assert!(decode(&feed, &STANDARD.encode([0; 32])).is_err());
        assert!(decode(b"{}", &public).is_err());
        let bytes = package(&names()[0]);
        assert!(stage(root, &r, &feed, &bytes[1..]).is_err());
        fs::create_dir(root.join(".staging")).unwrap();
        fs::write(root.join(".staging/package.zip"), "interrupted").unwrap();
        stage(root, &r, &feed, &bytes).unwrap();
        let dir = root.join(&r.sha256);
        verify(&dir, &r.sha256, &public).unwrap();
        assert_eq!(history(root), vec!["base"]);
        confirm(root, &r.sha256, 1).unwrap();
        assert_eq!(history(root)[1], "base");
        fs::write(dir.join(&names()[0]), "corrupt").unwrap();
        assert!(verify(&dir, &r.sha256, &public).is_err());
        select(root, "base", 1).unwrap();
        assert_eq!(history(root)[0], "base");
        assert_eq!(fs::read_to_string(root.join("save")).unwrap(), "untouched");
        for path in ["../sta64", "/sta64", "other", "..\\sta64"] {
            assert!(binaries(&package(path)).is_err());
        }
    }
}
