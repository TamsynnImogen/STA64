//! What the Armada II stock tooltip says over a world object: the short and the verbose
//! composition. Pure functions over resolved strings; the callers hand in the string table.
//!
//! Rules (grades per item):
//! - Short: `[craft name + separator] + class name`, the separator being the key's string with one
//!   space on each side (read from the executable, static). A craft with no name gives the class name
//!   alone. An object that is not a craft and whose class has a `tooltip` key gives that key's
//!   text instead; without the key it gives the class name. Structure read from the executable,
//!   static; the five frames of the original show the craft form and the one with a `tooltip`
//!   key (seen in frames, measured).
//! - Verbose: `[craft name + separator] + (the class's `tooltip` key text, else the class name)`;
//!   when the class has a `verboseTooltip` key, then the colon string, a line break and that key's
//!   text. Structure read from the executable, static; measured on five frames.
//! - Fleet Operations: the verbose form is the same (read from the hooks, static; measured in Roots on an own
//!   station and another player's ship). In 4 and Roots a craft's short form takes the `tooltip` text too, as the
//!   verbose one does ([`craft_short_takes_tooltip`]). Not followed: there the short form over another player's
//!   unit is that player's name alone, and the verbose form over an own unit adds what its capacity asks for.
//! - The class name is the class's `unitName`; `unitName`, `tooltip`, `verboseTooltip` and the two
//!   separators (`GUI_CP_CLASS_SEPARATE`, `GUI_CP_TOOLTIP_SEPARATE`) are string-table keys,
//!   resolved when the tooltip is shown. Read from data; the lookup order from the executable, static.
//! - One colour for the whole box, no per-line colour. Read from the executable, static.
//! - Build item, short: the class's `tooltip` text, the colon string, a space and the `hotkeyLabel` text
//!   when the item has one, then a line with the cost: an opening bracket, entries "amount, space, the
//!   first letter of the resource's name" apart by a separator, a closing bracket. Resources at or
//!   below zero are left out; the order is dilithium, metal, latinum, biomatter, crew, officers. Verbose:
//!   the same first line, the class's `verboseTooltip` text when it has one, then the cost line with the
//!   full names. The bracket, separator and name keys are `GUI_CP_START_EXTRA`, `GUI_CP_AMOUNT_SEPARATE`,
//!   `GUI_CP_END_EXTRA` and `GUI_CP_*_RES` (crew and the race's officer word included): read from the
//!   executable, static; the composition measured at one window size on four build items. STA64's own:
//!   the colon is the world tooltips' string, an item with no cost has no cost line (the original
//!   shows a lone closing bracket) and a name or bracket the table lacks shows as a literal.
//! - Hotkey markers ([`hotkey_text`]): measured at one window size; the bound-key rule is read from the
//!   executable, static.
//!
//! STA64's own reading: without a `tooltip` key a non-craft shows the class name (the original shows its
//! object name; whether that is the same text is not determined). Planets are hoverable units here and take
//! the craft form, as moons do. A nebula takes the form of an object that is not a craft; it is hovered for
//! its tooltip alone (`input::hover`).
//!
//! STA64's own, where the original gives nothing to follow: a key the table lacks shows as it is
//! written (a literal authored caption), and a separator the table lacks falls back to
//! [`CLASS_SEPARATOR_FALLBACK`] / [`TOOLTIP_SEPARATOR_FALLBACK`] (no install, a mod without the keys).

/// The string-table key of the separator between a craft's name and its class text (a space each side is added).
pub(crate) const CLASS_SEPARATE_KEY: &str = "GUI_CP_CLASS_SEPARATE";
/// The string-table key of the string between the class text and the verbose paragraph.
pub(crate) const TOOLTIP_SEPARATE_KEY: &str = "GUI_CP_TOOLTIP_SEPARATE";
/// Used when the table has no entry for [`CLASS_SEPARATE_KEY`]: STA64's own.
pub(crate) const CLASS_SEPARATOR_FALLBACK: &str = "-";
/// Used when the table has no entry for [`TOOLTIP_SEPARATE_KEY`]: STA64's own.
pub(crate) const TOOLTIP_SEPARATOR_FALLBACK: &str = ":";

