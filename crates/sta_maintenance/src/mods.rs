//! Updates are intentionally limited to a separate user-owned installation.
//! The game still resolves every mod through the unchanged VFS.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::{Version, VersionReq};
use sta_vfs::{
    manifest::{Manifest, ModVersion},
    mods::{ModInfo, find_mod, list_mods},
    order::manifest_for,
    sta::StaArchive,
    sta_sign::{self, Status, TrustStore},
};

fn list(private: &Value) -> Vec<ModInfo> {
    let Some(root) = private["install"].as_str() else {
        return vec![];
    };
    let Some(data) = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| e.file_name().eq_ignore_ascii_case("data"))
    else {
        return vec![];
    };
    list_mods(&data.path()).map(|p| p.0).unwrap_or_default()
}
pub fn active(private: &Value, id: &str) -> Option<ModInfo> {
    find_mod(&list(private), id).cloned()
}
fn managed(root: &Path, m: &ModInfo) -> Result<PathBuf> {
    let base = root.parent().ok_or("Missing data directory")?;
    let mut dir = base.to_owned();
    for part in ["managed", "Data", "Mods", &m.folder] {
        dir.push(part);
        if dir.is_symlink() || !dir.is_dir() {
            return Err("Outside managed library".into());
        }
    }
    if dir.canonicalize()? != m.path.canonicalize()?
        || m.path.is_symlink()
        || m.archives.len() != 1
        || m.info_from_archive.is_none()
        || fs::read_dir(&dir)?.count() != 1
    {
        return Err("Loose, mixed or external installation".into());
    }
    let path = dir.join(&m.archives[0]);
    if !path.is_file() || path.is_symlink() {
        return Err("Expected a regular archive".into());
    }
    Ok(path)
}
fn publisher(root: &Path, id: &str) -> Result<String> {
    let value = read(&root.join("publishers.json"));
    Ok(value[id].as_str().ok_or("Publisher not pinned")?.to_owned())
}
fn verified(path: &Path, id: &str, key: &str) -> Result<Manifest> {
    let archive = StaArchive::open(path)?;
    let mut store = TrustStore::default();
    store.add(
        STANDARD
            .decode(key)?
            .try_into()
            .map_err(|_| "Invalid publisher key")?,
        id,
    );
    if !matches!(
        sta_sign::check_signature(&archive, &store),
        Status::Trusted { .. }
    ) || !matches!(sta_sign::verify(&archive, &store), Status::Trusted { .. })
    {
        return Err("Untrusted or damaged mod".into());
    }
    let read = |name: &str| -> Result<Vec<u8>> {
        Ok(archive.read(archive.find(name).ok_or("Missing mod metadata")?)?)
    };
    let manifest = Manifest::parse(&String::from_utf8(read("manifest.toml")?)?)?;
    if manifest.id != id || archive.find("info.ini").is_none() {
        return Err("Wrong package identity".into());
    }
    Ok(manifest)
}
fn compatible(candidate: &Manifest, installed: &[Manifest], engine: &Version) -> bool {
    candidate.engine.as_ref().is_none_or(|r| r.matches(engine))
        && installed.iter().filter(|m| m.id == candidate.id).count() == 1
        && candidate.dependencies.iter().all(|(id, req)| {
            installed
                .iter()
                .any(|p| &p.id == id && p.version.satisfies(req))
        })
        && installed.iter().all(|child| {
            child
                .dependencies
                .get(&candidate.id)
                .is_none_or(|r| candidate.version.satisfies(r))
        })
}
fn route(m: &Manifest) -> Result<(String, String)> {
    let u = m
        .extra
        .get("update")
        .and_then(|u| u.as_table())
        .ok_or("No update metadata")?;
    if u.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        return Err("Updates disabled".into());
    }
    let field = |k: &str| u.get(k).and_then(|v| v.as_str()).unwrap_or("");
    let channel = match field("channel") {
        "" => "stable",
        v => v,
    };
    let url = match field("provider") {
        "https" => field("manifest_url").to_owned(),
        "github" => {
            let repo = field("repository");
            if repo.split('/').count() != 2
                || !repo.split('/').all(|s| {
                    !s.is_empty()
                        && s != "."
                        && s != ".."
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                })
            {
                return Err("Invalid repository".into());
            }
            format!("https://github.com/{repo}/releases/download/sta64-updates/catalogue.json")
        }
        _ => return Err("Unsupported provider".into()),
    };
    Ok((url, channel.to_owned()))
}
fn guard(old: &Manifest, new: &Manifest, installed: &[Manifest]) -> Result<()> {
    if new.id != old.id
        || new.dependencies != old.dependencies
        || old.profile != new.profile
        || old.kind != new.kind
        || new.load_after != old.load_after
        || new.load_before != old.load_before
        || !compatible(new, installed, &Version::parse(version())?)
    {
        return Err("Engine or dependency change requires manual review".into());
    }
    Ok(())
}
fn queue(cache: &Path, path: &Path, staged: &Path) -> Result<()> {
    save(
        &cache.join("pending.json"),
        json!({"before":update::digest(&fs::read(path)?),"after":update::digest(&fs::read(staged)?)}),
    )
}
fn cache(root: &Path, id: &str) -> PathBuf {
    root.join("library").join(update::digest(id.as_bytes()))
}
fn row(
    root: &Path,
    m: &ModInfo,
    installed: &[Manifest],
    s: &mut Settings,
    action: &str,
) -> Result<Value> {
    let (manifest, _) = manifest_for(m)?;
    let id = &manifest.id;
    let path = managed(root, m)?;
    let key = publisher(root, id)?;
    let old = verified(&path, id, &key)?;
    let ModVersion::Semver(ref current) = old.version else {
        return Err("Legacy version".into());
    };
    let (url, channel) = route(&old)?;
    let cache = cache(root, id);
    fs::create_dir_all(&cache)?;
    let feed = cache.join("feed.json");
    if action == "check"
        || action == "auto"
            && feed
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_none_or(|d| d.as_secs() > 21600)
    {
        let raw = update::get(&url, 524288)?;
        update::decode(&raw, &key)?;
        save(&feed, serde_json::from_slice::<Value>(&raw)?)?;
    }
    if action == "pin" {
        if s.pins.contains(id) {
            s.pins.retain(|p| p != id)
        } else {
            s.pins.push(id.clone())
        }
        s.store(root)?;
    }
    let pinned = s.pins.contains(id);
    let mut actions = json!({"pin":if pinned{"Unpin"}else{"Pin installed version"}});
    let mut detail = format!(
        "{id} v{current} · Verified publisher {key}\nEngine and dependencies OK: {}",
        compatible(&old, installed, &Version::parse(version())?)
    );
    let backup = cache.join("backup-1");
    if backup.is_file() && !pinned {
        actions["rollback"] = json!("Roll back");
        if action == "rollback" {
            guard(&old, &verified(&backup, id, &key)?, installed)?;
            queue(&cache, &path, &backup)?;
        }
    }
    if feed.is_file()
        && let Some(r) = update::choose(
            update::decode(&fs::read(&feed)?, &key)?,
            id,
            &channel,
            current,
        )
    {
        let mut candidate = old.clone();
        candidate.version = ModVersion::Semver(Version::parse(&r.version)?);
        candidate.engine = r.engine.as_deref().map(VersionReq::parse).transpose()?;
        candidate.dependencies = r
            .dependencies
            .iter()
            .map(|(k, v)| VersionReq::parse(v).map(|r| (k.clone(), r)))
            .collect::<std::result::Result<_, _>>()?;
        let ok = guard(&old, &candidate, installed).is_ok();
        detail += &format!(
            "\nAvailable v{} · {} bytes · compatible: {ok}\n{}",
            r.version, r.size, r.notes
        );
        let tag = format!("{id}@{}", r.version);
        if action == "ignore" && !s.ignore.contains(&tag) {
            s.ignore.push(tag.clone());
            s.store(root)?;
        }
        if !pinned && ok && !s.ignore.contains(&tag) {
            actions["update"] = json!("Update selected mod");
            actions["ignore"] = json!("Ignore this version");
            if matches!(action, "update" | "all")
                || action == "auto" && (s.mod_download || s.mod_install)
            {
                update::space(&cache, r.size * 3 + path.metadata()?.len())?;
                let staged = cache.join("download");
                let bytes = update::get(&r.url, r.size)?;
                update::checked(&bytes, &r)?;
                let temp = cache.join(nonce());
                update::write_new(&temp, &bytes)?;
                let new = verified(&temp, id, &key)?;
                guard(&old, &new, installed)?;
                if new.version != candidate.version || new.engine != candidate.engine {
                    return Err("Package contradicts signed feed".into());
                }
                fs::rename(temp, &staged)?;
                if action != "auto" || s.mod_install {
                    queue(&cache, &path, &staged)?
                }
            }
        }
    }
    if cache.join("pending.json").exists() {
        detail += "\nQueued for normal exit"
    }
    Ok(json!({"id":id,"detail":detail,"actions":actions}))
}
pub fn action(root: &Path, dir: &Path, s: &Settings, data: &Value) -> Result<Value> {
    let mods = list(&read(&dir.join("private.json")));
    let installed: Vec<_> = mods
        .iter()
        .filter_map(|m| manifest_for(m).ok().map(|v| v.0))
        .collect();
    let mut rows = vec![];
    let mut settings = s.clone();
    for m in &mods {
        let action = data["action"].as_str().unwrap_or("list");
        let selected = manifest_for(m).is_ok_and(|p| data["id"] == p.0.id);
        let act = if selected || matches!(action, "check" | "all" | "auto") {
            action
        } else {
            "list"
        };
        rows.push(row(root,m,&installed,&mut settings,act).unwrap_or_else(|e|json!({"detail":format!("{} {} · {e}",m.name,m.version.as_deref().unwrap_or("")),"actions":{}})));
    }
    Ok(Value::Array(rows))
}
pub fn apply(root: &Path, dir: &Path) -> Result<()> {
    let settings = Settings::load(root);
    let mods = list(&read(&dir.join("private.json")));
    if !mods.iter().any(|m| managed(root, m).is_ok()) {
        return Ok(());
    }
    let installed = mods
        .iter()
        .map(|m| manifest_for(m).map(|v| v.0))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (m, old) in mods.iter().zip(&installed) {
        let id = &old.id;
        let cache = cache(root, id);
        let pending = cache.join("pending.json");
        if settings.pins.contains(id) || !pending.exists() {
            continue;
        }
        let change = read(&pending);
        let path = managed(root, m)?;
        let key = publisher(root, id)?;
        let before = fs::read(&path)?;
        if change["before"] != update::digest(&before) {
            return Err("Mod changed since approval".into());
        }
        let staged = ["download", "backup-1"]
            .map(|f| cache.join(f))
            .into_iter()
            .find(|p| fs::read(p).is_ok_and(|b| change["after"] == update::digest(&b)))
            .ok_or("Missing staged package")?;
        let bytes = fs::read(&staged)?;
        let candidate = verified(&staged, id, &key)?;
        if let ModVersion::Semver(v) = &candidate.version
            && settings.ignore.contains(&format!("{id}@{v}"))
            && staged.ends_with("download")
        {
            continue;
        }
        guard(&verified(&path, id, &key)?, &candidate, &installed)?;
        let tmp = cache.join(nonce());
        update::write_new(&tmp, &bytes)?;
        let backup = cache.join(nonce());
        update::write_new(&backup, &before)?;
        for index in (2..=settings.mod_keep).rev() {
            let prev = cache.join(format!("backup-{}", index - 1));
            if prev.exists() {
                fs::rename(prev, cache.join(format!("backup-{index}")))?;
            }
        }
        fs::rename(backup, cache.join("backup-1"))?;
        fs::rename(tmp, path)?;
        fs::remove_file(pending)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_vfs::{
        sta_sign::{KeyPair, sign_bytes},
        sta_write::{Compression, Content, pack},
    };
    fn manifest(id: &str, v: &str, extra: &str) -> String {
        format!("[mod]\nid='{id}'\nname='Synthetic'\nversion='{v}'\n{extra}")
    }
    #[test]
    fn only_managed_signed_unpinned_archives_change_and_restore() {
        let tmp = Fixture::new();
        let root = tmp.0.join("maintenance");
        let dir = root.join("session");
        let game = tmp.0.join("managed");
        let folder = game.join("Data/Mods/Demo");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let key = KeyPair::from_seed([9; 32]);
        let encode = |version: &str| {
            let bytes=pack(vec![("manifest.toml".into(),Content::Data(manifest("demo",version,"[update]\nenabled=true\nprovider='https'\nmanifest_url='https://example.invalid/feed'").into_bytes())),("info.ini".into(),Content::Data(b"[Mod]\nName=Demo\nStandalone=1".to_vec()))],Compression::None).unwrap();
            sign_bytes(bytes, &key, "demo").unwrap()
        };
        let path = folder.join("demo.sta");
        let before = encode("1.0.0");
        let after = encode("1.1.0");
        fs::write(&path, &before).unwrap();
        save(
            &dir.join("private.json"),
            json!({"install":game,"active":"Demo"}),
        )
        .unwrap();
        save(
            &root.join("publishers.json"),
            json!({"demo":STANDARD.encode(key.public_key())}),
        )
        .unwrap();
        let c = cache(&root, "demo");
        fs::create_dir_all(&c).unwrap();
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
    #[test]
    fn reverse_edges_engine_range_and_publisher_pins() {
        let parent = Manifest::parse(&manifest("parent", "1.0.0", "")).unwrap();
        let child =
            Manifest::parse(&manifest("child", "1.0.0", "[dependencies]\nparent='^1'")).unwrap();
        let mut new = parent.clone();
        let installed = [parent, child];
        let engine = Version::new(1, 0, 0);
        assert!(compatible(&new, &installed, &engine));
        new.version = ModVersion::parse("2.0.0");
        assert!(!compatible(&new, &installed, &engine));
        new.version = ModVersion::parse("1.0.1");
        new.engine = Some(VersionReq::parse(">=2, <4").unwrap());
        assert!(!compatible(&new, &installed, &engine));
        let tmp = Fixture::new();
        let key = KeyPair::from_seed([8; 32]);
        let path = tmp.0.join("example.sta");
        let bytes = pack(
            vec![
                (
                    "manifest.toml".into(),
                    Content::Data(
                        manifest(
                            "parent",
                            "1.1.0",
                            "[update]\nenabled=true\nprovider='github'\nrepository='Example/Mod'",
                        )
                        .into_bytes(),
                    ),
                ),
                ("info.ini".into(), Content::Data(b"[mod]".to_vec())),
            ],
            Compression::None,
        )
        .unwrap();
        fs::write(&path, sign_bytes(bytes, &key, "demo").unwrap()).unwrap();
        let trusted = verified(&path, "parent", &STANDARD.encode(key.public_key())).unwrap();
        assert!(route(&trusted).unwrap().0.contains("Example/Mod/releases"));
        assert!(verified(&path, "parent", &STANDARD.encode([1; 32])).is_err());
        assert!(verified(&path, "other", &STANDARD.encode(key.public_key())).is_err());
    }
}
