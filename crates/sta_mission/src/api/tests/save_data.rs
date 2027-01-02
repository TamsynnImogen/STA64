//! `Save` and `Load` of MMM's loader (ADR 0010 V9), as its source gives them. Made-up values.

use sta_content::{ContentDb, Profile};

use super::*;

fn runtime(profile: Profile) -> MissionRuntime {
    let db = Arc::new(ContentDb::builder().profile(profile).build().unwrap());
    let cfg = MissionConfig { content: Some(db), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

#[test]
fn save_write_appends_what_load_reads_back_after_a_commit() {
    let rt = runtime(Profile::Fo4);
    // Nothing committed: every byte is zero.
    let empty: (String, f64, bool, i64) = rt.eval("Load:load(); return Load:readString(), Load:readNumber(), Load:readBoolean(), Load.position").unwrap();
    assert_eq!(empty, (String::new(), 0.0, false, 6));
    let wrote: (bool, bool, bool, i64) = rt.eval("return Save:write('ab'), Save:write(2.5), Save:write(true), Save.position").unwrap();
    assert_eq!(wrote, (true, true, true, 8));
    let early: String = rt.eval("Load:load(); Load.position = 0; return Load:readString()").unwrap();
    assert_eq!(early, "", "a write is nothing until it is committed");
    let read: (String, f64, bool, i64) = rt
        .eval("Save:save(); Load:load(); Load.position = 0; return Load:readString(), Load:readNumber(), Load:readBoolean(), Load.position")
        .unwrap();
    assert_eq!(read, ("ab".into(), 2.5, true, 8));
    // A number is kept as a 4-byte float.
    let rounded: bool = rt.eval("Save.position = 0; Save:write(0.1); Save:save(); Load:load(); Load.position = 0; return Load:readNumber() ~= 0.1").unwrap();
    assert!(rounded);
    // The commit ends at the write position.
    let cut: String = rt.eval("Load.position = 4; return Load:readString()").unwrap();
    assert_eq!(cut, "", "bytes past the position were not committed");
}

#[test]
fn a_write_that_would_fill_the_buffer_is_refused() {
    let rt = runtime(Profile::Fo4);
    let answers: (bool, bool, bool, i64) = rt
        .eval("Save.position = 31870; return Save:write(1), Save:write(true), Save:write(''), Save.position")
        .unwrap();
    assert_eq!(answers, (true, false, false, 31874));
}

#[test]
fn only_a_game_with_the_loader_has_the_save_objects() {
    assert!(runtime(Profile::Sta2Classic).eval::<bool>("return rawget(_G, 'Save') == nil and rawget(_G, 'Load') == nil").unwrap());
}
