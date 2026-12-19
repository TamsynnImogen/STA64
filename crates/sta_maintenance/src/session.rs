//! One supervised game launch (the `managed` job): start the engine, keep a bounded and
//! redacted copy of its log, classify how it ended, and offer a bug report when it did not
//! end normally.
//!
//! Each launch gets a private `session-<time>-<nonce>` folder. File locks in it (`lock`,
//! `child`, `dialog.lock`) mark a session as live, so a second supervisor never reports on
//! or deletes a game that is still running. A `pending` file stays until the report decision
//! is made, and an interrupted session is offered again at the next launch.

use super::*;
use std::{
    ffi::OsString,
    io::Read,
    process::{ExitStatus, Stdio},
    thread,
    time::Instant,
};

/// How the game ended, as the report and the crash prompt name it: a normal exit or a
/// requested restart, an external termination, a native crash (by signal or Windows
/// exception code), a graphics start-up failure, a Rust panic (from the game's
/// `crash.txt`), or an unexpected termination when nothing else fits.
fn classify(status: ExitStatus, dir: &Path) -> &'static str {
    if status.success() {
        return if dir.join("restart").exists() {
            "restart"
        } else {
            "normal"
        };
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        match status.signal() {
            Some(2 | 9 | 15 | 1) => return "external termination",
            Some(4 | 7 | 8 | 11) => return "native crash",
            _ => (),
        }
    }
    match status.code().map(|v| v as u32) {
        Some(0xc0000005 | 0xc000001d | 0xc0000094 | 0xc00000fd) => return "native crash",
        Some(0xc000013a) => return "external termination",
        _ => (),
    }
    if let Ok(s) = fs::read_to_string(dir.join("crash.txt")) {
        if !dir.join("ready").exists()
            && [
                "no suitable gpu",
                "unable to find a gpu",
                "failed to request device",
                "failed to create instance",
                "failed to initialize graphics",
            ]
            .iter()
            .any(|word| s.to_lowercase().contains(word))
        {
            return "graphics initialization failure";
        }
        if s.contains("Kind: panic") {
            return "Rust panic";
        }
    }
    "unexpected termination"
}
/// Whether to offer a report for an ending of this kind under the player's report setting.
fn prompt(mode: &Mode, kind: &str) -> bool {
    match kind {
        "restart" => false,
        "normal" => *mode == Mode::Always,
        _ => *mode != Mode::Manual,
    }
}

/// Takes an exclusive, non-blocking file lock, creating the file if needed. The lock
/// lasts as long as the returned handle; failing means another process holds it.
pub fn lock(path: &Path) -> Result<File> {
    let f = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    f.try_lock()?;
    Ok(f)
}
// A still-running sibling session (including a child orphaned by its
// supervisor) must never be reported or aged out.
/// Goes through earlier session folders: returns the ones that ended without a report
/// decision (still `pending`, or with an unfinished draft) and deletes the supervisor's own
/// files from finished ones beyond the newest `retain`.
fn recover(root: &Path, retain: usize) -> Vec<PathBuf> {
    let dirs = draft::sessions(root);
    let days = Settings::load(root).draft_days;
    let mut count = 0;
    let mut interrupted = vec![];
    for dir in dirs {
        let (Ok(_guard), Ok(_child)) = (lock(&dir.join("lock")), lock(&dir.join("child"))) else {
            continue;
        };
        let Ok(_dialog) = lock(&dir.join("dialog.lock")) else {
            continue;
        };
        let unfinished = !draft::load(&dir, days).is_null();
        if dir.join("pending").exists() || unfinished {
            if !dir.join("exit.json").exists() {
                let _ = save(
                    &dir.join("exit.json"),
                    json!({"outcome":"interrupted session","exit_code":null}),
                );
            }
            interrupted.push(dir);
        } else {
            count += 1;
            if count > retain && dir.join("exit.json").is_file() {
                // Only supervisor-owned files. Never remove exports or unknown files.
                for name in [
                    "dialog.lock",
                    "engine.log",
                    "log-truncated",
                    "crash.txt",
                    "session.json",
                    "exit.json",
                    "context.json",
                    "private.json",
                    "ready",
                    "ready.tmp",
                    "restart",
                    "lock",
                    "child",
                ] {
                    let _ = fs::remove_file(dir.join(name));
                }
                let _ = fs::remove_dir(dir);
            }
        }
    }
    interrupted
}
fn offer(root: &Path, dir: &Path) -> bool {
    match web::show(root, dir, "report") {
        Ok(()) => true,
        Err(e) => {
            eprintln!("STA64 report pending. {e}");
            false
        }
    }
}
/// Bytes of the game's stderr kept in `engine.log`: only the most recent part is retained.
const LOG_LIMIT: usize = 262144;

