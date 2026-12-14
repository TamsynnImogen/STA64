//! Local-only UI. A fresh fragment capability authenticates same-origin requests.
//! No client-supplied path, executable, server URL or issue destination.
use super::*;
use report::Preview;
use std::io::Read;
use tiny_http::{Header, Method, Request, Response, Server};

fn open(target: &std::ffi::OsStr) -> Result<()> {
    #[cfg(windows)]
    let mut cmd = Command::new("explorer.exe");
    #[cfg(not(windows))]
    let mut cmd = Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    cmd.arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    Ok(())
}
fn header(r: &Request, key: &'static str) -> String {
    r.headers()
        .iter()
        .find(|v| v.field.equiv(key))
        .map(|v| v.value.to_string())
        .unwrap_or_default()
}
fn reply(r: Request, kind: &str, body: String) -> Result<()> {
    let mut response = Response::from_string(body);
    for (k, v) in [
        ("Content-Type", kind),
        ("Cache-Control", "no-store"),
        ("Referrer-Policy", "no-referrer"),
        ("X-Content-Type-Options", "nosniff"),
        (
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src blob: data:; connect-src 'self'; frame-ancestors 'none'; form-action 'none'; base-uri 'none'",
        ),
    ] {
        response.add_header(Header::from_bytes(k, v).unwrap());
    }
    r.respond(response)?;
    Ok(())
}
struct Dialog<'a> {
    root: &'a Path,
    dir: &'a Path,
    tab: &'a str,
    preview: Option<Preview>,
    path: Option<PathBuf>,
    issue: Option<Value>,
}
fn endpoint() -> Option<&'static str> {
    option_env!("STA64_REPORT_URL").filter(|s| s.starts_with("https://"))
}
fn submit(report: &Value) -> Result<Value> {
    let url = endpoint().ok_or("GitHub reporting isn't configured")?;
    let body = serde_json::to_vec(report)?;
    if body.len() > 49152 {
        return Err("Please shorten the report".into());
    }
    let bytes = update::agent(18, false)
        .post(url)
        .header("Content-Type", "application/json")
        .send(&body)?
        .body_mut()
        .with_config()
        .limit(2048)
        .read_to_vec()?;
    let response: Value = serde_json::from_slice(&bytes)?;
    let number = response["number"].as_u64().ok_or("No issue confirmation")?;
    Ok(
        json!({"number":number,"url":format!("https://github.com/TamsynnImogen/STA64/issues/{number}")}),
    )
}
impl Dialog<'_> {
    fn approve(
        &mut self,
        save_only: bool,
        submit: impl FnOnce(&Value) -> Result<Value>,
    ) -> Result<Value> {
        let preview = self.preview.as_ref().ok_or("Preview the report first")?;
        let mut errors = Vec::new();
        if (preview.zip || save_only) && self.path.is_none() {
            match preview.save_local(self.root, self.dir) {
                Ok(p) => self.path = Some(p),
                Err(e) => errors.push(format!("ZIP could not be saved. {e}")),
            }
        }
        if !save_only && preview.github && self.issue.is_none() {
            match submit(&preview.remote) {
                Ok(v) => self.issue = Some(v),
                Err(_) => {
                    errors.push("GitHub submission not confirmed. Save locally or retry.".into())
                }
            }
        }
        if errors.is_empty() && (self.path.is_some() || self.issue.is_some()) {
            draft::discard(self.dir)?;
        }
        Ok(json!({"path":self.path,"issue":self.issue,"errors":errors}))
    }
    fn handle(&mut self, path: &str, data: Value) -> Result<Value> {
        let _preferences = matches!(path, "/settings" | "/quiet")
            .then(|| session::lock(&self.root.join("settings.lock")))
            .transpose()?;
        let mut settings = Settings::load(self.root);
        match path {
            "/init" => Ok(
                json!({"draft":draft::load(self.dir,settings.draft_days),"tab":self.tab,"version":version(),"build":channel(),"categories":report::CATEGORIES,"exit":read(&self.dir.join("exit.json"))["outcome"],"settings":settings,"online":endpoint().is_some(),"update":update::status(&update::installation(self.root)?)}),
            ),
            "/draft" | "/leave" => {
                if data.is_object() {
                    draft::store(self.dir, &data, settings.draft_days)?;
                }
                Ok(json!({}))
            }
            "/discard" => {
                draft::discard(self.dir)?;
                self.preview = None;
                Ok(json!({}))
            }
            "/preview" => {
                draft::store(self.dir, &data, settings.draft_days)?;
                let preview = Preview::make(self.dir, serde_json::from_value(data)?)?;
                let value = json!({"local":preview.files,"issue":if preview.github{Some(&preview.remote)}else{None}});
                self.preview = Some(preview);
                self.path = None;
                self.issue = None;
                Ok(value)
            }
            "/approve" | "/save" => self.approve(path == "/save", submit),
            "/open" => {
                let folder = self
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(Path::to_owned)
                    .unwrap_or_else(|| report::folder(self.root, self.dir));
                fs::create_dir_all(&folder)?;
                open(folder.as_os_str())?;
                Ok(json!({}))
            }
            "/settings" => {
                // The mod page may have changed pins since this preferences form opened.
                let mut edited: Settings = serde_json::from_value(data)?;
                edited.pins = settings.pins;
                edited.ignore = settings.ignore;
                edited.store(self.root)?;
                if edited.draft_days != settings.draft_days {
                    for dir in draft::sessions(self.root) {
                        draft::load(&dir, edited.draft_days);
                    }
                }
                Ok(json!({}))
            }
            "/quiet" => {
                if settings.mode() == Mode::Always {
                    settings.mode = Some(Mode::Unexpected);
                    settings.store(self.root)?;
                }
                Ok(json!({}))
            }
            "/engine" => update::action(&update::installation(self.root)?, &settings, &data),
            "/mods" => crate::mods::action(self.root, self.dir, &data),
            "/close" => Ok(json!({})),
            _ => Err("Invalid request".into()),
        }
    }
}
pub fn show(root: &Path, dir: &Path, tab: &str) -> Result<()> {
    let _lock = session::lock(&dir.join("dialog.lock"))
        .map_err(|_| "Reporter already open for this session")?;
    let server = Server::http("127.0.0.1:0")?;
    let host = server.server_addr().to_ip().unwrap().to_string();
    let origin = format!("http://{host}");
    let key = nonce();
    let url = format!("{origin}/#{key}");
    if let Err(error) = open(std::ffi::OsStr::new(&url)) {
        return Err(format!(
            "Browser launch failed ({error}). Use sta64-maintenance sessions and export."
        )
        .into());
    }
    let mut dialog = Dialog {
        root,
        dir,
        tab,
        preview: None,
        path: None,
        issue: None,
    };
    let mut connected = false;
    let mut leaving = false;
    while let Some(mut r) = server.recv_timeout(Duration::from_secs(if leaving {
        5
    } else if connected {
        1800
    } else {
        15
    }))? {
        let path = r.url().to_string();
        if header(&r, "Host") == host {
            if r.method() == &Method::Get {
                let asset = match path.as_str() {
                    "/" => Some(("text/html; charset=utf-8", include_str!("index.html"))),
                    "/app.js" => Some(("text/javascript; charset=utf-8", include_str!("app.js"))),
                    "/style.css" => Some(("text/css", include_str!("style.css"))),
                    _ => None,
                };
                if let Some((kind, body)) = asset {
                    reply(r, kind, body.into())?;
                    continue;
                }
            }
            if r.method() == &Method::Post
                && header(&r, "Origin") == origin
                && header(&r, "X-Session") == key
                && r.body_length().is_some_and(|n| n <= 6_000_000)
            {
                connected = true;
                if path == "/leave" || path == "/init" {
                    leaving = path == "/leave";
                }
                let result = serde_json::from_reader(r.as_reader().take(6_000_000))
                    .map_err(Into::into)
                    .and_then(|v| dialog.handle(&path, v));
                let _ = reply(
                    r,
                    "application/json",
                    result
                        .unwrap_or_else(|e| json!({"error":e.to_string()}))
                        .to_string(),
                );
                if path == "/close" {
                    break;
                }
                continue;
            }
        }
        let _ = r.respond(Response::empty(403));
    }
    if !connected {
        return Err("No browser connection. Use sta64-maintenance sessions and export.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_and_unavailable_relay_preserve_preview() {
        let base = Fixture::new();
        let dir = base.0.join("session");
        fs::create_dir(&dir).unwrap();
        let mut dialog = Dialog {
            root: &base.0,
            dir: &dir,
            tab: "report",
            preview: None,
            path: None,
            issue: None,
        };
        let stale = dialog.handle("/init", Value::Null).unwrap()["settings"].clone();
        Settings {
            pins: vec!["fixture".into()],
            ..Settings::default()
        }
        .store(&base.0)
        .unwrap();
        dialog.handle("/settings", stale).unwrap();
        assert_eq!(Settings::load(&base.0).pins, ["fixture"]);
        let data =
            json!({"title":"Synthetic","category":"Crash","description":"Please retain this text"});
        dialog.handle("/preview", data.clone()).unwrap();
        let result = dialog.handle("/approve", Value::Null).unwrap();
        assert!(result["path"].is_null() && result["issue"].is_null());
        // Use a failing transport independently of any production build configuration.
        let mut online = data;
        online["github"] = json!(true);
        dialog.handle("/preview", online).unwrap();
        let result = dialog
            .approve(false, |_| Err("mock unavailable".into()))
            .unwrap();
        assert_eq!(result["errors"].as_array().unwrap().len(), 1);
        let recovered = dialog.handle("/init", Value::Null).unwrap();
        assert_eq!(recovered["draft"]["description"], "Please retain this text");
        assert!(recovered["draft"]["github"].is_null());
        assert_eq!(
            dialog.preview.as_ref().unwrap().remote["report"]["description"],
            "Please retain this text"
        );
        let mock = |_: &Value| Ok(json!({"number":17}));
        assert_eq!(dialog.approve(false, mock).unwrap()["issue"]["number"], 17);
        assert_eq!(
            dialog.approve(false, |_| panic!("duplicate POST")).unwrap()["issue"]["number"],
            17
        );
    }
}
