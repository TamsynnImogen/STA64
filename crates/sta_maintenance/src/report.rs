//! The bug report: what goes into it, how it is redacted, and where it is saved.
//!
//! The player fills in a [`Form`]; [`Preview::make`] turns it and the session folder into the
//! exact files and remote body to be sent, so the player sees everything before it leaves.
//! Diagnostics (logs, hardware, OS, configuration, mods, profile, crash, performance,
//! screenshot) are included only when selected. Every string passes through [`clean`]. The
//! contact field is the one exception: the player typed it in order to share it.

use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// The categories a report can be filed under; the form must pick one of these.
pub const CATEGORIES: [&str; 10] = [
    "General bug",
    "Crash",
    "Performance problem",
    "Legacy compatibility issue",
    "Mod compatibility issue",
    "Multiplayer issue",
    "Graphical issue",
    "Audio issue",
    "General feedback",
    "Feature request",
];

/// Redacts text before it can leave the machine, line by line. A line that mentions a
/// credential is dropped whole. Paths, URLs, e-mail addresses, IP addresses and host names
/// become `[private]`, the account's user name becomes `[user]`, and control and format
/// characters are removed. Used on every log excerpt and on the report's free-text fields.
pub fn clean(text: &str) -> String {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)authorization|bearer|password|passwd|token|cookie|secret|credential|api[_ -]?key|gh[pousr]_|github_pat_|private key").unwrap()
    });
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?ix)
 (?:[a-z]:[\\/]|[\\/]|https?://)[^\r\n]* |
 \b[\w.+-]+@[\w.-]+ |
 \b(?:\d{1,3}\.){3}\d{1,3}(:\d+)?\b |
 (?:[a-f0-9]{0,4}:){2,}[a-f0-9:]+ |
 \b[a-z0-9.-]+\.(?:local|lan|com|org|net)(?::\d+)?\b"#,
        )
        .unwrap()
    });
    static INVISIBLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}]").unwrap());
    text.lines()
        .map(|line| {
            let line = INVISIBLE.replace_all(line, "");
            if SECRET.is_match(&line) {
                return "[sensitive line removed]".into();
            }
            let mut s = PRIVATE.replace_all(&line, "[private]").into_owned();
            static USERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
                ["USER", "USERNAME"]
                    .into_iter()
                    .filter_map(|k| env::var(k).ok())
                    .filter(|v| !v.is_empty())
                    .filter_map(|v| {
                        regex::RegexBuilder::new(&regex::escape(&v))
                            .case_insensitive(true)
                            .build()
                            .ok()
                    })
                    .collect()
            });
            for user in USERS.iter() {
                s = user.replace_all(&s, "[user]").into_owned();
            }
            s
        })
        .collect::<Vec<_>>()
        .join("\n")
}
/// [`clean`] applied to every string inside a JSON value.
fn scrub(v: &mut Value) {
    match v {
        Value::String(s) => *s = clean(s),
        Value::Array(a) => a.iter_mut().for_each(scrub),
        Value::Object(m) => m.values_mut().for_each(scrub),
        _ => (),
    }
}

