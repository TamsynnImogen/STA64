//! Keeps the translated text ([`crate::shared::i18n`]) in step with the language and the mounted install, and
//! checks that the UI's code shows no literal text.

use bevy::prelude::*;

// Temporary, until INT-11: moved to `shared/` (ADR 0016 K3, K5).
pub use crate::shared::i18n::{Language, Strings, tooltip_key, tr, trf};

/// Reloads the table when [`Language`] or the mounted install changes.
/// With no install the table stays empty.
fn reload(
    lang: Res<Language>,
    vfs: Option<Res<crate::shared::mounted::Mounted>>,
    mut strings: ResMut<Strings>,
    mut had_mount: Local<bool>,
) {
    let mounted = vfs.is_some();
    let mount_changed = vfs.as_ref().is_some_and(|v| v.is_changed()) || *had_mount != mounted;
    *had_mount = mounted;
    if !lang.is_changed() && !mount_changed && strings.language == lang.0 {
        return;
    }
    *strings = match vfs {
        Some(v) => Strings::load(&v.0, &lang.0),
        None => Strings::empty(&lang.0),
    };
    strings.activate();
}

pub struct I18nPlugin;

impl Plugin for I18nPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Language>()
            .init_resource::<Strings>()
            .add_systems(PreUpdate, reload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!("sta64_i18n_{}_{stamp}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mount(path: &std::path::Path) -> crate::shared::mounted::Mounted {
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("test".into(), path.to_owned()).unwrap();
        crate::shared::mounted::Mounted(vfs)
    }

    #[test]
    fn same_language_mount_insert_replace_and_remove_reload_strings() {
        let root = TempRoot::new();
        let first = root.0.join("first");
        let second = root.0.join("second");
        std::fs::create_dir(&first).unwrap();
        std::fs::create_dir(&second).unwrap();
        std::fs::write(first.join("Dynamic_Localized_Strings.h"), "\"RACE\", \"First\"").unwrap();
        std::fs::write(second.join("Dynamic_Localized_Strings.h"), "\"RACE\", \"Second\"").unwrap();
        std::fs::write(first.join("label.map"), "+ ol_normal {First Limit}\n").unwrap();
        std::fs::write(second.join("label.map"), "+ ol_normal {Second Limit}\n").unwrap();
        let mut app = App::new();
        app.add_plugins(I18nPlugin);
        app.update();
        assert_eq!(app.world().resource::<Strings>().game_text("RACE"), "RACE");

        app.insert_resource(mount(&first));
        app.update();
        assert_eq!(app.world().resource::<Strings>().game_text("RACE"), "First");
        assert_eq!(app.world().resource::<Strings>().native_label("ol_normal"), Some("First Limit"));
        assert_eq!(app.world().resource::<Strings>().language, "english");

        app.insert_resource(mount(&second));
        app.update();
        assert_eq!(app.world().resource::<Strings>().game_text("RACE"), "Second");
        assert_eq!(app.world().resource::<Strings>().native_label("ol_normal"), Some("Second Limit"));

        app.world_mut().remove_resource::<crate::shared::mounted::Mounted>();
        app.update();
        assert_eq!(app.world().resource::<Strings>().game_text("RACE"), "RACE");
        assert_eq!(app.world().resource::<Strings>().native_label("ol_normal"), None);
    }

    #[test]
    fn language_switch_reloads_the_table() {
        let mut app = App::new();
        app.add_plugins(I18nPlugin);
        app.update();
        app.world_mut().resource_mut::<Language>().0 = "german".into();
        // No install: the table reloads empty for the new language.
        app.update();
        assert_eq!(app.world().resource::<Strings>().language, "german");
        Strings::from_pairs("german", &[("Hold", "Halten")]).activate();
        assert_eq!(tr("Hold"), "Halten");
        Strings::default().activate();
        assert_eq!(tr("Hold"), "Hold");
    }

    /// Helpers whose string arguments are shown to the player. A literal (or a
    /// `format!`) handed to one of these directly is a violation; wrap it in
    /// [`tr`] / [`trf`]. Empty literals are fine (placeholders filled later).
    const SINKS: &[&str] = &[
        "Text::new",
        "frame",
        "text",
        "label",
        "button",
        "disabled_button",
        "toggle",
        "cell",
        "cell_label",
        "panel",
        "bar_row",
        "Notice::new",
        "Tooltip::new",
        "verbose",
        "checkbox",
        "dropdown",
        "tab_bar",
        "text_field",
        "kit_text",
        "act_button",
        "off_button",
        "sprite_text_styled",
    ];

    /// Files that may keep literals, and why.
    const ALLOW_FILES: &[&str] = &[
        // The widget gallery is a developer showcase (`--ui-gallery`), not game UI.
        "ui/theme/gallery.rs",
        // Shared test modules that are whole files.
        "tests.rs",
        // Opt-in GPU frame tests: sample texts for font measurements, not game UI.
        "ui/hud/stock/gpu.rs",
        // This file's own lint source text.
        "ui/i18n.rs",
    ];

    fn rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rs_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// Top-level arguments of the call whose `(` is at `open`.
    fn args(src: &str, open: usize) -> Vec<&str> {
        let b = src.as_bytes();
        let (mut depth, mut start, mut out, mut i, mut in_str) =
            (0i32, open + 1, vec![], open, false);
        while i < b.len() {
            let c = b[i];
            if in_str {
                if c == b'\\' {
                    i += 1;
                } else if c == b'"' {
                    in_str = false;
                }
            } else {
                match c {
                    b'"' => in_str = true,
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            out.push(src[start..i].trim());
                            return out;
                        }
                    }
                    b',' if depth == 1 => {
                        out.push(src[start..i].trim());
                        start = i + 1;
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        out
    }

    fn violations(src: &str) -> Vec<String> {
        // Production code only: everything before the test module.
        let src = src.split("#[cfg(test)]").next().unwrap_or(src);
        let mut bad = vec![];
        for sink in SINKS {
            let pat = format!("{sink}(");
            for (at, _) in src.match_indices(&pat) {
                let before = src[..at].chars().next_back();
                let method = *sink == "verbose";
                // Whole identifiers only; `.label(` methods and `fn` definitions are not sinks.
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                if (!method && before == Some('.')) || src[..at].trim_end().ends_with("fn") {
                    continue;
                }
                let all = args(src, at + sink.len());
                // `panel("id")` in the HUD layout is a lookup by name, not text.
                if *sink == "panel" && all.len() < 2 {
                    continue;
                }
                for a in all {
                    let a = a.trim_start_matches('&');
                    // `format!("{}%", n)`-style numeric formats carry no words.
                    let numeric = a.starts_with("format!")
                        && !a
                            .split('"')
                            .nth(1)
                            .unwrap_or("")
                            .split(['{', '}'])
                            .step_by(2)
                            .any(|s| s.chars().any(char::is_alphabetic));
                    if ((a.starts_with('"') && a != "\"\"") || a.starts_with("format!")) && !numeric
                    {
                        bad.push(format!("{sink}({a}"));
                    }
                }
            }
        }
        bad
    }

    #[test]
    fn lint_detects_a_literal() {
        assert_eq!(
            violations("fn f() { button(&t, \"Go\", 1.0); }"),
            vec!["button(\"Go\""]
        );
        assert!(violations("fn f() { button(&t, &tr(\"Go\"), 1.0); text(\"\", 1.0); }").is_empty());
        assert_eq!(
            violations("fn f() { Notice::new(S, format!(\"x {a}\")); }").len(),
            1
        );
    }

    #[test]
    fn no_literal_ui_strings() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = vec![];
        rs_files(&root.join("ui"), &mut files);
        rs_files(&root.join("../../sta64/src/frontend"), &mut files);
        // Text and picture code that `render` keeps for the UI.
        files.extend(["gui_sprites.rs", "sprite_font.rs", "stock_font.rs", "ui_font.rs"].map(|f| root.join("../../sta64_render/src/render").join(f)));
        let mut report = vec![];
        for f in files {
            let rel = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if ALLOW_FILES.iter().any(|a| rel.ends_with(a)) {
                continue;
            }
            for v in violations(&std::fs::read_to_string(&f).unwrap()) {
                report.push(format!("{rel}: {v}"));
            }
        }
        assert!(
            report.is_empty(),
            "literal UI strings (wrap in i18n::tr / trf):\n{}",
            report.join("\n")
        );
    }
}
