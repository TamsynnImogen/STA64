//! Authored command button metadata. Capability and action policy live in the HUD model.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{log::warn, prelude::Color};
use sta_assets::a2fmt::odf::Odf;
use sta_content::{OdfIndex, Profile};
use sta_vfs::Vfs;

use crate::input::input_map::{INPUT_MAP_FILE, InputMap};

#[derive(Clone, Debug, Default)]
pub(crate) struct NativeCommands {
    /// Lower-case ODF stems to authored command records.
    pub commands: BTreeMap<String, NativeCommand>,
    /// Menu names, in stable lower-case order (and therefore stable IDs).
    pub groups: Vec<String>,
    /// The ODF stems the install's own command list (`allcommands`) names; `None` when it has no such list.
    pub listed: Option<BTreeSet<String>>,
    /// The state colours of the install's shared button ODF. Every game reads them once, globally, and every standard
    /// button (command, build item, special weapon) takes them; no game reads a colour from a command ODF (read
    /// from the executables, static; a lit special is blue, measured).
    pub button_colors: ButtonOdfColors,
    /// The install's command hotkey table (`commandHotkeys` of the command list), in file order; `None` when no
    /// command list was loaded or the profile reads no such table (Armada I), so the HUD's own key list applies.
    pub hotkeys: Option<Vec<CommandHotkey>>,
    /// The install's input map, whose controls the hotkey table's labels (Armada I: the items' `keymapLabel`) name; `None` when
    /// the install has no map.
    pub input_map: Option<InputMap>,
}

/// The state colours of the shared button ODF (`colorNormal`, `colorMouseOver`, `colorPressed`, `colorDisabled`,
/// `colorActive`); `None` where the file does not set a key (the button keeps STA64's tint for that state).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ButtonOdfColors {
    pub normal: Option<Color>,
    pub hovered: Option<Color>,
    pub pressed: Option<Color>,
    pub disabled: Option<Color>,
    pub active: Option<Color>,
}

impl ButtonOdfColors {
    fn read(odf: &Odf) -> Self {
        Self {
            normal: colour(odf, "colorNormal"),
            hovered: colour(odf, "colorMouseOver"),
            pressed: colour(odf, "colorPressed"),
            disabled: colour(odf, "colorDisabled"),
            active: colour(odf, "colorActive"),
        }
    }
}

/// One pair of the command hotkey table: an input action label and the command ODF a press of its key gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandHotkey {
    /// The input action label, as written in the pair.
    pub label: String,
    /// The command's lower-case ODF stem (its key in [`NativeCommands::commands`]).
    pub command: String,
}

/// The shared button ODF every command ODF includes and the engine reads for the other buttons (a lookup name of
/// the original's; read from the executable, static). A mod may provide its own.
pub(crate) const BUTTON_ODF: &str = "button.odf";

#[derive(Clone, Debug, Default)]
pub(crate) struct NativeCommand {
    pub odf: String,
    pub command: String,
    pub button: String,
    pub preferred: Option<[usize; 2]>,
    pub menu: Option<String>,
    pub source: Vec<String>,
    pub source_not: Vec<String>,
    pub source_any: bool,
    /// The flags of the object under the cursor the command takes as its target (`dest`); see `orders::dest_allowed`.
    pub dest: Vec<String>,
    pub needs_target: bool,
    /// Native integer argument used by resource trade commands.
    pub param: Option<i32>,
    /// `displayTrade`: the button shows the exchange rate of its `param` resource (read from the executable, static).
    pub display_trade: bool,
    /// `isBuy`: that label shows the inverse rate; nothing else reads it.
    pub is_buy: bool,
    /// `isToggle`: a press while the button is active gives the command as "off" (read from the executable, static;
    /// Armada I reads no command ODFs).
    pub is_toggle: bool,
    pub tooltip: Option<String>,
    pub verbose: Option<String>,
}

impl NativeCommand {
    /// The whole-percentage label of a trade button, `None` when the command does not set `displayTrade`. The
    /// resource is the command's `param`; any resource but dilithium and metal reads zero (read from the
    /// executable, static).
    pub(crate) fn trade_label(&self) -> Option<String> {
        use sta_sim::command::TradeResource;
        self.display_trade.then(|| {
            let resource = self.param.and_then(TradeResource::from_native);
            resource.map_or(0, |r| r.exchange_rate_percent(self.is_buy)).to_string()
        })
    }