/// What a world object's class and name give the tooltip, before any key is resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldTipParts {
    /// The object is a craft (the name part applies; a `tooltip` key does not replace the class
    /// name in the short form, unless `short_tooltip` is set).
    pub craft: bool,
    /// A craft's short form takes the `tooltip` text in place of the class name ([`craft_short_takes_tooltip`]).
    pub short_tooltip: bool,
    /// The craft's name, when it has one.
    pub name: Option<String>,
    /// The class's `unitName` (a key or a literal), else STA64's fallback caption.
    pub class_name: String,
    /// The class's `tooltip` key.
    pub tooltip: Option<String>,
    /// The class's `verboseTooltip` key.
    pub verbose: Option<String>,
}

/// A string-table lookup: the text of a key, the key itself when the table has none.
pub(crate) type Lookup<'a> = &'a dyn Fn(&str) -> String;

/// Whether a craft's short tooltip names its class by the `tooltip` text, as the verbose one does: Fleet
/// Operations 4 and Roots (read from the hooks, static). Fleet Operations 3.x leaves the short form to
/// Armada II's own routine (read from the hook, static).
pub(crate) fn craft_short_takes_tooltip(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::Native => false,
    }
}

fn separator(look: Lookup, key: &str, fallback: &str) -> String {
    let text = look(key);
    if text == key { fallback.to_owned() } else { text }
}

fn name_part(p: &WorldTipParts, look: Lookup) -> String {
    match p.name.as_deref().map(str::trim).filter(|n| p.craft && !n.is_empty()) {
        Some(name) => format!("{name} {} ", separator(look, CLASS_SEPARATE_KEY, CLASS_SEPARATOR_FALLBACK)),
        None => String::new(),
    }
}

fn key(k: &Option<String>) -> Option<&str> {
    k.as_deref().map(str::trim).filter(|k| !k.is_empty())
}

/// The short composition.
pub(crate) fn world_short(p: &WorldTipParts, look: Lookup) -> String {
    let mut out = name_part(p, look);
    match key(&p.tooltip).filter(|_| !p.craft || p.short_tooltip) {
        Some(k) => out.push_str(&look(k)),
        None => out.push_str(&look(&p.class_name)),
    }
    out
}

/// The verbose composition.
pub(crate) fn world_verbose(p: &WorldTipParts, look: Lookup) -> String {
    let mut out = name_part(p, look);
    match key(&p.tooltip) {
        Some(k) => out.push_str(&look(k)),
        None => out.push_str(&look(&p.class_name)),
    }
    if let Some(v) = key(&p.verbose) {
        out.push_str(&separator(look, TOOLTIP_SEPARATE_KEY, TOOLTIP_SEPARATOR_FALLBACK));
        out.push('\n');
        out.push_str(&look(v));
    }
    out
}


/// The hotkey marker of the original's tooltip strings: the character after it is drawn underlined
/// and the marker itself is not drawn (measured at one window size, in a command's name and again
/// inside its angle brackets).
pub(crate) const HOTKEY_MARK: char = '^';

/// The string-table keys of the cost line (`GUI_CP_START_EXTRA`, `GUI_CP_AMOUNT_SEPARATE`,
/// `GUI_CP_END_EXTRA`): the opening bracket, the separator between entries and the closing bracket.
/// Read from the executable, static; the composition measured at one window size on four build items.
pub(crate) const COST_START_KEY: &str = "GUI_CP_START_EXTRA";
pub(crate) const COST_SEPARATE_KEY: &str = "GUI_CP_AMOUNT_SEPARATE";
pub(crate) const COST_END_KEY: &str = "GUI_CP_END_EXTRA";
/// Used when the table lacks the key: STA64's own.
pub(crate) const COST_START_FALLBACK: &str = "(";
pub(crate) const COST_SEPARATE_FALLBACK: &str = "/";
pub(crate) const COST_END_FALLBACK: &str = ")";