// A retained suffix can begin after the sensitive marker on a long line.
// Never pass an unidentified first fragment to the redactor.
fn retain_tail(tail: &mut Vec<u8>, chunk: &[u8], partial: &mut bool) -> bool {
    tail.extend_from_slice(chunk);
    if tail.len() <= LOG_LIMIT {
        return false;
    }
    let cut = tail.len() - LOG_LIMIT;
    *partial = tail[cut - 1] != b'\n';
    tail.drain(..cut);
    true
}

fn complete_lines(tail: &[u8], partial: bool) -> &[u8] {
    if partial {
        tail.iter()
            .position(|&b| b == b'\n')
            .map_or(&[], |i| &tail[i + 1..])
    } else {
        tail
    }
}

fn collect(mut pipe: impl Read, path: PathBuf) {
    let mut buf = [0; 8192];
    let mut tail = Vec::new();
    let mut partial = false;
    let mut last = Instant::now();
    while let Ok(n) = pipe.read(&mut buf) {
        if n == 0 {
            break;
        }
        let _ = std::io::stderr().write_all(&buf[..n]);
        // Backtraces and panic details have their own, separate opt-in.
        if path.with_file_name("crash.txt").exists() {
            continue;
        }
        if retain_tail(&mut tail, &buf[..n], &mut partial) {
            let _ = File::create_new(path.with_file_name("log-truncated"));
        }
        if last.elapsed() > Duration::from_secs(2) {
            let _ = fs::write(
                &path,
                report::clean(&String::from_utf8_lossy(complete_lines(&tail, partial))),
            );
            last = Instant::now();
        }
    }
    let _ = fs::write(
        path,
        report::clean(&String::from_utf8_lossy(complete_lines(&tail, partial))),
    );
}
/// The `managed` job: recovers earlier sessions, creates this launch's session folder,
/// starts `sta64` with `args`, collects its stderr, and when it exits records the outcome in
/// `exit.json` and offers a report if the setting asks for one. Under `STA64_TRIAL` it also
/// confirms or fails a staged update, depending on whether the new build reports itself ready
/// in time. Returns the exit code to pass on.
pub fn supervise(root: &Path, args: Vec<OsString>) -> Result<i32> {
    let settings = Settings::load(root);
    let updates = update::installation(root)?;
    let quiet = automated();
    let mode = if quiet { Mode::Manual } else { settings.mode() };
    let shared = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("games.lock"))?;
    shared.lock_shared()?;
    // Recovery can open a browser and wait for a user. Never put it
    // between an update request and the trial or fallback engine.
    let old =
        if quiet || env::var_os("STA64_TRIAL").is_some() || env::var_os("STA64_ROLLBACK").is_some()
        {
            Vec::new()
        } else {
            recover(root, settings.retain.into())
        };
    for dir in old {
        let Ok(_claim) = lock(&dir.join("lock")) else {
            continue;
        };
        let exit = read(&dir.join("exit.json"));
        if !dir.join("pending").exists() && draft::load(&dir, settings.draft_days).is_null() {
            continue;
        }
        if prompt(
            &mode,
            exit["outcome"].as_str().unwrap_or("interrupted session"),
        ) && !offer(root, &dir)
        {
            continue;
        }
        let _ = fs::remove_file(dir.join("pending"));
    }
    let dir = root.join(format!("session-{:012}-{}", now(), nonce()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(&dir)?;
    let _guard = lock(&dir.join("lock"))?;
    File::create_new(dir.join("pending"))?;
    let start = Instant::now();
    save(
        &dir.join("session.json"),
        json!({"version":version(),"commit":option_env!("STA64_GIT_COMMIT"),"build_epoch":option_env!("SOURCE_DATE_EPOCH"),"channel":channel(),"started":now()}),
    )?;
    let mut child = match Command::new(sibling("sta64")?)
        .args(&args)
        .env("STA64_SESSION", &dir)
        .env("STA64_UPDATE_DIR", &updates)
        .stderr(Stdio::piped())
        .env_remove("STA64_ROLLBACK")
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            save(
                &dir.join("exit.json"),
                json!({"outcome":"engine launch failed","exit_code":null,
                    "os_error":error.raw_os_error(),"seconds":start.elapsed().as_secs()}),
            )?;
            if mode == Mode::Manual {
                let _ = fs::remove_file(dir.join("pending"));
            }
            return Err(error.into());
        }
    };
    let path = dir.join("engine.log");
    let pipe = child.stderr.take().unwrap();
    let log = thread::spawn(move || collect(pipe, path));
    if !quiet {
        if env::var_os("STA64_TRIAL").is_none() {
            update::background(&updates, &settings);
        }
        if settings.mod_check {
            let (base, folder) = (root.to_owned(), dir.clone());
            thread::spawn(move || {
                for _ in 0..120 {
                    if folder.join("private.json").exists() {
                        let _ = crate::mods::action(&base, &folder, &json!({"action":"auto"}));
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            });
        }
    }
    let mut failed_trial = None;
    if let Ok(trial) = env::var("STA64_TRIAL") {
        loop {
            if child.try_wait()?.is_some() {
                failed_trial = Some("exited before confirmation");
                break;
            }
            if dir.join("ready").exists() {
                let marker = read(&dir.join("ready"));
                if env::var("STA64_EXPECTED_VERSION").is_ok_and(|v| v != version())
                    || marker["version"] != version()
                    || marker["commit"] != json!(option_env!("STA64_GIT_COMMIT"))
                {
                    failed_trial = Some("build identity mismatch");
                } else if child.try_wait()?.is_some() {
                    failed_trial = Some("exited before confirmation");
                } else if update::confirm(&updates, &trial, Settings::load(root).keep).is_err() {
                    failed_trial = Some("activation failed");
                }
                break;
            }
            if start.elapsed() > Duration::from_secs(120) {
                failed_trial = Some("startup timed out");
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    let stopped_by_helper =
        failed_trial.is_some() && child.try_wait()?.is_none() && child.kill().is_ok();
    let status = child.wait()?;
    // A descendant can inherit stderr. Don't block forever waiting for EOF.
    for _ in 0..20 {
        if log.is_finished() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    if let Some(reason) = failed_trial {
        // A failed trial is an observed exit, not an abandoned session.
        // Leave any prompt to the restored game so rollback cannot block on it.
        let outcome = if stopped_by_helper || status.success() {
            "update startup failed"
        } else {
            classify(status, &dir)
        };
        save(
            &dir.join("exit.json"),
            json!({"outcome":outcome,"trial_failure":reason,"exit_code":status.code(),
                "status":status.to_string(),"seconds":start.elapsed().as_secs()}),
        )?;
        if quiet || Settings::load(root).mode() == Mode::Manual {
            let _ = fs::remove_file(dir.join("pending"));
        }
        return Ok(1);
    }
    if status.success() && update::queued(&updates) && !Settings::load(root).pin {
        let _ = File::create_new(dir.join("restart"));
    }
    let kind = classify(status, &dir);
    save(
        &dir.join("exit.json"),
        json!({"outcome":kind,"exit_code":status.code(),"status":status.to_string(),"seconds":start.elapsed().as_secs()}),
    )?;
    if !prompt(&Settings::load(root).mode(), kind) || quiet || offer(root, &dir) {
        let _ = fs::remove_file(dir.join("pending"));
    }
    if !quiet && status.success() {
        drop(shared);
        if let Ok(exclusive) = lock(&root.join("games.lock")) {
            if let Err(e) = crate::mods::apply(root, &dir) {
                eprintln!("Mod update deferred: {e}")
            }
            drop(exclusive);
        } else {
            return Ok(0);
        }
        if !Settings::load(root).pin {
            return update::after_exit(&updates, &args);
        }
    }
    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rotated_log_omits_an_incomplete_leading_line() {
        let raw = format!("password={}private-part\nsafe line\n", "x".repeat(262144));
        let mut tail = Vec::new();
        let mut partial = false;
        for chunk in raw.as_bytes().chunks(8192) {
            retain_tail(&mut tail, chunk, &mut partial);
        }
        assert_eq!(complete_lines(&tail, partial), b"safe line\n");
        let mut exact = b"skip me\n".to_vec();
        partial = false;
        retain_tail(&mut exact, &vec![b'x'; 262144], &mut partial);
        assert_eq!(complete_lines(&exact, partial).len(), 262144);
    }

    #[test]
    fn a_draft_survives_log_rotation_and_an_open_reporter_has_exclusive_use() {
        let base = Fixture::new();
        let dir = base.0.join("session-old");
        fs::create_dir(&dir).unwrap();
        save(&dir.join("exit.json"), json!({"outcome":"normal"})).unwrap();
        draft::store(&dir, &json!({"description":"Keep this"}), 7).unwrap();
        let active = lock(&dir.join("dialog.lock")).unwrap();
        assert!(recover(&base.0, 0).is_empty());
        assert!(lock(&dir.join("dialog.lock")).is_err());
        drop(active);
        assert_eq!(recover(&base.0, 0), vec![dir.clone()]);
        assert_eq!(read(&dir.join("exit.json"))["outcome"], "normal");
        draft::discard(&dir).unwrap();
        assert!(recover(&base.0, 0).is_empty());
        assert!(!dir.join("exit.json").exists());
    }
    #[test]
    fn abandoned_is_distinct_from_live_and_finished() {
        let base = Fixture::new();
        let dir = base.0.join("session-example");
        fs::create_dir(&dir).unwrap();
        File::create_new(dir.join("pending")).unwrap();
        let live = lock(&dir.join("child")).unwrap();
        assert!(recover(&base.0, 0).is_empty());
        drop(live);
        assert_eq!(recover(&base.0, 0), vec![dir.clone()]);
        assert_eq!(
            read(&dir.join("exit.json"))["outcome"],
            "interrupted session"
        );
        fs::remove_file(dir.join("pending")).unwrap();
        fs::write(dir.join("manual.zip"), "keep").unwrap();
        assert!(recover(&base.0, 0).is_empty());
        assert!(dir.join("manual.zip").exists());
        assert!(!prompt(&Mode::Unexpected, "normal"));
        assert!(!prompt(&Mode::Always, "restart"));
        assert!(!prompt(&Mode::Manual, "Rust panic"));
        assert!(prompt(&Mode::Always, "normal"));
        assert!(prompt(&Mode::Unexpected, "native crash"));
    }
    #[cfg(unix)]
    #[test]
    fn termination_signals() {
        use std::os::unix::process::ExitStatusExt;
        let d = Fixture::new();
        for (sig, expected) in [
            (15, "external termination"),
            (9, "external termination"),
            (11, "native crash"),
        ] {
            assert_eq!(classify(ExitStatus::from_raw(sig), &d.0), expected);
        }
    }
}