    /// Formation art is keyed by the command ODF, independent of buttonName.
    pub(crate) fn formation_sprite_names(&self) -> Vec<String> {
        vec![format!("b_{}", odf_stem(&self.odf))]
    }

    pub(crate) fn sprite_names(&self) -> Vec<String> {
        let bare = if self
            .button
            .get(..2)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("b_"))
        {
            &self.button[2..]
        } else {
            &self.button
        };
        let prefixed = format!("b_{bare}");
        if prefixed.eq_ignore_ascii_case(bare) {
            vec![prefixed]
        } else {
            vec![prefixed, bare.to_owned()]
        }
    }
}

fn odf_stem(name: &str) -> String {
    let base = name.trim().replace('\\', "/");
    let base = base.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    base.strip_suffix(".odf").unwrap_or(&base).to_owned()
}

/// A text the player reads: the classic engines ignore one without its closing quote
/// ([`sta_content::odf::value_rules`]).
fn interface_text<'a>(odf: &'a Odf, profile: Profile, key: &str) -> Option<&'a str> {
    match sta_content::odf::value_rules(profile) {
        sta_odf::ValueRules::Classic => odf.get(key).and_then(sta_odf::between_quotes),
        sta_odf::ValueRules::Lenient => odf.get_str(key),
    }
}

fn clean_str(odf: &Odf, key: &str) -> Option<String> {
    odf.get_str(key)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn numbers(raw: &str) -> Option<Vec<f64>> {
    raw.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | '"'))
        .filter(|part| !part.is_empty())
        .map(|part| part.trim_end_matches(['f', 'F']).parse::<f64>().ok())
        .collect()
}

fn preferred(odf: &Odf) -> Option<[usize; 2]> {
    let parts = numbers(odf.get("preferredPosition")?)?;
    let [x, y, ..] = parts.as_slice() else {
        return None;
    };
    let valid = |n: f64| n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n < usize::MAX as f64;
    (valid(*x) && valid(*y)).then_some([*x as usize, *y as usize])
}

pub(crate) fn colour(odf: &Odf, key: &str) -> Option<Color> {
    let values = numbers(odf.get(key)?)?;
    if !(3..=4).contains(&values.len()) || !values.iter().all(|n| n.is_finite() && (0.0..=1.0).contains(n)) {
        return None;
    }
    Some(Color::srgba(
        values[0] as f32,
        values[1] as f32,
        values[2] as f32,
        values.get(3).copied().unwrap_or(1.0) as f32,
    ))
}

/// An ODF of the stock HUD by name, through the install's index: stock Armada II takes the first definition of a key
/// (evidence not recorded), every other game the layered one; for Native that is our own choice.
pub(super) fn resolve_odf(vfs: &Vfs, index: &OdfIndex, profile: Profile, name: &str) -> Option<Odf> {
    let fetch = |n: &str, version| index.load(vfs, n, version).map(String::into_bytes);
    match profile {
        Profile::Sta2Classic => Odf::load_layered_first(name, fetch),
        Profile::Native | Profile::Sta1Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Odf::load_layered(name, fetch),
    }.ok()
}