/// What the player filled in on the report page: the text fields, one switch per optional
/// diagnostic to attach, and where to send it (a GitHub issue and/or a local zip).
#[derive(Deserialize, Serialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Form {
    category: String,
    title: String,
    description: String,
    steps: String,
    expected: String,
    actual: String,
    frequency: String,
    contact: String,
    logs: bool,
    extended: bool,
    hardware: bool,
    os: bool,
    config: bool,
    mods: bool,
    profile: bool,
    crash: bool,
    performance: bool,
    screenshot: Option<String>,
    pub github: bool,
    pub zip: bool,
}
/// The report exactly as it would be sent, shown to the player before anything leaves:
/// the files of the local bundle and the body for the remote relay.
pub struct Preview {
    pub files: BTreeMap<String, String>,
    pub remote: Value,
    picture: Option<Vec<u8>>,
    pub zip: bool,
    pub github: bool,
}
impl Preview {
    /// Builds the preview from a session folder and the form, attaching only the
    /// diagnostics the form selects. Fails on a missing category or title, or on an
    /// oversized report.
    pub fn make(dir: &Path, f: Form) -> Result<Self> {
        if !CATEGORIES.contains(&f.category.as_str())
            || f.title.trim().is_empty()
            || f.title.len() > 160
        {
            return Err("Select a category and enter a title (up to 160 bytes)".into());
        }
        let mut fields = json!({"category":f.category,"title":f.title,"description":f.description,"steps":f.steps,"expected":f.expected,"actual":f.actual,"frequency":f.frequency,"contact":f.contact});
        if fields.to_string().len() > 12000 {
            return Err("Please shorten the report to 12 KB".into());
        }
        // Contact is a separate, explicit disclosure. Never infer it from the host.
        scrub(&mut fields);
        fields["contact"] = json!(f.contact);
        let mut files = BTreeMap::new();
        files.insert("report.json".into(), serde_json::to_string_pretty(&fields)?);
        files.insert(
            "report.md".into(),
            fields
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("## {k}\n\n{}\n\n", v.as_str().unwrap_or_default()))
                .collect(),
        );
        let context = read(&dir.join("context.json"));
        // Only launch metadata belongs here. Optional diagnostics must
        // come from the explicit selections below, even on old sessions.
        let stored = read(&dir.join("session.json"));
        let mut session = json!({"version":version()});
        for key in ["version", "commit", "channel", "started", "build_epoch"] {
            if let Some(v) = stored.get(key)
                && (v.is_string() || v.is_number() || v.is_null())
            {
                session[key] = v.clone();
            }
        }
        session["duration_seconds"] =
            json!(now().saturating_sub(session["started"].as_u64().unwrap_or(now())));
        let exit = read(&dir.join("exit.json"));
        if !exit["seconds"].is_null() {
            session["duration_seconds"] = exit["seconds"].clone()
        }
        if f.profile {
            session["profile"] = context["profile"].clone();
        }
        if f.performance {
            session["performance"] = context["performance"].clone();
        }
        if f.crash && !exit.is_null() {
            session["exit"] = exit
        }
        let mut system = json!({});
        if f.os {
            system["os"] = json!(sysinfo::System::long_os_version());
            system["architecture"] = json!(env::consts::ARCH);
        }
        if f.hardware {
            let mut host = sysinfo::System::new();
            host.refresh_memory();
            host.refresh_cpu_all();
            system["ram_bytes"] = json!(host.total_memory());
            system["cpu"] = json!(host.cpus().first().map(|cpu| cpu.brand()));
            system["graphics"] = context["graphics"].clone();
        }
        for (name, mut v) in [
            ("session", session.clone()),
            ("system", system),
            (
                "engine_config",
                if f.config {
                    context["config"].clone()
                } else {
                    Value::Null
                },
            ),
            (
                "mods",
                if f.mods {
                    context["mods"].clone()
                } else {
                    Value::Null
                },
            ),
        ] {
            if v.is_null() || v == json!({}) {
                continue;
            }
            scrub(&mut v);
            files.insert(format!("{name}.json"), serde_json::to_string_pretty(&v)?);
        }
        for (include, source, name) in [
            (f.logs, "engine.log", "logs/sta64.log"),
            (f.crash, "crash.txt", "crash/crash_info.txt"),
        ] {
            if include
                && let Ok(s) = fs::read_to_string(dir.join(source))
                && !s.is_empty()
            {
                let log = source == "engine.log";
                let bound = if log && f.extended { 262144 } else { 65536 };
                // Match whole lines before clipping a marker off either end.
                let raw_len = s.len();
                let s = clean(&s);
                let mut start = s.len().saturating_sub(bound);
                while !s.is_char_boundary(start) {
                    start += 1;
                }
                let mut text = if log {
                    s[start..].to_owned()
                } else {
                    s[..s.floor_char_boundary(bound.min(s.len()))].to_owned()
                };
                if raw_len > bound || start > 0 || log && dir.join("log-truncated").exists() {
                    text.insert_str(
                        0,
                        if log {
                            "[Truncated: earlier log entries omitted]\n"
                        } else {
                            "[Truncated: end of crash report omitted]\n"
                        },
                    );
                }
                files.insert(name.into(), text);
            }
        }
        let picture = f.screenshot.map(|s| STANDARD.decode(s)).transpose()?;
        if let Some(bytes) = &picture
            && (bytes.len() > 4 * 1024 * 1024 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        {
            return Err("Choose a PNG of at most 4 MiB".into());
        }
        let excerpt = files
            .iter()
            .filter(|(k, _)| !k.starts_with("report."))
            .map(|(k, v)| {
                let mut chars = v.chars();
                let snippet = chars.by_ref().take(2000).collect::<String>();
                let end = if chars.next().is_some() {
                    "\n[Truncated excerpt]"
                } else {
                    ""
                };
                format!("{k}\n{snippet}{end}\n")
            })
            .collect::<String>();
        // The relay caps the entire excerpt, independently of local selection.
        let excerpt = if excerpt.chars().count() > 12000 {
            format!(
                "{}\n[Truncated excerpt]",
                excerpt.chars().take(11970).collect::<String>()
            )
        } else {
            excerpt
        };
        let mut remote = json!({"report":fields,"diagnostics":excerpt,"version":session["version"],"commit":session["commit"],"profile":session["profile"]["lineage"]});
        for key in ["version", "commit", "profile"] {
            scrub(&mut remote[key]);
        }
        Ok(Self {
            files,
            picture,
            remote,
            zip: f.zip,
            github: f.github,
        })
    }

