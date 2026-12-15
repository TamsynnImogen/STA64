//! Use a copy of this test executable as the supervised client on both desktop OSes.
use std::{env, fs, path::PathBuf, process::Command};

#[test]
fn child() {
    let Ok(root) = env::var("STA64_SESSION") else {
        return;
    };
    let dir = PathBuf::from(root);
    let path = format!("/{}/synthetic/private", "home");
    eprintln!("simulated warning from {path}");
    match env::var("FIXTURE").unwrap().as_str() {
        "panic" => {
            fs::write(dir.join("crash.txt"), "Kind: panic\nBacktrace: test").unwrap();
            panic!("fixture")
        }
        "graphics" => {
            fs::write(
                dir.join("crash.txt"),
                "Kind: panic\nFailed to request device",
            )
            .unwrap();
            std::process::exit(1)
        }
        "trial-mismatch" => {
            fs::write(dir.join("ready"), r#"{"version":"different"}"#).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
        "trial-panic" => {
            fs::write(dir.join("crash.txt"), "Kind: panic").unwrap();
            std::process::exit(42)
        }
        "restart" => fs::write(dir.join("restart"), "").unwrap(),
        "failed" => std::process::exit(27),
        _ => (),
    }
}

#[test]
fn supervisor_observes_real_children_without_a_renderer_or_browser() {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).unwrap();
    let root = env::temp_dir().join(format!("supervisor-{:x}", u128::from_le_bytes(bytes)));
    fs::create_dir(&root).unwrap();
    let suffix = env::consts::EXE_SUFFIX;
    let helper = root.join(format!("sta64-maintenance{suffix}"));
    fs::copy(env!("CARGO_BIN_EXE_sta64-maintenance"), &helper).unwrap();
    fs::copy(
        env::current_exe().unwrap(),
        root.join(format!("sta64{suffix}")),
    )
    .unwrap();
    for (case, outcome) in [
        ("ok", "normal"),
        ("panic", "Rust panic"),
        ("failed", "unexpected termination"),
        ("graphics", "graphics initialization failure"),
        ("restart", "restart"),
        ("trial-clean", "update startup failed"),
        ("trial-panic", "Rust panic"),
        ("trial-mismatch", "update startup failed"),
    ] {
        let data = root.join(case);
        let mut cmd = Command::new(&helper);
        cmd.env_remove("STA64_TRIAL");
        let action = if case.starts_with("trial-") {
            cmd.env("STA64_TRIAL", "base");
            "managed"
        } else {
            "run"
        };
        let result = cmd
            .args([action, "--exact", "child", "--nocapture"])
            .env("CI", "1")
            .env("FIXTURE", case)
            .env("STA64_MAINTENANCE", &data)
            .output()
            .unwrap();
        assert_eq!(
            result.status.success(),
            matches!(case, "ok" | "restart"),
            "{result:?}"
        );
        let dir = fs::read_dir(&data)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join("session.json").is_file())
            .unwrap();
        let exit: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("exit.json")).unwrap()).unwrap();
        assert_eq!(exit["outcome"], outcome);
        if case == "trial-panic" {
            assert_eq!(exit["exit_code"], 42);
            assert_eq!(exit["trial_failure"], "exited before confirmation");
        } else if case == "trial-clean" {
            assert_eq!(exit["exit_code"], 0);
        } else if case == "trial-mismatch" {
            assert_eq!(exit["trial_failure"], "build identity mismatch");
        }
        assert!(!dir.join("pending").exists());
        assert!(
            !fs::read_to_string(dir.join("engine.log"))
                .unwrap()
                .contains("synthetic/private")
        );
    }
    fs::remove_file(root.join(format!("sta64{suffix}"))).unwrap();
    let data = root.join("missing");
    let result = Command::new(&helper)
        .arg("managed")
        .env("CI", "1")
        .env("STA64_MAINTENANCE", &data)
        .output()
        .unwrap();
    assert!(!result.status.success());
    let dir = fs::read_dir(data)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("session.json").is_file())
        .unwrap();
    let exit: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join("exit.json")).unwrap()).unwrap();
    assert_eq!(exit["outcome"], "engine launch failed");
    assert!(exit["exit_code"].is_null());
    assert!(!dir.join("pending").exists());
    fs::remove_dir_all(root).unwrap();
}
