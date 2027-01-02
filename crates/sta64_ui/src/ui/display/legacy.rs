//! Import the base installation's Windows display preference on first use.
use std::path::Path;

pub(super) fn adapter(root: &Path) -> Option<String> {
    let data = sta_vfs::install_data_dir(root)?;
    let bytes = std::fs::read(data.join("A2FORenderer.ini")).ok()?;
    let text = if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let (words, remainder) = bytes.as_chunks::<2>();
        if !remainder.is_empty() {
            return None;
        }
        String::from_utf16(
            &words
                .iter()
                .map(|w| u16::from_le_bytes(*w))
                .collect::<Vec<_>>(),
        )
        .ok()?
    } else {
        sta_content::strings::decode_text(&bytes)
    };
    let ini = sta_vfs::mods::Ini::parse(&text);
    let name = ini.get("Display", "GameMonitorDevice")?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_uses_only_the_host_display_setting_and_accepts_unicode_ini() {
        let root =
            std::env::temp_dir().join(format!("sta64-legacy-display-{}", std::process::id()));
        let data = root.join("Data");
        let layer = data.join("Mods").join("example");
        std::fs::create_dir_all(&layer).unwrap();
        let body = "[Display]\r\nGameMonitorDevice=\\\\.\\DISPLAY12\r\n";
        std::fs::write(layer.join("A2FORenderer.ini"), body).unwrap();
        assert!(adapter(&root).is_none());
        let file = data.join("A2FORenderer.ini");
        for bytes in [
            body.as_bytes().to_vec(),
            [0xff, 0xfe]
                .into_iter()
                .chain(body.encode_utf16().flat_map(u16::to_le_bytes))
                .collect(),
        ] {
            std::fs::write(&file, &bytes).unwrap();
            assert_eq!(adapter(&root).as_deref(), Some(r"\\.\DISPLAY12"));
            assert_eq!(adapter(&data), adapter(&root));
            assert_eq!(std::fs::read(&file).unwrap(), bytes);
        }
        std::fs::write(&file, "[Display]\nGameMonitorDevice=\n").unwrap();
        assert!(adapter(&root).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
