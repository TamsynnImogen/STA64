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

    // The profile line of the start-up log names the active mod and its parents, or says that none is active: a mod may
    // carry its host's name and version. Before: the same line with and without the mod.
    let child = data.join("Mods/Survey Child");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join("info.ini"), "[Mod]\nParentMod=Survey Mod\n").unwrap();
    for (selected, want) in [
        (None, "; no mod active"),
        (Some("Survey Mod"), "; active mod Survey Mod"),
        (Some("Survey Child"), "; active mod Survey Child over Survey Mod"),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sta64"));
        cmd.arg("--install-root").arg(&data);
        if let Some(name) = selected {
            cmd.args(["--mod", name]);
        }
        let report = cmd
            .args(["--where", "bzn/survey.bzn"])
            .env("STA64_DATA_DIR", tmp.join("user"))
            .env("STA64_AUTOMATED", "1")
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&report.stdout);
        let profile = output.lines().find(|line| line.starts_with("Profile: "));
        assert!(profile.is_some_and(|line| line.ends_with(want)), "{selected:?}: {output}");
    }
    fs::remove_dir_all(tmp).unwrap();
}

/// The executable location supplies the default. Neither the process working
/// directory nor the presence of a hook DLL identifies the active host.
#[test]
fn executable_beside_or_inside_data_mounts_identical_layers_from_another_directory() {
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_sta64"));
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = exe
        .parent()
        .unwrap()
        .join(format!("host test {}-{stamp}", std::process::id()));
    let install = tmp.join("Game");
    let data = install.join("Data");
    let cwd = tmp.join("Other");
    fs::create_dir_all(cwd.join("Data")).unwrap();
    let bytes = sta_bzn::write::write(&sta_bzn::Map::default()).unwrap();
    for (layer, name, ini) in [
        (data.clone(), "base", "[Mod]\nAssetVersion=40000\n"),
        (data.join("Mods/Parent"), "parent", "[Mod]\n"),
        (
            data.join("Mods/Child"),
            "child",
            "[Mod]\nParentMod=Parent\n",
        ),
    ] {
        fs::create_dir_all(layer.join("bzn")).unwrap();
        fs::write(layer.join("info.ini"), ini).unwrap();
        fs::write(layer.join(format!("bzn/{name}.bzn")), &bytes).unwrap();
    }
    fs::write(install.join("FleetOpsHook.dll"), []).unwrap();
    let run = |program: &std::path::Path, explicit: bool| {
        let mut cmd = Command::new(program);
        if explicit {
            cmd.arg("--install-root").arg(&install);
        }
        let report = cmd
            .current_dir(&cwd)
            .env_remove("STA64_SESSION")
            .env_remove("STA64_CONTENT_ROOT")
            .env("STA64_DATA_DIR", tmp.join("user"))
            .args(["--mod", "Child", "--mission-report"])
            .output()
            .unwrap();
        assert!(report.status.success(), "{report:?}");
        let text = String::from_utf8(report.stdout).unwrap();
        assert!(
            text.contains("3 maps:") && text.contains("Child -> Parent -> Data"),
            "{text}"
        );
        text[text.find("Mounted:").unwrap()..].to_owned()
    };
    let reference = run(exe, true);
    for folder in [&install, &data] {
        let local = folder.join(exe.file_name().unwrap());
        fs::hard_link(exe, &local)
            .or_else(|_| fs::copy(exe, &local).map(|_| ()))
            .unwrap();
        assert_eq!(run(&local, false), reference);
        fs::write(data.join("FleetOpsHook.dll"), []).unwrap();
        assert_eq!(run(&local, false), reference);
        fs::remove_file(data.join("FleetOpsHook.dll")).unwrap();
        fs::remove_file(local).unwrap();
    }
    fs::remove_dir_all(tmp).unwrap();
}