    pub fn save_local(&self, root: &Path, dir: &Path) -> Result<PathBuf> {
        self.export(&folder(root, dir))
            .or_else(|_| self.export(&root.parent().unwrap_or(root).join("logs")))
    }
    pub fn export(&self, dir: &Path) -> Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let path = dir.join(format!("STA64_Report_{}_{}.zip", now(), &nonce()[..12]));
        let mut options = File::options();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(&path)?;
        let write = || -> Result<()> {
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            for (name, s) in &self.files {
                zip.start_file(name, opts)?;
                zip.write_all(s.as_bytes())?;
            }
            if let Some(bytes) = &self.picture {
                zip.start_file("screenshots/selected.png", opts)?;
                zip.write_all(bytes)?;
            }
            zip.finish()?.sync_all()?;
            Ok(())
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(&path);
            return Err(e);
        }
        Ok(path)
    }
}
/// Where to save a local report bundle: the active mod's `logs` folder, else a `logs`
/// folder beside the game executable, else the maintenance folder's own.
pub fn folder(root: &Path, dir: &Path) -> PathBuf {
    let private = read(&dir.join("private.json"));
    if let Some(id) = private["active"].as_str() {
        if let Some(info) = crate::mods::active(&private, id)
            && info.info_from_archive.is_none()
            && info.archives.is_empty()
            && !info.path.is_symlink()
        {
            return info.path.join("logs");
        }
        return root
            .join("mods")
            .join(update::digest(id.as_bytes()))
            .join("logs");
    }
    env::var_os("STA64_BOOTSTRAP")
        .map(PathBuf::from)
        .or_else(|| sibling("sta64").ok())
        .and_then(|p| p.parent().map(|dir| dir.join("logs")))
        .unwrap_or_else(|| root.join("logs"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitive_lines_are_removed_before_clipping_or_export() {
        let base = Fixture::new();
        let dir = &base.0;
        let log = format!("password={}hidden-value\nvisible", "x".repeat(66000));
        fs::write(dir.join("engine.log"), log).unwrap();
        save(
            &dir.join("session.json"),
            json!({"commit":"abc","private":"hidden-field","profile":{"lineage":"hidden-profile"}}),
        )
        .unwrap();
        let p = Preview::make(dir, Form {
            title: "Test".into(),
            category: "Crash".into(),
            logs: true,
            description: "to\u{200b}ken=hidden-invisible\napi\tkey=hidden-key\n\\Users\\hidden-name\\notes".into(),
            ..Default::default()
        }).unwrap();
        assert!(p.files["logs/sta64.log"].contains("visible"));
        assert!(p.files["session.json"].contains("abc"));
        assert!(!p.files.values().any(|v| v.contains("hidden-")));
        assert!(!p.remote.to_string().contains("hidden-"));
    }

    #[test]
    fn log_limits_and_public_preview_are_explicit() {
        let base = Fixture::new();
        let dir = &base.0;
        fs::write(
            dir.join("engine.log"),
            format!("first\n{}\nlast", "z".repeat(70_000)),
        )
        .unwrap();
        fs::write(
            dir.join("context.json"),
            r#"{"profile":{"lineage":"/private/mount"}}"#,
        )
        .unwrap();
        let preview = |extended| {
            Preview::make(
                dir,
                Form {
                    title: "Log test".into(),
                    category: "Crash".into(),
                    logs: true,
                    profile: true,
                    extended,
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let p = preview(false);
        assert!(p.files["logs/sta64.log"].starts_with("[Truncated"));
        assert!(p.files["logs/sta64.log"].ends_with("last"));
        assert!(!p.remote.to_string().contains("/private/mount"));
        assert!(
            p.remote["diagnostics"]
                .as_str()
                .unwrap()
                .contains("[Truncated excerpt]")
        );
        assert!(preview(true).files["logs/sta64.log"].starts_with("first"));
        File::create(dir.join("log-truncated")).unwrap();
        assert!(preview(true).files["logs/sta64.log"].starts_with("[Truncated"));
    }
    #[test]
    fn export_locations_follow_the_active_mod() {
        let base = Fixture::new();
        let folder_path = base.0.join("Data/Mods/Example");
        fs::create_dir_all(&folder_path).unwrap();
        fs::write(
            folder_path.join("info.ini"),
            "[Mod]\nName=Example\nStandalone=1",
        )
        .unwrap();
        save(
            &base.0.join("private.json"),
            json!({"install":base.0,"active":"Example"}),
        )
        .unwrap();
        assert_eq!(folder(&base.0, &base.0), folder_path.join("logs"));
        let bytes = sta_vfs::sta_write::pack(
            vec![("file".into(), sta_vfs::sta_write::Content::Data(vec![1]))],
            sta_vfs::sta_write::Compression::None,
        )
        .unwrap();
        fs::write(folder_path.join("Example.sta"), bytes).unwrap();
        assert_eq!(
            folder(&base.0, &base.0),
            base.0
                .join("mods")
                .join(update::digest(b"Example"))
                .join("logs")
        );
    }
    #[test]
    fn offline_zip_contains_only_reviewed_information() {
        let base = Fixture::new();
        let dir = &base.0;
        fs::write(dir.join("engine.log"),"test\n /home/example/me\naddress 192.0.2.1:82\nC:\\Users\\name\nsecret=test\n2001:db8::1").unwrap();
        save(
            &dir.join("context.json"),
            json!({"mods":["private mod"],"config":{"screen":123},"profile":{"lineage":"native"}}),
        )
        .unwrap();
        let form = Form {
            category: "Crash".into(),
            title: "Example".into(),
            logs: true,
            profile: true,
            ..Form::default()
        };
        let p = Preview::make(dir, form).unwrap();
        let text = p.remote.to_string();
        for forbidden in [
            "example/me",
            "192.0",
            "Users",
            "secret",
            "2001:",
            "private mod",
            "screen",
        ] {
            assert!(!text.contains(forbidden), "{text}")
        }
        assert!(text.contains("native"));
        let file = p.export(dir).unwrap();
        assert_ne!(p.export(dir).unwrap(), file);
        let mut archive = zip::ZipArchive::new(File::open(file).unwrap()).unwrap();
        assert_eq!(archive.len(), 4);
        for (name, expected) in p.files {
            let mut found = String::new();
            std::io::Read::read_to_string(&mut archive.by_name(&name).unwrap(), &mut found)
                .unwrap();
            assert_eq!(expected, found);
        }
    }
}