/// Put the key the player has bound into a hotkey slot of `text`, then consume the markers.
///
/// Slot rule (read from the executable, static): a single character directly before a `>`, that
/// follows a `<` (with the marker between them or not) and is not preceded by a letter or digit,
/// is the key; `bound` replaces it, upper-cased. Without a binding (`None`) the string's own letter
/// stays. Markers: each [`HOTKEY_MARK`] is removed and the character after it is reported by its
/// index in the returned text, for the caller to draw underlined; a marker at the end is removed.
/// Text without a marker or slot comes back unchanged with no indices.
pub(crate) fn hotkey_text(text: &str, bound: Option<char>) -> (String, Vec<usize>) {
    let mut chars: Vec<char> = text.chars().collect();
    if let Some(key) = bound.filter(|c| c.is_ascii_alphanumeric()) {
        for j in 1..chars.len().saturating_sub(1) {
            if chars[j + 1] != '>' || matches!(chars[j], '<' | '>') || chars[j - 1].is_alphanumeric() {
                continue;
            }
            let opened = chars[j - 1] == '<' || (chars[j - 1] == HOTKEY_MARK && j >= 2 && chars[j - 2] == '<');
            if opened {
                chars[j] = key.to_ascii_uppercase();
            }
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut marks = Vec::new();
    let mut underline_next = false;
    let mut n = 0usize;
    for c in chars {
        if c == HOTKEY_MARK && !underline_next {
            underline_next = true;
            continue;
        }
        if underline_next {
            marks.push(n);
            underline_next = false;
        }
        out.push(c);
        n += 1;
    }
    (out, marks)
}

/// One entry of a build item's cost line.
#[derive(Clone, Debug, PartialEq)]
pub struct CostPart {
    /// The string-table key of the resource's name (`GUI_CP_DILITHIUM_RES`, ...).
    pub key: std::borrow::Cow<'static, str>,
    /// The name used when the table lacks the key: STA64's own.
    pub fallback: String,
    /// Race-selected compact resource icon or text.
    pub compact: Option<String>,
    pub amount: f32,
    /// When the entry is listed.
    pub shown: Shown,
}

/// When a cost-line entry is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Its amount is above zero: every cost in every engine but Roots, and the officer cost in Roots
    /// too (read from the executable, static).
    AboveZero,
    /// Its amount is not zero, so a negative cost is listed: the Roots engine's five other costs
    /// (read from the executable, static).
    NonZero,
    /// Decided when the parts were made, per form: an entry whose amount is not what its test reads
    /// (the Roots build-time entry and scaled officer cost).
    Forms { short: bool, verbose: bool },
}

impl Shown {
    fn shows(self, amount: f32, full: bool) -> bool {
        match self {
            Shown::AboveZero => amount > 0.0,
            Shown::NonZero => amount != 0.0,
            Shown::Forms { short, verbose } => if full { verbose } else { short },
        }
    }
}

/// What a build item's tooltip is made of: the definition's keys and costs, before any key is resolved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildTipParts {
    /// The class's `tooltip` key (or text).
    pub tooltip: String,
    /// The class's `verboseTooltip` key.
    pub verbose: Option<String>,
    /// The class's `hotkeyLabel` key.
    pub hotkey: Option<String>,
    /// The costs in the fixed resource order (dilithium, metal, latinum, biomatter, crew, officers).
    pub cost: Vec<CostPart>,
    /// Build duration in game seconds, when the A2FO extension is active.
    pub build_seconds: Option<u32>,
    /// Failing tech-tree conditions, with prerequisite captions ready to localize.
    pub requirements: Vec<sta_content::techtree::Unmet>,
    /// The fleet limit the item counts against.
    pub fleet_cap: Option<FleetCapLine>,
}

/// The fleet limit line of a Dominion War build item: the cap file's text for the count, with its number
/// slots filled (read from the hook, static).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FleetCapLine {
    /// The string-table key (or text).
    pub text: String,
    pub sums: sta_content::techtree::FleetCapUse,
}

/// The string-table key of the line that says what one ship of the class counts for (read from the hook, static).
pub(crate) const CLASS_VALUE_KEY: &str = "GUI_CP_CAP_CLASSVALUE";

/// What a button's tooltip takes from the definitions under the stock look, beyond its own text.
#[derive(Clone, Debug, PartialEq)]
pub enum StockTip {
    /// A build item: class text, hotkey label and cost line.
    Build(BuildTipParts),
    /// A special-weapon button: its text, then the text of the weapon's `hotkeyLabel` key when it has one, and what the
    /// player's technology lacks for it. `cost`: what a replacement weapon needs (Fleet Operations 4 and Roots).
    Special { hotkey: Option<String>, requirements: Vec<sta_content::techtree::Unmet>, cost: Vec<CostPart> },
    /// A resource template with two native `%d` number slots (crew stock and capacity).
    TwoNumbers(i64, i64),
    /// Fleet Operations system detail: class tooltip followed by its authored verbose text.
    ClassDetails,
    /// As [`ClassDetails`](Self::ClassDetails) from the verbose delay only: nothing shows at the
    /// short delay (the Fleet Operations effect bar's icons, which set no short text).
    VerboseClassDetails,
    /// An individual meter or subsystem, with live values.
    Readout(crate::ui::hud::readouts::ReadoutText),
}

