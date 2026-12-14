use super::*;
use ed25519_dalek::{Signer, SigningKey};

const SEED: [u8; 32] = [23; 32];

fn package(version: &str, fields: &str) -> Vec<u8> {
    let manifest = manifest(
        "demo",
        version,
        "[update]\nenabled=true\nprovider='https'\nmanifest_url='https://example.invalid/feed'",
    );
    let info = format!("[Mod]\nName=Demo\n{fields}");
    let bytes = pack(
        vec![
            ("manifest.toml".into(), Content::Data(manifest.into_bytes())),
            ("info.ini".into(), Content::Data(info.into_bytes())),
        ],
        Compression::None,
    )
    .unwrap();
    sign_bytes(bytes, &KeyPair::from_seed(SEED), "demo").unwrap()
}

struct Library {
    _tmp: Fixture,
    root: PathBuf,
    dir: PathBuf,
    archive: PathBuf,
    cache: PathBuf,
}
impl Library {
    fn new() -> Self {
        let tmp = Fixture::new();
        let root = tmp.0.join("maintenance");
        let dir = root.join("session");
        let game = tmp.0.join("managed");
        let folder = game.join("Data/Mods/Demo");
        let cache = cache(&root, "demo");
        for path in [&dir, &folder, &cache] {
            fs::create_dir_all(path).unwrap();
        }
        let archive = folder.join("demo.sta");
        fs::write(&archive, package("1.0.0", "standalone=1")).unwrap();
        save(
            &dir.join("private.json"),
            json!({"install":game,"active":"Demo"}),
        )
        .unwrap();
        let key = STANDARD.encode(KeyPair::from_seed(SEED).public_key());
        save(&root.join("publishers.json"), json!({"demo":key})).unwrap();
        Self {
            _tmp: tmp,
            root,
            dir,
            archive,
            cache,
        }
    }
    fn catalogue(&self, sha: &str) {
        let payload = serde_json::to_vec(&json!([{
            "id":"demo", "version":"1.1.0", "target":"any", "size":72,
            "url":"https://example.invalid/demo.sta", "notes":"Demo", "sha256":sha
        }]))
        .unwrap();
        let signature = SigningKey::from_bytes(&SEED).sign(&payload);
        save(&self.cache.join("feed.json"),json!({
            "payload": STANDARD.encode(payload), "signature": STANDARD.encode(signature.to_bytes())
        })).unwrap();
    }
    fn click(&self, act: &str, shown: &Value) -> Value {
        let data = json!({"action":act, "id":"demo", "offers":{"demo":shown["offers"]}});
        action(&self.root, &self.dir, &data).unwrap()[0].clone()
    }
}

#[test]
fn reject_changed_offer_even_when_version_matches() {
    let lib = Library::new();
    lib.catalogue(&"a".repeat(64));
    let pinned = lib.click("pin", &Value::Null);
    assert!(pinned["offers"]["update"].is_null());
    lib.click("pin", &Value::Null);
    let stale = lib.click("all", &pinned);
    assert!(stale["detail"].as_str().unwrap().contains("Offer changed"));
    let shown = lib.click("list", &Value::Null);
    assert!(shown["actions"]["update"].is_string(), "{shown}");
    lib.catalogue(&"b".repeat(64));
    for act in ["ignore", "update", "all"] {
        let result = lib.click(act, &shown);
        assert!(
            result["detail"].as_str().unwrap().contains("Offer changed"),
            "{result}"
        );
    }
    assert!(Settings::load(&lib.root).ignore.is_empty());
    assert!(!lib.cache.join("pending.json").exists());
    let fresh = lib.click("list", &Value::Null);
    lib.click("ignore", &fresh);
    assert_eq!(Settings::load(&lib.root).ignore, ["demo@1.1.0"]);
}