/// Whether the game's palette takes keys and toggles from the command files: the command list's hotkey table, the
/// commands' `isToggle`. Armada I has no command list; the Armada II family's palette reads them
/// (read from the executable, static). Native reads them by our own choice.
fn reads_command_keys(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => false,
        Profile::Native | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// The install's shared button ODF ([`BUTTON_ODF`]), resolved as [`NativeCommands::load`] resolves it.
pub(crate) fn shared_button_odf(vfs: &Vfs) -> Option<Odf> {
    let (index, _) = OdfIndex::build(vfs);
    resolve_odf(vfs, &index, Profile::detect(vfs), BUTTON_ODF)
}

/// The pairs of a `commandHotkeys` list, in file order. The first string of a pair is the input action label, the
/// second a command ODF name that must equal one of the command list's names, case ignored, else the pair is skipped
/// (read from the executable, static; every Armada II family engine alike). The engine takes the list two strings at
/// a time from its end; with an odd count its last step reads past the list, so STA64's own choice is to drop the
/// first string.
fn hotkey_pairs_of(list: &[&str], command_names: &[String]) -> Vec<CommandHotkey> {
    let mut pairs: Vec<_> = list.rchunks_exact(2)
        .filter(|pair| command_names.iter().any(|name| name.eq_ignore_ascii_case(pair[1])))
        .map(|pair| CommandHotkey { label: pair[0].to_owned(), command: odf_stem(pair[1]) })
        .collect();
    pairs.reverse();
    pairs
}

/// The install's input map ([`INPUT_MAP_FILE`]), `None` when it has none or it cannot be read.
fn read_input_map(vfs: &Vfs) -> Option<InputMap> {
    let bytes = match vfs.read(INPUT_MAP_FILE)? {
        Ok(bytes) => bytes,
        Err(error) => {
            warn!("input map: {error}");
            return None;
        }
    };
    let (map, warnings) = InputMap::parse(&String::from_utf8_lossy(&bytes));
    for warning in warnings {
        warn!("{warning}");
    }
    Some(map)
}

impl NativeCommands {
    pub(crate) fn formations(&self) -> impl Iterator<Item = &NativeCommand> {
        self.commands
            .values()
            .filter(|record| record.command.eq_ignore_ascii_case("SET_FORMATION"))
    }

    pub(crate) fn load(vfs: &Vfs) -> Self {
        let (index, warnings) = OdfIndex::build(vfs);
        for warning in warnings {
            warn!("stock HUD command ODF index: {warning}");
        }
        let profile = Profile::detect(vfs);
        let command_keys = reads_command_keys(profile);
        let resolve = |name: &str| resolve_odf(vfs, &index, profile, name);
        let mut names = Vec::new();
        let mut listed = None;
        let mut hotkey_pairs = None;
        if let Some(all) = resolve("allcommands.odf") {
            names.extend(all.get_strs("commandNames").into_iter().map(str::to_owned));
            listed = Some(names.iter().map(|name| odf_stem(name)).collect());
            hotkey_pairs = command_keys.then(|| hotkey_pairs_of(&all.get_strs("commandHotkeys"), &names));
        } else {
            warn!("stock HUD: allcommands.odf is missing; using available command ODFs");
        }
        // The Armada II family loads only the command ODFs its list names (read from the executable, static): an
        // unlisted command has no button. Without a list (an install or profile that has none) STA64 loads the
        // shared HUD's own commands by their stock file names.
        if listed.is_none() {
            names.extend(["move", "attack", "stop", "rally", "harvest", "cancelbuild", "colonize", "transport", "recrew"].map(str::to_owned));
        }
        let mut commands = BTreeMap::new();
        let mut groups = BTreeSet::new();
        for name in names {
            let key = odf_stem(&name);
            if key.is_empty() || commands.contains_key(&key) {
                continue;
            }
            let file = format!("{key}.odf");
            let Some(odf) = resolve(&file) else {
                warn!("stock HUD: command ODF {file} is missing");
                continue;
            };
            if !odf.missing.is_empty() {
                warn!("stock HUD: unresolved includes in {file}: {:?}", odf.missing);
            }
            let menu = clean_str(&odf, "menu");
            if let Some(value) = &menu {
                groups.insert(value.to_ascii_lowercase());
            }
            commands.insert(
                key.clone(),
                NativeCommand {
                    odf: file,
                    command: clean_str(&odf, "commandName").unwrap_or_else(|| key.clone()),
                    button: clean_str(&odf, "buttonName").unwrap_or_else(|| key.clone()),
                    preferred: preferred(&odf),
                    menu,
                    source: odf.get_strs("source").into_iter().map(str::to_ascii_lowercase).collect(),
                    source_not: odf.get_strs("sourceNot").into_iter().map(str::to_ascii_lowercase).collect(),
                    source_any: odf.get_bool("sourceTypeOr").unwrap_or(false),
                    dest: odf.get_strs("dest").into_iter().map(str::to_ascii_lowercase).collect(),
                    needs_target: odf.get_bool("needsTarget").unwrap_or(false),
                    param: odf.get("param").and_then(|value| value.trim().parse().ok()),
                    display_trade: odf.get_bool("displayTrade").unwrap_or(false),
                    is_buy: odf.get_bool("isBuy").unwrap_or(false),
                    is_toggle: command_keys && odf.get_bool("isToggle").unwrap_or(false),
                    tooltip: interface_text(&odf, profile, "tooltip").map(str::to_owned),
                    // A command definition's verbose text is `verbose`; it never reads `verboseTooltip`
                    // (read from the executable, static).
                    verbose: interface_text(&odf, profile, "verbose").map(str::to_owned),
                },
            );
        }
        // A pair whose command did not load gives no hotkey.
        let hotkeys = hotkey_pairs.map(|pairs: Vec<CommandHotkey>| pairs.into_iter().filter(|pair| commands.contains_key(&pair.command)).collect());
        // Every game reads its input map once at start: the Armada II family for its command, weapon and build keys,
        // Armada I for its build keys (read from the executables, static).
        let input_map = read_input_map(vfs);
        Self {
            commands,
            groups: groups.into_iter().collect(),
            listed,
            hotkeys,
            input_map,
            button_colors: resolve(BUTTON_ODF).map(|odf| ButtonOdfColors::read(&odf)).unwrap_or_default(),
        }
    }

    /// Find by file stem or authored commandName, case insensitively.
    pub(crate) fn get(&self, name: &str) -> Option<&NativeCommand> {
        let key = odf_stem(name);
        self.commands.get(&key).or_else(|| {
            self.commands
                .values()
                .find(|command| command.command.eq_ignore_ascii_case(name))
        })
    }

    pub(crate) fn menu_id(&self, name: &str) -> Option<u32> {
        self.groups
            .iter()
            .position(|group| group.eq_ignore_ascii_case(name))
            .and_then(|id| u32::try_from(id).ok())
    }

    pub(crate) fn menu_name(&self, id: u32) -> Option<&str> {
        self.groups.get(id as usize).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct Install(PathBuf);

    impl Install {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sta64_stock_commands_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
        fn file(&self, path: &str, text: &str) -> &Self {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
            self
        }
        fn mount(&self, active: Option<&str>) -> Vfs {
            Vfs::mount_install(&self.0, active).unwrap()
        }
    }

    impl Drop for Install {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn layered_commands_keep_own_values_and_recursive_includes() {
        let install = Install::new("layered");
        install.file("Data/odf/commands/allcommands.odf", "commandNames =\n \"attack.odf\" \"move\" \"buydil\"\n \"missing\"\n")
            .file("Data/odf/commands/attack.odf", "#include \"basebutton.odf\"\ncommandName = \"ATTACK\"\nbuttonName = \"attack_old\"\npreferredPosition = 1 2 0 0\n")
            .file("Data/odf/other/basebutton.odf", "tooltip = \"Base tooltip\"\ncolorNormal = 0.1 0.2 0.3\nsource = \"SHIP\" \"FACILITY\"\nsourceNot = \"PLANET\"\nsourceTypeOr = 1\ndest = \"HAS_HITPOINTS\" \"ship\"\n")
            .file("Data/odf/commands/move.odf", "commandName = \"MOVE\"\nbuttonName = \"b_move\"\nmenu = \"Orders\"\n")
            .file("Data/odf/commands/buydil.odf", "commandName = \"BUY_RESOURCE\"\nparam = 2\n")
            .file("Data/Mods/Child/info.ini", "[Mod]\nName=Child\n")
            .file("Data/Mods/Child/odf/commands/attack.odf", "#include \"attack.odf\"\nbuttonName = \"attack_new\"\ncolorMouseOver = 0.2 0.4 0.6 0.8\nmenu = \"Combat\"\n");
        let loaded = NativeCommands::load(&install.mount(Some("Child")));
        let attack = loaded.get("ATTACK.ODF").unwrap();
        assert_eq!(attack.odf, "attack.odf");
        assert_eq!(attack.command, "ATTACK");
        assert_eq!(attack.tooltip.as_deref(), Some("Base tooltip"));
        assert_eq!(attack.button, "attack_new");
        assert_eq!(attack.preferred, Some([1, 2]));
        assert_eq!(attack.source, ["ship", "facility"]);
        assert_eq!(attack.source_not, ["planet"]);
        assert!(attack.source_any);
        assert_eq!(attack.dest, ["has_hitpoints", "ship"]);
        assert!(loaded.get("MOVE").unwrap().dest.is_empty());
        assert_eq!(attack.sprite_names(), ["b_attack_new", "attack_new"]);
        assert_eq!(loaded.get("MOVE").unwrap().sprite_names(), ["b_move", "move"]);
        assert_eq!(loaded.get("buydil").unwrap().param, Some(2));
        assert!(loaded.get("missing").is_none());
        assert_eq!(loaded.groups, ["combat", "orders"]);
        assert_eq!(loaded.menu_id("ORDERS"), Some(1));
        assert_eq!(loaded.menu_name(0), Some("combat"));
    }

    #[test]
    fn missing_allcommands_and_invalid_values_are_bounded() {
        let install = Install::new("fallback");
        install
            .file(
                "Data/odf/commands/stop.odf",
                "buttonName = \"stop\"\npreferredPosition = -1 2 0 0\ncolorNormal = 2 0 0\nmenu = \"\"\n",
            )
            .file(
                "Data/odf/commands/rally.odf",
                "preferredPosition = 0 3 0 0\ncolorActive = 0 1 0\n",
            );
        let loaded = NativeCommands::load(&install.mount(None));
        assert_eq!(loaded.commands.len(), 2);
        let stop = loaded.get("STOP").unwrap();
        assert_eq!(stop.preferred, None);
        assert_eq!(stop.menu, None);
        assert_eq!(loaded.get("rally").unwrap().preferred, Some([0, 3]));
        assert!(loaded.groups.is_empty());
    }

    #[test]
    fn the_shared_button_odf_gives_every_button_its_state_colours() {
        let install = Install::new("shared_button");
        install.file("Data/odf/other/button.odf", "colorNormal = 1 1 1\ncolorActive = 0.25 0.75 0.125\ncolorDisabled = 0.375 0 0.125\n");
        let loaded = NativeCommands::load(&install.mount(None));
        assert_eq!(loaded.button_colors.active, Some(Color::srgba(0.25, 0.75, 0.125, 1.0)));
        assert_eq!(loaded.button_colors.disabled, Some(Color::srgba(0.375, 0.0, 0.125, 1.0)));
        assert_eq!(loaded.button_colors.hovered, None);
        let bare = Install::new("no_shared_button");
        bare.file("Data/odf/commands/stop.odf", "commandName = \"STOP\"\n");
        assert_eq!(NativeCommands::load(&bare.mount(None)).button_colors, ButtonOdfColors::default());
    }

    /// No game reads a state colour from a command ODF: a command's own `colorMouseOver` changes nothing, the shared
    /// file's colours stay (read from the executables, static).
    #[test]
    fn a_command_odfs_own_colours_are_not_read() {
        let install = Install::new("command_colours");
        install.file("Data/odf/other/button.odf", "colorMouseOver = 0.25 0.5 1\n")
            .file("Data/odf/commands/allcommands.odf", "commandNames = \"stop\"\n")
            .file("Data/odf/commands/stop.odf", "#include \"button.odf\"\ncommandName = \"STOP\"\ncolorMouseOver = 1 0 0\ncolorNormal = 0 1 0\n");
        let loaded = NativeCommands::load(&install.mount(None));
        assert_eq!(loaded.button_colors.hovered, Some(Color::srgba(0.25, 0.5, 1.0, 1.0)));
        assert_eq!(loaded.button_colors.normal, None);
    }

    #[test]
    fn recrew_loads_only_where_the_list_names_it_or_there_is_no_list() {
        let recrew_odf = "commandName = \"RECREW\"\nbuttonName = \"recrew\"\npreferredPosition = 0 1 0 0\ntooltip = \"GUI_CP_RECREW_TOOLTIP\"\nverbose = \"GUI_CP_RECREW_VTOOLTIP\"\nmenu = \"Orders\"\n";
        // #1793: a list that leaves it out loads no recrew command (before: always loaded).
        let omitted = Install::new("recrew_omitted");
        omitted.file("Data/odf/commands/allcommands.odf", "commandNames = \"stop\"\n")
            .file("Data/odf/commands/recrew.odf", recrew_odf);
        assert!(NativeCommands::load(&omitted.mount(None)).get("RECREW").is_none());
        let install = Install::new("recrew");
        install.file("Data/odf/commands/recrew.odf", recrew_odf);
        let loaded = NativeCommands::load(&install.mount(None));
        let recrew = loaded.get("RECREW").unwrap();
        assert_eq!(recrew.sprite_names(), ["b_recrew", "recrew"]);
        assert_eq!(recrew.preferred, Some([0, 1]));
        assert_eq!(recrew.tooltip.as_deref(), Some("GUI_CP_RECREW_TOOLTIP"));
        assert_eq!(recrew.verbose.as_deref(), Some("GUI_CP_RECREW_VTOOLTIP"));
        assert_eq!(recrew.menu.as_deref(), Some("Orders"));
    }

    #[test]
    fn command_tooltips_keep_empty_values_and_ignore_the_unit_verbose_key() {
        let install = Install::new("tooltip_alias");
        install.file("Data/odf/commands/allcommands.odf", "commandNames = \"stop\" \"attack\"\n")
            .file("Data/odf/commands/stop.odf", "commandName = \"STOP\"\ntooltip = \"\"\nverboseTooltip = \"GUI_STOP_DETAILS\"\n")
            .file("Data/odf/commands/attack.odf", "commandName = \"ATTACK\"\nverbose = \"\"\nverboseTooltip = \"IGNORED_ALIAS\"\n");
        let loaded = NativeCommands::load(&install.mount(None));
        let stop = loaded.get("stop").unwrap();
        assert_eq!(stop.tooltip.as_deref(), Some(""));
        // A command definition reads `verbose` only; `verboseTooltip` is the unit and weapon key.
        assert_eq!(stop.verbose, None);
        let attack = loaded.get("attack").unwrap();
        assert_eq!(attack.tooltip, None);
        assert_eq!(attack.verbose.as_deref(), Some(""));
    }

    #[test]
    fn a2_command_duplicates_keep_first_while_fo_keeps_last() {
        let a2 = Install::new("a2_duplicate");
        a2.file("Data/odf/commands/allcommands.odf", "commandNames=\"attack\"\n")
            .file("Data/odf/commands/attack.odf", "commandName=ATTACK\nbuttonName=first\nBUTTONNAME=second\n");
        assert_eq!(NativeCommands::load(&a2.mount(None)).get("attack").unwrap().button, "first");

        let fo = Install::new("fo_duplicate");
        fo.file("Data/info.ini", "[Mod]\nProfile=Fo4\n")
            .file("Data/odf/commands/allcommands.odf", "commandNames=\"attack\"\n")
            .file("Data/odf/commands/attack.odf", "commandName=ATTACK\nbuttonName=first\nBUTTONNAME=second\n");
        assert_eq!(NativeCommands::load(&fo.mount(None)).get("attack").unwrap().button, "second");
    }

    /// What each game takes from the command files: which of two definitions of a key wins, and whether `isToggle`,
    /// the hotkey table and the input map are read.
    #[test]
    fn the_command_files_per_game() {
        for profile in Profile::ALL {
            let (name, expected) = match profile {
                Profile::Native => ("native", ("second", true)),
                Profile::Sta1Classic => ("sta1classic", ("second", false)),
                Profile::Sta2Classic => ("sta2classic", ("first", true)),
                Profile::Fo3 => ("fo3", ("second", true)),
                Profile::FleetOps4 => ("fleetops4", ("second", true)),
                Profile::Fo4 => ("fo4", ("second", true)),
            };
            let install = Install::new(&format!("per_game_{name}"));
            install.file("Data/info.ini", &format!("[Mod]\nProfile={name}\n"))
                .file("Data/odf/commands/allcommands.odf", "commandNames = \"zz_beam.odf\"\ncommandHotkeys = \"zz_key\" \"zz_beam.odf\"\n")
                .file("Data/odf/commands/zz_beam.odf", "commandName = \"TRANSPORT\"\nisToggle = 1\nbuttonName = first\nBUTTONNAME = second\n")
                .file("Data/Input.map", "zz_key {\n+ keyboard Q\n}\n");
            let vfs = install.mount(None);
            assert_eq!(Profile::detect(&vfs), profile);
            let loaded = NativeCommands::load(&vfs);
            let beam = loaded.get("zz_beam").unwrap();
            assert_eq!((beam.button.as_str(), beam.is_toggle), expected, "{profile:?}");
            assert_eq!((loaded.hotkeys.is_some(), loaded.input_map.is_some()), (expected.1, true), "{profile:?}");
        }
    }

    #[test]
    fn formation_records_follow_registered_odfs_across_mods() {
        let first = Install::new("formations_first");
        first.file("Data/odf/commands/allcommands.odf", "commandNames =\n \"zeta.odf\" \"alpha.odf\" \"move.odf\"\n")
            .file("Data/odf/commands/zeta.odf", "commandName = \"SET_FORMATION\"\nbuttonName = \"unrelated\"\ntooltip = \"ZETA_TIP\"\n")
            .file("Data/odf/commands/alpha.odf", "commandName = \"set_formation\"\nbuttonName = \"shared\"\nverbose = \"ALPHA_VERBOSE\"\npreferredPosition = 2 1 0 0\n")
            .file("Data/odf/commands/move.odf", "commandName = \"MOVE\"\n");
        let first = NativeCommands::load(&first.mount(None));
        let formations: Vec<_> = first.formations().map(|r| r.odf.as_str()).collect();
        assert_eq!(formations, ["alpha.odf", "zeta.odf"]);
        assert_eq!(first.get("alpha").unwrap().formation_sprite_names(), ["b_alpha"]);
        assert_eq!(first.get("zeta").unwrap().formation_sprite_names(), ["b_zeta"]);
        assert_eq!(first.get("alpha").unwrap().preferred, Some([2, 1]));
        assert_eq!(first.get("move").unwrap().command, "MOVE");

        let second = Install::new("formations_second");
        second.file("Data/odf/commands/allcommands.odf", "commandNames =\n \"arc.odf\"\n")
            .file("Data/odf/commands/arc.odf", "commandName = \"SET_FORMATION\"\n");
        let second = NativeCommands::load(&second.mount(None));
        assert_eq!(second.formations().map(|r| r.odf.as_str()).collect::<Vec<_>>(), ["arc.odf"]);
        assert_eq!(second.get("arc").unwrap().formation_sprite_names(), ["b_arc"]);
    }

    #[test]
    fn is_toggle_and_the_hotkey_table_load_for_the_armada_two_family_only() {
        let files = |install: &Install| {
            install.file("Data/odf/commands/allcommands.odf", concat!(
                "commandNames = \"zz_beam.odf\" \"zz_halt.odf\" \"zz_fix.odf\"\n",
                // A leftover first string, a pair naming a listed command, one spelling it in other case, one
                // naming an unlisted command and one whose listed command did not load.
                "commandHotkeys = \"zz_left\" \"zz_key_beam\" \"zz_beam.odf\" \"zz_key_halt\" \"ZZ_HALT.odf\"\n",
                "  \"zz_key_other\" \"zz_other.odf\" \"zz_key_fix\" \"zz_fix.odf\" \"zz_key_halt2\" \"zz_halt.odf\"\n",
            ))
                .file("Data/odf/commands/zz_beam.odf", "commandName = \"TRANSPORT\"\nisToggle = 1\n")
                .file("Data/odf/commands/zz_halt.odf", "commandName = \"STOP\"\n")
                .file("Data/odf/commands/zz_other.odf", "commandName = \"ATTACK\"\n")
                .file("Data/Input.map", "zz_key_beam {\n+ keyboard Q\n}\n");
        };
        let a2 = Install::new("toggle_a2");
        files(&a2);
        let loaded = NativeCommands::load(&a2.mount(None));
        assert!(loaded.get("zz_beam").unwrap().is_toggle);
        assert!(!loaded.get("zz_halt").unwrap().is_toggle, "off by default");
        let pairs = |table: &[CommandHotkey]| table.iter().map(|p| (p.label.clone(), p.command.clone())).collect::<Vec<_>>();
        assert_eq!(pairs(loaded.hotkeys.as_deref().unwrap()), [
            ("zz_key_beam".to_owned(), "zz_beam".to_owned()),
            ("zz_key_halt".to_owned(), "zz_halt".to_owned()),
            ("zz_key_halt2".to_owned(), "zz_halt".to_owned()),
        ]);
        assert!(loaded.input_map.as_ref().is_some_and(|map| map.control("ZZ_KEY_BEAM").is_some()), "the install's input map");

        let a1 = Install::new("toggle_a1");
        a1.file("Data/info.ini", "[Mod]\nProfile=Sta1Classic\n");
        files(&a1);
        let loaded = NativeCommands::load(&a1.mount(None));
        assert!(!loaded.get("zz_beam").unwrap().is_toggle, "Armada I reads no isToggle");
        assert_eq!(loaded.hotkeys, None, "nor a hotkey table");
        assert!(loaded.input_map.is_some(), "the input map gives its build keys");

        let bare = Install::new("toggle_no_list");
        bare.file("Data/odf/commands/stop.odf", "commandName = \"STOP\"\n");
        let bare_loaded = NativeCommands::load(&bare.mount(None));
        assert_eq!(bare_loaded.hotkeys, None, "no command list, no table");
        assert_eq!(bare_loaded.input_map, None, "no input map file");
        let empty = Install::new("toggle_empty_table");
        empty.file("Data/odf/commands/allcommands.odf", "commandNames = \"stop.odf\"\n")
            .file("Data/odf/commands/stop.odf", "commandName = \"STOP\"\n");
        assert_eq!(NativeCommands::load(&empty.mount(None)).hotkeys, Some(Vec::new()), "a list without the key has an empty table");
    }

    #[test]
    fn a_mod_layers_input_map_replaces_the_installs() {
        let install = Install::new("map_layer");
        install.file("Data/odf/commands/allcommands.odf", "commandNames = \"zz_beam.odf\"\ncommandHotkeys = \"zz_left\" \"zz_key_beam\" \"zz_beam.odf\"\n")
            .file("Data/odf/commands/zz_beam.odf", "commandName = \"TRANSPORT\"\n")
            .file("Data/Input.map", "zz_key_beam {\n+ keyboard Q\n}\nzz_only_install {\n+ keyboard E\n}\n")
            .file("Data/Mods/Child/info.ini", "[Mod]\nName=Child\n")
            .file("Data/Mods/Child/Input.map", "zz_key_beam {\n+ keyboard W\n}\n");
        let chord = |loaded: &NativeCommands, label: &str| {
            loaded.input_map.as_ref().and_then(|map| map.control(label)).map(|control| control.chords.clone())
        };
        let plain = NativeCommands::load(&install.mount(None));
        assert_eq!(chord(&plain, "zz_key_beam").unwrap()[0][0].keys, [bevy::prelude::KeyCode::KeyQ]);
        assert!(chord(&plain, "zz_only_install").is_some());
        let modded = NativeCommands::load(&install.mount(Some("Child")));
        assert_eq!(chord(&modded, "zz_key_beam").unwrap()[0][0].keys, [bevy::prelude::KeyCode::KeyW], "the mod's key");
        assert_eq!(chord(&modded, "zz_only_install"), None, "the mod's map replaces the install's, it is not merged");
    }

    #[test]
    fn the_front_ends_controls_page_reads_the_mounted_maps_order_keys() {
        use crate::shared::keys::Action;
        use crate::ui::hud::stock::toggles::installed_map_controls;
        use crate::shared::ui_profile::UiProfile;
        let install = Install::new("front_stop");
        install.file("Data/odf/commands/allcommands.odf", "commandNames = \"zz_halt.odf\" \"zz_hit.odf\"\ncommandHotkeys = \"stop\" \"zz_halt.odf\" \"attack\" \"zz_hit.odf\"\n")
            .file("Data/odf/commands/zz_halt.odf", "commandName = \"STOP\"\n")
            .file("Data/odf/commands/zz_hit.odf", "commandName = \"ATTACK\"\nneedsTarget = 1\n")
            .file("Data/Input.map", "stop {\n+ keyboard Q\n}\nattack {\n+ keyboard J\n}\nwc_zz_beam {\n+ keyboard L\n}\n")
            .file("Data/Mods/Child/info.ini", "[Mod]\nName=Child\n")
            .file("Data/Mods/Child/Input.map", "stop {\n+ keyboard W\n}\n");
        let shown = |child: Option<&str>, profile| installed_map_controls(&install.mount(child), Some(profile)).text(Action::Stop);
        assert_eq!(shown(None, UiProfile::Armada2).as_deref(), Some("KeyQ"));
        assert_eq!(shown(Some("Child"), UiProfile::Armada2).as_deref(), Some("KeyW"), "a mod moves stop");
        assert_eq!(shown(None, UiProfile::Armada1), None);
        assert_eq!(shown(None, UiProfile::Lcars), None, "STA64's own look has no stock palette, so its own keys");
        let map = installed_map_controls(&install.mount(None), Some(UiProfile::Armada2));
        assert_eq!(map.text(Action::Attack).as_deref(), Some("KeyJ"));
        assert_eq!(map.text(Action::Guard), None, "no pair in the table");
        assert_eq!(map.specials.0.iter().map(|control| control.label.as_str()).collect::<Vec<_>>(), ["wc_zz_beam"]);
    }

    #[test]
    fn a_trade_button_shows_the_exchange_rate_of_dilithium_or_metal_and_the_inverse_when_buying() {
        let command = |display_trade, is_buy, param| NativeCommand { display_trade, is_buy, param: Some(param), ..Default::default() };
        assert_eq!(command(true, false, 2).trade_label().as_deref(), Some("70"));
        assert_eq!(command(true, true, 2).trade_label().as_deref(), Some("143"));
        assert_eq!(command(true, false, 4).trade_label().as_deref(), Some("70"));
        assert_eq!(command(true, true, 3).trade_label().as_deref(), Some("0"), "latinum reads zero");
        assert_eq!(command(true, false, 99).trade_label().as_deref(), Some("0"), "an unknown resource reads zero");
        assert_eq!(command(false, false, 2).trade_label(), None, "no displayTrade, no label");
    }
}