pub(crate) fn class_details(short: &str, verbose: Option<&str>, look: Lookup) -> String {
    let short = look(short);
    let Some(verbose) = verbose else { return short };
    let verbose = look(verbose);
    if short.is_empty() || verbose.is_empty() { return String::new() }
    format!("{short}{}\n{verbose}", separator(look, TOOLTIP_SEPARATE_KEY, TOOLTIP_SEPARATOR_FALLBACK))
}

/// A special-weapon button's tooltip: the weapon's text and, after a space, its `hotkeyLabel` text. The verbose form
/// goes on with the colon string, a line break and the weapon's `verboseTooltip` text when it has one,
/// then a line for each unmet requirement (`None`: the short form; read from the executable, static), and last
/// the cost line (read from the Fleet Operations hooks, static).
pub(crate) fn special(short: &str, label: Option<&str>, verbose: Option<(Option<&str>, &[sta_content::techtree::Unmet], &[CostPart])>, look: Lookup) -> String {
    let mut out = look(short);
    if let Some(label) = label {
        push_label(&mut out, label, look);
    }
    let Some((text, requirements, cost)) = verbose else { return out };
    if let Some(text) = text.filter(|key| !key.trim().is_empty()) {
        out.push_str(&separator(look, TOOLTIP_SEPARATE_KEY, TOOLTIP_SEPARATOR_FALLBACK));
        out.push('\n');
        out.push_str(&look(text));
    }
    for unmet in requirements {
        out.push('\n');
        out.push_str(&requirement(unmet, look));
    }
    if let Some(cost) = cost_line(cost, None, look, true) {
        out.push('\n');
        out.push_str(&cost);
    }
    out
}

/// Add a `hotkeyLabel` text to `line`. A label the table cannot resolve is left out rather than shown as a key.
fn push_label(line: &mut String, label: &str, look: Lookup) {
    let text = look(label);
    if text != label {
        line.push(' ');
        line.push_str(&text);
    }
}

/// Localize first, then substitute the two numeric slots in a native resource template.
pub(crate) fn two_numbers(key: &str, first: i64, second: i64, look: Lookup) -> String {
    let text = look(key);
    text.replacen("%d", &first.to_string(), 1).replacen("%d", &second.to_string(), 1)
}

fn first_line(p: &BuildTipParts, look: Lookup) -> String {
    let mut line = look(&p.tooltip);
    line.push_str(&separator(look, TOOLTIP_SEPARATE_KEY, TOOLTIP_SEPARATOR_FALLBACK));
    if let Some(label) = p.hotkey.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        push_label(&mut line, label, look);
    }
    line
}

/// The cost line: the opening bracket, entries `amount name` (the name's first letter when `full` is
/// false) apart by the separator with a space each side, the closing bracket. An entry is listed by its
/// [`Shown`] test (stock: above zero). No entry at all gives no line: STA64's own, the original shows the
/// closing bracket alone (read from the executable, static).
fn cost_line(cost: &[CostPart], build_seconds: Option<u32>, look: Lookup, full: bool) -> Option<String> {
    let entries: Vec<String> = cost
        .iter()
        .filter(|c| c.shown.shows(c.amount, full))
        .map(|c| {
            let name = look(&c.key);
            let name = if name == c.key { c.fallback.clone() } else { name };
            let name = if full { name } else if let Some(key) = &c.compact { look(key) } else { name.chars().next().map(String::from).unwrap_or_default() };
            format!("{} {name}", c.amount as i64)
        })
        .collect();
    if entries.is_empty() && build_seconds.is_none() {
        return None;
    }
    let separator_text = separator(look, COST_SEPARATE_KEY, COST_SEPARATE_FALLBACK);
    let mut contents = entries.join(&format!(" {separator_text} "));
    if let Some(seconds) = build_seconds {
        if !contents.is_empty() {
            contents.push(' ');
            contents.push_str(&separator_text);
        }
        // The sprite font maps the Windows-1252 character to the icon at 0x8a.
        let unit = if !full { "\u{160}" } else if seconds == 1 { "second" } else { "seconds" };
        contents.push_str(&format!("{seconds} {unit}"));
    }
    Some(format!(
        "{} {} {}",
        separator(look, COST_START_KEY, COST_START_FALLBACK),
        contents,
        separator(look, COST_END_KEY, COST_END_FALLBACK)
    ))
}

/// A build item's short tooltip: the class text, a colon and the hotkey label's text, then the cost
/// line with the first letter of each resource.
pub(crate) fn build_short(p: &BuildTipParts, look: Lookup) -> String {
    let mut out = first_line(p, look);
    if let Some(cost) = cost_line(&p.cost, p.build_seconds, look, false) {
        out.push('\n');
        out.push_str(&cost);
    }
    out
}

