//! Decoding the games' text files. They are Windows-1252; STA64's own files and newer mods are UTF-8.

/// Windows-1252 code points for bytes 0x80..=0x9F (the rest equal Latin-1).
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{8D}', '\u{017D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{9D}', '\u{017E}', '\u{0178}',
];

/// Decodes a game text file: UTF-8 when it is valid, else Windows-1252.
pub fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252_HIGH[(b - 0x80) as usize],
                _ => b as char,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::decode_text;

    /// A byte order mark is dropped before the choice between UTF-8 and Windows-1252, so the first line of a
    /// file saved with one still reads as written in either encoding.
    #[test]
    fn a_byte_order_mark_is_dropped_in_either_encoding() {
        assert_eq!(decode_text("\u{feff}[mod]\nName=Gr\u{fc}n".as_bytes()), "[mod]\nName=Gr\u{fc}n");
        assert_eq!(decode_text(b"\xef\xbb\xbf[mod]\nName=Gr\xfcn \x80"), "[mod]\nName=Gr\u{fc}n \u{20ac}");
        assert_eq!(decode_text(b"Gr\xfcn"), "Gr\u{fc}n");
    }
}
