//! Local, session-scoped text only. No submission choice or attachments survive recovery.
use super::*;

const FIELDS: [&str; 7] = [
    "category",
    "title",
    "description",
    "steps",
    "expected",
    "actual",
    "frequency",
];
pub fn discard(dir: &Path) -> Result<()> {
    match fs::remove_file(dir.join("draft.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
pub fn store(dir: &Path, data: &Value, days: u8) -> Result<()> {
    if days == 0 {
        return discard(dir);
    }
    let mut text = json!({});
    let mut filled = false;
    for key in FIELDS {
        if let Some(value) = data[key].as_str() {
            if key != "category" && !value.trim().is_empty() {
                filled = true
            }
            text[key] = json!(value);
        }
    }
    if !filled {
        return discard(dir);
    }
    if text.to_string().len() > 32768 {
        return Err("Draft exceeds 32 KiB".into());
    }
    save(&dir.join("draft.json"), json!({"saved":now(),"text":text}))
}
pub fn load(dir: &Path, days: u8) -> Value {
    let data = read(&dir.join("draft.json"));
    if days == 0
        || now().saturating_sub(data["saved"].as_u64().unwrap_or(0)) >= 86400 * u64::from(days)
    {
        let _ = discard(dir);
        return Value::Null;
    }
    data["text"].clone()
}

pub fn sessions(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir())
                && e.file_name().to_string_lossy().starts_with("session-")
        })
        .map(|e| e.path())
        .collect();
    dirs.sort_unstable_by(|a, b| b.cmp(a));
    dirs
}
pub fn cli(action: &str, root: &Path, args: Vec<String>) -> Result<()> {
    let dirs = sessions(root);
    let days = Settings::load(root).draft_days;
    if action == "sessions" {
        for dir in dirs {
            let kind = read(&dir.join("exit.json"));
            println!(
                "{}  {}{}",
                dir.file_name().unwrap().to_string_lossy(),
                kind["outcome"].as_str().unwrap_or("active or interrupted"),
                if load(&dir, days).is_null() {
                    ""
                } else {
                    "  [draft]"
                }
            );
        }
        return Ok(());
    }
    let (name, opts) = args
        .split_first()
        .ok_or("Specify the session ID printed by sta64-maintenance sessions")?;
    let dir = dirs
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n == name.as_str()))
        .ok_or("Unknown session")?;
    if action == "resume" {
        if automated() {
            return Err("No interactive desktop. Use export.".into());
        }
        return web::show(root, &dir, "report");
    }
    let mut data = json!({"category":"General bug","title":"Offline diagnostic export"});
    for option in opts {
        match option.as_str() {
            "--logs" => data["logs"] = json!(true),
            "--extended" => {
                data["logs"] = json!(true);
                data["extended"] = json!(true);
            }
            "--crash" => data["crash"] = json!(true),
            "--profile" => data["profile"] = json!(true),
            "--save" => (),
            _ => return Err("Options: --logs --extended --crash --profile --save".into()),
        }
    }
    let preview = report::Preview::make(&dir, serde_json::from_value(data)?)?;
    if opts.iter().any(|s| s == "--save") {
        println!("{}", preview.save_local(root, &dir)?.display());
    } else {
        println!("{}", serde_json::to_string_pretty(&preview.files)?);
        println!("Repeat with --save to create a local ZIP. Draft text is excluded.");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_survives_reopen_without_privacy_selections() {
        let tmp = Fixture::new();
        let data = json!({"title":"Example","description":"Unfinished / local","contact":"private","github":true,"screenshot":"private","logs":true});
        store(&tmp.0, &data, 3).unwrap();
        let restored = load(&tmp.0, 3);
        assert_eq!(
            restored,
            json!({"title":"Example","description":"Unfinished / local"})
        );
        discard(&tmp.0).unwrap();
        assert!(load(&tmp.0, 3).is_null());
        store(&tmp.0, &data, 1).unwrap();
        assert!(load(&tmp.0, 0).is_null());
        assert!(!tmp.0.join("draft.json").exists());
        save(
            &tmp.0.join("draft.json"),
            json!({"saved":now()-2*86400,"text":data}),
        )
        .unwrap();
        assert!(load(&tmp.0, 1).is_null());
        assert!(!tmp.0.join("draft.json").exists());
    }
}
