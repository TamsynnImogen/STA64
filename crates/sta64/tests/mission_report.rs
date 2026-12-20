//! The package smoke check must distinguish an inventory from a failed mount.
use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn report_requires_maps_and_reports_partial_failure() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("sta64-report-{}-{stamp}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let install = tmp.join("install");
    let maps = install.join("Data/bzn");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_sta64"))
            .arg("--install-root")
            .arg(&install)
            .arg("--mission-report")
            .env("STA64_DATA_DIR", tmp.join("user"))
            .env("STA64_AUTOMATED", "1")
            .output()
            .unwrap()
    };
    assert_eq!(run().status.code(), Some(1), "missing installation");
    fs::create_dir_all(&maps).unwrap();
    assert_eq!(run().status.code(), Some(1), "empty installation");

    let bytes = sta_bzn::write::write(&sta_bzn::Map::default()).unwrap();
    fs::write(maps.join("survey.bzn"), bytes).unwrap();
    let complete = run();
    assert!(complete.status.success(), "{complete:?}");
    assert!(String::from_utf8_lossy(&complete.stdout).contains("1 without a script"));

    fs::write(maps.join("broken.bzn"), b"invalid map").unwrap();
    let partial = run();
    assert_eq!(partial.status.code(), Some(1), "{partial:?}");
    let output = String::from_utf8_lossy(&partial.stdout);
    assert!(
        output.contains("unreadable") && output.contains("survey.bzn"),
        "{output}"
    );
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn direct_data_launch_mounts_the_selected_mod_from_arguments_or_a_managed_session() {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("sta64-host-{}-{stamp}", std::process::id()));
    let data = tmp.join("Game Folder/Data");
    let child = data.join("Mods/Survey Mod");
    fs::create_dir_all(child.join("bzn")).unwrap();
    fs::write(child.join("info.ini"), "[Mod]\nstandalone=1\n").unwrap();
    let bytes = sta_bzn::write::write(&sta_bzn::Map::default()).unwrap();
    fs::write(child.join("bzn/survey.bzn"), bytes).unwrap();

    for managed in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sta64"));
        if managed {
            cmd.env("STA64_SESSION", &tmp)
                .env("STA64_CONTENT_ROOT", &data);
        } else {
            cmd.arg("--install-root").arg(&data);
        }
        let report = cmd
            .args(["--mod", "Survey Mod", "--mission-report"])
            .env("STA64_DATA_DIR", tmp.join("user"))
            .env("STA64_AUTOMATED", "1")
            .output()
            .unwrap();
        assert!(report.status.success(), "{report:?}");
        let output = String::from_utf8_lossy(&report.stdout);
        assert!(
            output.contains("Mounted: Survey Mod") && output.contains("survey.bzn"),
            "{output}"
        );
    }
    fs::remove_dir_all(tmp).unwrap();
}