/// A build item's verbose tooltip includes full costs and any unmet tech conditions.
pub(crate) fn build_verbose(p: &BuildTipParts, look: Lookup) -> String {
    let mut out = first_line(p, look);
    if let Some(v) = key(&p.verbose) {
        out.push('\n');
        out.push_str(&look(v));
    }
    if let Some(cost) = cost_line(&p.cost, p.build_seconds, look, true) {
        out.push('\n');
        out.push_str(&cost);
    }
    for unmet in &p.requirements {
        out.push('\n');
        out.push_str(&requirement(unmet, look));
    }
    if let Some(cap) = &p.fleet_cap {
        out.push('\n');
        out.push_str(&two_numbers(&cap.text, cap.sums.used, cap.sums.max, look));
        if cap.sums.own > 1 {
            out.push('\n');
            out.push_str(&look(CLASS_VALUE_KEY).replacen("%d", &cap.sums.own.to_string(), 1));
        }
    }
    out
}

pub(in crate::ui::hud) fn requirement(unmet: &sta_content::techtree::Unmet, look: Lookup) -> String {
    use sta_content::techtree::Unmet;

    match unmet {
        Unmet::Missing(name) => format!("{} {}", separator(look, "GUI_CP_REQUIRE", "needs"), look(name)),
        Unmet::Unobtainable(name) => format!("{} {}, which cannot be built", separator(look, "GUI_CP_REQUIRE", "needs"), look(name)),
        Unmet::Forbidden(name) => format!("not with {}", look(name)),
        Unmet::NoAlly(race) if race.is_empty() => "needs a qualifying ally".into(),
        Unmet::NoAlly(race) => format!("needs an ally of {}", look(race)),
        Unmet::NoEnemy(race) if race.is_empty() => "needs a qualifying enemy".into(),
        Unmet::NoEnemy(race) => format!("needs an enemy of {}", look(race)),
        Unmet::WrongRace(race) => format!("only {} can build it", look(race)),
        Unmet::CapacityFull(cap) => format!("{} is full", look(cap)),
        Unmet::AlreadyResearched => "already researched".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An authored table: keys to texts, anything else shows as written.
    fn table(key: &str) -> String {
        match key {
            "K_CLASS" => "Alpha Class".into(),
            "K_TIP" => "Alpha Class Mk II".into(),
            "K_VERB" => "A long\nparagraph.".into(),
            "GUI_CP_CLASS_SEPARATE" => "~".into(),
            "GUI_CP_TOOLTIP_SEPARATE" => "!".into(),
            other => other.into(),
        }
    }

    #[test]
    fn native_two_number_template_localizes_before_substitution_and_preserves_empty_text() {
        let look = |key: &str| match key {
            "CREW" => "Crew: %d/%d".to_owned(),
            "EMPTY" => String::new(),
            other => other.to_owned(),
        };
        assert_eq!(two_numbers("CREW", 7, 12, &look), "Crew: 7/12");
        assert_eq!(two_numbers("EMPTY", 7, 12, &look), "");
    }

    #[test]
    fn fleet_ops_class_details_resolve_each_authored_key_at_display_time() {
        let look = |key: &str| match key {
            "SHORT" => "Class".to_owned(),
            "VERBOSE" => "Long description".to_owned(),
            "GUI_CP_TOOLTIP_SEPARATE" => "!".to_owned(),
            other => other.to_owned(),
        };
        assert_eq!(class_details("SHORT", Some("VERBOSE"), &look), "Class!\nLong description");
        assert_eq!(class_details("SHORT", None, &look), "Class");
        let blank = |key: &str| if key == "VERBOSE" { String::new() } else { look(key) };
        assert_eq!(class_details("SHORT", Some("VERBOSE"), &blank), "");
    }

    fn parts() -> WorldTipParts {
        WorldTipParts { craft: true, short_tooltip: false, name: Some("Hull 7".into()), class_name: "K_CLASS".into(), tooltip: Some("K_TIP".into()), verbose: Some("K_VERB".into()) }
    }

    #[test]
    fn a_named_craft_gives_name_separator_class_in_the_short_form() {
        assert_eq!(world_short(&parts(), &table), "Hull 7 ~ Alpha Class");
    }

    #[test]
    fn fleet_operations_4_and_roots_take_the_tooltip_text_in_a_craft_s_short_form() {
        use sta_content::Profile;
        for profile in Profile::ALL {
            let p = WorldTipParts { short_tooltip: craft_short_takes_tooltip(profile), ..parts() };
            let fo4 = matches!(profile, Profile::FleetOps4 | Profile::Fo4);
            assert_eq!(world_short(&p, &table), if fo4 { "Hull 7 ~ Alpha Class Mk II" } else { "Hull 7 ~ Alpha Class" }, "{profile:?}");
            let bare = WorldTipParts { tooltip: None, ..p };
            assert_eq!(world_short(&bare, &table), "Hull 7 ~ Alpha Class", "{profile:?}");
        }
    }

    #[test]
    fn the_verbose_form_swaps_the_class_for_the_tooltip_text_and_adds_a_paragraph() {
        assert_eq!(world_verbose(&parts(), &table), "Hull 7 ~ Alpha Class Mk II!\nA long\nparagraph.");
    }

    #[test]
    fn a_craft_without_a_name_gives_the_class_alone() {
        let p = WorldTipParts { name: None, ..parts() };
        assert_eq!(world_short(&p, &table), "Alpha Class");
        assert_eq!(world_verbose(&p, &table), "Alpha Class Mk II!\nA long\nparagraph.");
        let blank = WorldTipParts { name: Some("  ".into()), ..parts() };
        assert_eq!(world_short(&blank, &table), "Alpha Class");
    }

    #[test]
    fn a_class_without_the_keys_falls_back_to_the_class_name_and_has_no_paragraph() {
        let p = WorldTipParts { tooltip: None, verbose: None, ..parts() };
        assert_eq!(world_short(&p, &table), "Hull 7 ~ Alpha Class");
        assert_eq!(world_verbose(&p, &table), "Hull 7 ~ Alpha Class");
        let empty = WorldTipParts { tooltip: Some(" ".into()), verbose: Some(String::new()), ..parts() };
        assert_eq!(world_verbose(&empty, &table), "Hull 7 ~ Alpha Class");
    }

    #[test]
    fn a_non_craft_shows_its_tooltip_text_in_the_short_form_and_never_a_name() {
        let p = WorldTipParts { craft: false, ..parts() };
        assert_eq!(world_short(&p, &table), "Alpha Class Mk II");
        assert_eq!(world_verbose(&p, &table), "Alpha Class Mk II!\nA long\nparagraph.");
        let bare = WorldTipParts { tooltip: None, ..p };
        assert_eq!(world_short(&bare, &table), "Alpha Class");
    }

    #[test]
    fn separators_the_table_lacks_fall_back() {
        let bare = |k: &str| match k {
            "K_VERB" => "More.".to_owned(),
            other => other.to_owned(),
        };
        assert_eq!(world_short(&parts(), &bare), format!("Hull 7 {CLASS_SEPARATOR_FALLBACK} K_CLASS"));
        assert_eq!(world_verbose(&parts(), &bare), format!("Hull 7 {CLASS_SEPARATOR_FALLBACK} K_TIP{TOOLTIP_SEPARATOR_FALLBACK}\nMore."));
    }

    // ----- hotkey slots and markers -----

    #[test]
    fn the_marker_is_consumed_and_the_next_character_is_reported_in_the_name_and_the_brackets() {
        assert_eq!(hotkey_text("^Zap <^Z>", None), ("Zap <Z>".to_owned(), vec![0, 5]));
        // A marker mid-word, two on one line, one at the end (dropped).
        assert_eq!(hotkey_text("a^bc d^e^", None), ("abc de".to_owned(), vec![1, 5]));
        // Text without a marker or slot is untouched.
        assert_eq!(hotkey_text("Plain tip: <F2>", None), ("Plain tip: <F2>".to_owned(), vec![]));
        assert_eq!(hotkey_text("", Some('Q')), (String::new(), vec![]));
        // The second line of a verbose text counts its characters from the start of the whole text.
        assert_eq!(hotkey_text("x\n^y", None), ("x\ny".to_owned(), vec![2]));
    }

    #[test]
    fn the_bound_key_fills_the_slot_and_the_own_letter_stays_without_a_binding() {
        assert_eq!(hotkey_text("^Zap <^Z>", Some('q')), ("Zap <Q>".to_owned(), vec![0, 5]));
        assert_eq!(hotkey_text("Zap <Z>", Some('7')), ("Zap <7>".to_owned(), vec![]));
        assert_eq!(hotkey_text("Zap <^Z>: Does zapping.", None).0, "Zap <Z>: Does zapping.");
        // A slot after a letter or digit (a key name such as F2), several characters, or no opening bracket are left alone.
        assert_eq!(hotkey_text("Go <F2>", Some('q')).0, "Go <F2>");
        assert_eq!(hotkey_text("Go <ab>", Some('q')).0, "Go <ab>");
        assert_eq!(hotkey_text("Go a>", Some('q')).0, "Go a>");
        // Only a letter or digit key is a character; another key leaves the string's letter.
        assert_eq!(hotkey_text("Go <G>", Some('+')).0, "Go <G>");
    }

    // ----- build items -----

    fn build_table(key: &str) -> String {
        match key {
            "K_TIP" => "Zed Class".into(),
            "K_VERB" => "A long\nparagraph.".into(),
            "K_LABEL" => "<F9>".into(),
            "GUI_CP_TOOLTIP_SEPARATE" => "!".into(),
            "GUI_CP_START_EXTRA" => "[".into(),
            "GUI_CP_AMOUNT_SEPARATE" => "|".into(),
            "GUI_CP_END_EXTRA" => "]".into(),
            "RES_D" => "dust".into(),
            "RES_M" => "mud".into(),
            "RES_L" => "lace".into(),
            "RES_B" => "bog".into(),
            "RES_C" => "hands".into(),
            "RES_O" => "bosses".into(),
            other => other.into(),
        }
    }

    fn part(key: &'static str, amount: f32) -> CostPart {
        CostPart { compact: None, key: key.into(), fallback: format!("fb-{key}"), amount, shown: Shown::AboveZero }
    }

    fn build_parts() -> BuildTipParts {
        BuildTipParts {
            tooltip: "K_TIP".into(),
            verbose: Some("K_VERB".into()),
            hotkey: Some("K_LABEL".into()),
            cost: vec![part("RES_D", 100.0), part("RES_M", 0.0), part("RES_L", 80.0), part("RES_B", 0.0), part("RES_C", 6.0), part("RES_O", 2.0)],
            build_seconds: None,
            requirements: Vec::new(),
            fleet_cap: None,
        }
    }

    #[test]
    fn a_build_items_short_text_is_the_class_text_a_colon_the_hotkey_and_the_cost_line_with_first_letters() {
        assert_eq!(build_short(&build_parts(), &build_table), "Zed Class! <F9>\n[ 100 d | 80 l | 6 h | 2 b ]");
    }

    #[test]
    fn the_verbose_text_has_the_same_first_line_the_description_and_the_cost_line_with_full_names() {
        assert_eq!(build_verbose(&build_parts(), &build_table), "Zed Class! <F9>\nA long\nparagraph.\n[ 100 dust | 80 lace | 6 hands | 2 bosses ]");
    }

    #[test]
    fn a2fo_puts_its_compact_or_verbose_time_before_the_cost_bracket() {
        let parts = BuildTipParts { build_seconds: Some(42), ..build_parts() };
        assert!(build_short(&parts, &build_table).ends_with("2 b |42 \u{160} ]"));
        assert!(build_verbose(&parts, &build_table).ends_with("2 bosses |42 seconds ]"));
        let parts = BuildTipParts { build_seconds: Some(1), cost: Vec::new(), ..build_parts() };
        assert!(build_verbose(&parts, &build_table).ends_with("[ 1 second ]"));
        assert_eq!(crate::render::sprite_font::windows_1252('\u{160}'), 0x8a);
    }

    #[test]
    fn extra_resources_use_the_whole_compact_icon_and_verbose_name() {
        let mut part = part("Credits", 3.0);
        part.compact = Some("K_ICON".into());
        part.fallback = "Credits".into();
        let look = |k: &str| if k == "K_ICON" { "TC".into() } else { k.into() };
        assert_eq!(cost_line(std::slice::from_ref(&part), None, &look, false).as_deref(), Some("( 3 TC )"));
        assert_eq!(cost_line(&[part], None, &look, true).as_deref(), Some("( 3 Credits )"));
    }

    #[test]
    fn a_special_buttons_text_ends_with_the_label_and_the_verbose_form_goes_on() {
        let look = |key: &str| match key {
            "K_BEAM" => "Zed Beam".to_owned(),
            "K_KEY" => "<F4>".to_owned(),
            "K_ABOUT" => "About the beam.".to_owned(),
            TOOLTIP_SEPARATE_KEY => "!".to_owned(),
            other => other.to_owned(),
        };
        assert_eq!(special("K_BEAM", Some("K_KEY"), None, &look), "Zed Beam <F4>", "no separator before the label");
        assert_eq!(special("K_BEAM", Some("K_KEY"), Some((Some("K_ABOUT"), &[], &[])), &look), "Zed Beam <F4>!\nAbout the beam.");
        assert_eq!(special("K_BEAM", Some("K_NONE"), None, &look), "Zed Beam", "a label the table lacks");
        assert_eq!(special("K_BEAM", None, Some((Some("K_ABOUT"), &[], &[])), &look), "Zed Beam!\nAbout the beam.");
        let lacks = [sta_content::techtree::Unmet::Missing("K_LAB".into())];
        assert_eq!(special("K_BEAM", None, Some((None, &lacks, &[])), &look), "Zed Beam\nneeds K_LAB");
        // The cost line comes last, and only in the verbose form.
        let cost = [part("K_DUST", 7.0), part("K_LACE", 0.0)];
        assert_eq!(special("K_BEAM", None, Some((None, &lacks, &cost)), &look), "Zed Beam\nneeds K_LAB\n( 7 fb-K_DUST )");
    }

    #[test]
    fn the_fleet_limit_ends_the_verbose_text_and_names_a_class_that_counts_for_more_than_one() {
        use sta_content::techtree::FleetCapUse;
        let look = |key: &str| match key {
            "K_CAP" => "Fleet %d of %d".to_owned(),
            CLASS_VALUE_KEY => "Counts for %d".to_owned(),
            other => build_table(other),
        };
        let with = |own| BuildTipParts {
            cost: Vec::new(),
            fleet_cap: Some(FleetCapLine { text: "K_CAP".into(), sums: FleetCapUse { used: 4, max: 9, own } }),
            ..build_parts()
        };
        assert_eq!(build_verbose(&with(1), &look), "Zed Class! <F9>\nA long\nparagraph.\nFleet 4 of 9");
        assert_eq!(build_verbose(&with(3), &look), "Zed Class! <F9>\nA long\nparagraph.\nFleet 4 of 9\nCounts for 3");
        assert_eq!(build_short(&with(3), &look), "Zed Class! <F9>");
    }

    #[test]
    fn a_build_item_without_a_hotkey_label_or_a_verbose_text_leaves_them_out() {
        let p = BuildTipParts { hotkey: None, verbose: None, ..build_parts() };
        assert_eq!(build_short(&p, &build_table), "Zed Class!\n[ 100 d | 80 l | 6 h | 2 b ]");
        assert_eq!(build_verbose(&p, &build_table), "Zed Class!\n[ 100 dust | 80 lace | 6 hands | 2 bosses ]");
        // A label the table cannot resolve is left out, not shown as a key.
        let unresolved = BuildTipParts { hotkey: Some("NO_SUCH_LABEL".into()), ..build_parts() };
        assert!(build_short(&unresolved, &build_table).starts_with("Zed Class!\n"));
    }

    #[test]
    fn zero_costs_are_omitted_the_order_is_the_lists_and_no_cost_gives_no_line() {
        let only_crew = BuildTipParts { cost: vec![part("RES_D", 0.0), part("RES_C", 4.0)], ..build_parts() };
        assert_eq!(build_short(&only_crew, &build_table), "Zed Class! <F9>\n[ 4 h ]");
        let free = BuildTipParts { cost: vec![part("RES_D", 0.0), part("RES_C", -1.0)], ..build_parts() };
        assert_eq!(build_short(&free, &build_table), "Zed Class! <F9>");
        assert_eq!(build_verbose(&free, &build_table), "Zed Class! <F9>\nA long\nparagraph.");
    }

    #[test]
    fn missing_table_keys_fall_back_to_stas64s_own_literals() {
        let bare = |k: &str| k.to_owned();
        let p = BuildTipParts { hotkey: None, ..build_parts() };
        assert_eq!(
            build_short(&p, &bare),
            format!("K_TIP{TOOLTIP_SEPARATOR_FALLBACK}\n{COST_START_FALLBACK} 100 f {COST_SEPARATE_FALLBACK} 80 f {COST_SEPARATE_FALLBACK} 6 f {COST_SEPARATE_FALLBACK} 2 f {COST_END_FALLBACK}")
        );
        let v = build_verbose(&p, &bare);
        assert!(v.ends_with(&format!("{COST_START_FALLBACK} 100 fb-RES_D {COST_SEPARATE_FALLBACK} 80 fb-RES_L {COST_SEPARATE_FALLBACK} 6 fb-RES_C {COST_SEPARATE_FALLBACK} 2 fb-RES_O {COST_END_FALLBACK}")), "{v}");
    }
}
