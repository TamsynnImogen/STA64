//! The Windows executable carries STA64's icon and version info. `build.rs` only warns when it cannot embed them, so
//! this reads them back from the program.
#![cfg(windows)]

/// Where `needle` ends in `data`.
fn after(data: &[u8], needle: &[u8]) -> Option<usize> {
    data.windows(needle.len()).position(|w| w == needle).map(|i| i + needle.len())
}

/// The text a version string `key` has in the program: UTF-16, padded with zeros after the key.
fn version_text(exe: &[u8], key: &str) -> Option<String> {
    let key: Vec<u8> = key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let text = exe[after(exe, &key)?..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let text: Vec<u16> = text.skip_while(|c| *c == 0).take_while(|c| *c != 0).take(200).collect();
    Some(String::from_utf16_lossy(&text))
}

#[test]
fn the_program_carries_its_icon_and_version() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_sta64")).unwrap();
    assert_eq!(version_text(&exe, "ProductName").as_deref(), Some("STA64"));
    assert_eq!(version_text(&exe, "FileDescription").as_deref(), Some("STA64"));
    assert_eq!(version_text(&exe, "ProductVersion").as_deref(), Some(env!("CARGO_PKG_VERSION")));

    // An icon file's list: its length at byte 4, then 16 bytes per picture with the picture's size and place.
    let ico = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/icons/STA64.ico")).unwrap();
    let number = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    assert!(count > 0);
    for i in 0..count {
        let (size, place) = (number(6 + 16 * i + 8), number(6 + 16 * i + 12));
        assert!(after(&exe, &ico[place..place + size]).is_some(), "picture {i} of the icon is not in the program");
    }
}