#[test]
fn rollback_requires_displayed_backup_and_works_with_broken_catalogue() {
    let lib = Library::new();
    fs::write(lib.cache.join("feed.json"), b"incomplete").unwrap();
    let backup = lib.cache.join("backup-1");
    fs::write(&backup, package("0.9.0", "standalone=1")).unwrap();
    let shown = lib.click("list", &Value::Null);
    assert!(shown["actions"]["rollback"].is_string(), "{shown}");
    let target = package("0.8.0", "standalone=1");
    fs::write(&backup, &target).unwrap();
    let stale = lib.click("rollback", &shown);
    assert!(stale["detail"].as_str().unwrap().contains("Backup changed"));
    assert!(!lib.cache.join("pending.json").exists());
    let fresh = lib.click("list", &Value::Null);
    lib.click("rollback", &fresh);
    apply(&lib.root, &lib.dir).unwrap();
    assert_eq!(fs::read(&lib.archive).unwrap(), target);
}

#[test]
fn signed_archive_cannot_silently_change_mounts_or_settings() {
    let lib = Library::new();
    let before = fs::read(&lib.archive).unwrap();
    let staged = lib.cache.join("download");
    for fields in [
        "standalone=1\nParentMod=Other",
        "standalone=0",
        "standalone=1\nIgnoreParentMaps=1",
        "standalone=1\nSettingsDirectory=Other",
        "standalone=1\nAssetVersion=123",
    ] {
        fs::write(&staged, package("1.1.0", fields)).unwrap();
        queue(&lib.cache, &lib.archive, &staged).unwrap();
        assert!(apply(&lib.root, &lib.dir).is_err(), "{fields}");
        assert_eq!(fs::read(&lib.archive).unwrap(), before);
    }
}

#[test]
fn concurrent_dialog_and_exit_cannot_race_library_changes() {
    let lib = Library::new();
    let writer = library_lock(&lib.root).unwrap();
    let pin = json!({"action":"pin","id":"demo"});
    assert!(action(&lib.root, &lib.dir, &pin).is_err());
    assert!(apply(&lib.root, &lib.dir).is_err());
    drop(writer);
    let preferences = session::lock(&lib.root.join("settings.lock")).unwrap();
    assert!(action(&lib.root, &lib.dir, &pin).is_err());
    drop(preferences);
    action(&lib.root, &lib.dir, &pin).unwrap();
    assert_eq!(Settings::load(&lib.root).pins, ["demo"]);
}

#[test]
fn reject_missing_or_ambiguous_parent_identity() {
    let parent = Manifest::parse(&manifest("parent", "1.0.0", "")).unwrap();
    let child = Manifest::parse(&manifest("demo", "1.0.0", "[dependencies]\nparent='^1'")).unwrap();
    let engine = Version::new(1, 0, 0);
    let mut installed = vec![child.clone()];
    assert!(!compatible(&child, &installed, &engine));
    installed.push(parent.clone());
    assert!(compatible(&child, &installed, &engine));
    installed.push(parent);
    assert!(!compatible(&child, &installed, &engine));
}

#[test]
fn only_managed_signed_unpinned_archives_change_and_restore() {
    let lib = Library::new();
    let (root, dir, path, c) = (lib.root, lib.dir, lib.archive, lib.cache);
    let folder = path.parent().unwrap();
    let before = fs::read(&path).unwrap();
    let after = package("1.1.0", "standalone=1");
    let staged = c.join("download");
    fs::write(&staged, &after).unwrap();
    queue(&c, &path, &staged).unwrap();
    let mut s = Settings {
        pins: vec!["demo".into()],
        ..Settings::default()
    };
    s.store(&root).unwrap();
    apply(&root, &dir).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before);
    s.pins.clear();
    s.ignore.push("demo@1.1.0".into());
    s.store(&root).unwrap();
    apply(&root, &dir).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before);
    s.ignore.clear();
    s.store(&root).unwrap();
    apply(&root, &dir).unwrap();
    assert_eq!(fs::read(&path).unwrap(), after);
    queue(&c, &path, &c.join("backup-1")).unwrap();
    apply(&root, &dir).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::write(folder.join("work.txt"), "development").unwrap();
    assert!(
        managed(
            &root,
            &active(&read(&dir.join("private.json")), "Demo").unwrap()
        )
        .is_err()
    );
}
