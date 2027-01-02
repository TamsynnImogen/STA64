//! ODF ("object definition file") parsing.
//!
//! Format, as used by Armada I/II and Fleet Operations:
//! - `key = value` lines; keys are case-insensitive.
//! - `//` starts a comment (outside quoted strings).
//! - `#include "other.odf"` pulls in another ODF. Includes are resolved by file
//!   name across all known ODF folders, so the folder is organisational only.
//! - An ODF's own keys override anything it includes. Ordinary resolvers use
//!   the last exact assignment. [`LookupPolicy::ExactFirst`] selects the first
//!   exact assignment within each file for stock Armada II, while
//!   [`LookupPolicy::PrefixFirst`] selects the Armada I first-prefix rule.
//! - Quoted list rows may continue an assignment on following lines.
//! - Fleet Operations layers its files (a mod's over its parent's over the
//!   game's). An include of the root file's own name is its **next version
//!   down** ([`resolve_layered`]): a mod's `x.odf` that includes `x.odf`
//!   inherits the parent's `x.odf` and changes only what it writes. Each such
//!   include, in the order the tree is read, takes the next version below the
//!   last one taken (the rule of `a2fmt::Odf::load_layered`). With no version
//!   left the include is cut, as the game does, and listed in [`Odf::cut`].
//!   Any other loop is an [`OdfError::IncludeCycle`].
//!
//! Values are kept as raw text with typed accessors; interpretation belongs to
//! the systems that consume them.

use std::collections::{BTreeSet, HashMap};

pub mod cst;
pub use cst::{Cst, GroupTable, LineKind};
pub mod diagnostics;
pub use diagnostics::DuplicateEntry;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum OdfError {
    #[error("include not found: {0}")]
    IncludeNotFound(String),
    #[error("include cycle: {0}")]
    IncludeCycle(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Key as written (original case).
    pub key: String,
    pub value: String,
    pub line: usize,
    /// Table rows that follow the assignment: lines of the form
    /// `"name" value...` (a per-target row of `hitChance`, `damageBase`, ...),
    /// as written, comments stripped. Rows of quoted strings only are part
    /// of `value` instead (a name list).
    pub rows: Vec<String>,
}

/// One parsed file, before include resolution.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawOdf {
    pub includes: Vec<String>,
    pub entries: Vec<Entry>,
}

pub fn parse(text: &str) -> RawOdf {
    let mut out = RawOdf::default();
    let mut continuation: Option<usize> = None;
    for (i, line) in text.lines().enumerate() {
        let line = strip_comment(line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            continuation = None;
            let rest = rest.trim_start();
            if rest.get(..7).is_some_and(|w| w.eq_ignore_ascii_case("include")) {
                let name = unquote(rest[7..].trim());
                if !name.is_empty() {
                    out.includes.push(name.to_owned());
                }
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            continuation = None;
            continue;
        }
        if is_quoted_continuation(line) {
            if let Some(entry) = continuation.and_then(|index| out.entries.get_mut(index)) {
                if !entry.value.is_empty() {
                    entry.value.push(' ');
                }
                entry.value.push_str(line);
            }
            continue;
        }
        if is_table_row(line)
            && let Some(entry) = continuation.and_then(|index| out.entries.get_mut(index))
        {
            entry.rows.push(line.to_owned());
            continue;
        }
        continuation = None;
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                out.entries.push(Entry {
                    key: key.to_owned(),
                    value: v.trim().to_owned(),
                    line: i + 1,
                    rows: Vec::new(),
                });
                continuation = Some(out.entries.len() - 1);
            }
        }
    }
    out
}

fn is_quoted_continuation(line: &str) -> bool {
    let mut rest = line.trim();
    if !rest.starts_with('"') {
        return false;
    }
    while let Some(quoted) = rest.strip_prefix('"') {
        let Some(end) = quoted.find('"') else { return false };
        rest = quoted[end + 1..].trim_start();
        if rest.is_empty() {
            return true;
        }
    }
    false
}

/// A table row: one quoted name, then at least one unquoted token, and no
/// `=` outside the quotes (`"fbattle.odf" 0.5`).
fn is_table_row(line: &str) -> bool {
    let Some(quoted) = line.trim().strip_prefix('"') else { return false };
    let Some(end) = quoted.find('"') else { return false };
    let rest = quoted[end + 1..].trim();
    !rest.is_empty() && !rest.starts_with('"') && !rest.contains('=')
}

fn strip_comment(line: &str) -> &str {
    let mut in_quote = false;
    let b = line.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'"' => in_quote = !in_quote,
            b'/' if !in_quote && b.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(s)
}

fn number(value: &str) -> Option<&str> {
    let first = value.split_whitespace().next()?;
    Some(first.trim_end_matches(';').trim_end_matches(['f', 'F']).trim_end_matches(';'))
}

/// Where the winning assignment of an ODF key came from (CON-34 `why`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeySource {
    /// File name with `.odf`, as it was included (shared between the keys of one file).
    pub file: std::sync::Arc<str>,
    /// Which copy of that file: 0 is the highest-priority layer's, 1 the one
    /// it hides (a self-include), and so on, as `resolve_layered` counts.
    pub version: usize,
    /// 1-based line of the assignment.
    pub line: usize,
}

/// Assignment selection; parsing and include validation are unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LookupPolicy {
    /// Whole-key matching, with later assignments replacing earlier ones.
    #[default]
    Exact,
    /// Whole-key matching, with the first assignment in each file winning.
    /// A file's own keys still override its includes. Stock Armada II rule:
    /// measured on the running game for two keys; other value types unmeasured.
    ExactFirst,
    /// Whole-key matching, first definition across the file and its ordered
    /// include tree. Fleet Operations 4 ParameterDB rule (static).
    FirstDefinition,
    /// First case-insensitive prefix match, own assignments before includes.
    /// Armada I rule: read from the executable, static; lexer parity unmeasured.
    PrefixFirst,
}

/// How typed values are read from their text. Lookup is unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ValueRules {
    /// STA64's own reading: surrounding quotes are optional on strings and numbers.
    #[default]
    Lenient,
    /// The classic engines' getters (Armada I, Armada II and the Fleet Operations engines, read
    /// from the executables, static): a string is the text between the first two `"` of the
    /// value and a value without them counts as absent; a number is the leading number of the
    /// text, quotes included, so a quoted number or a word reads as zero.
    Classic,
}

/// The leading decimal number of `text` as C `atof`/`%g` reads it: leading blanks, an optional
/// sign, digits with an optional point, an optional exponent; reading stops at the first other
/// character. `None` when no digit leads. Returns the number's text (without the leading blanks)
/// and the bytes consumed; parse the text as the width the engine stores (`f32` for a float key).
pub fn leading_number(text: &str) -> Option<(&str, usize)> {
    let b = text.as_bytes();
    let mut i = b.iter().take_while(|c| c.is_ascii_whitespace()).count();
    let start = i;
    if matches!(b.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let int = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    i += int;
    let mut frac = 0;
    if b.get(i) == Some(&b'.') {
        frac = b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if int + frac > 0 {
            i += 1 + frac;
        }
    }
    if int + frac == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let digits = b[j..].iter().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            i = j + digits;
        }
    }
    Some((&text[start..i], i))
}

/// The text between the first two `"` of `value`, if it has two.
pub fn between_quotes(value: &str) -> Option<&str> {
    let open = value.find('"')? + 1;
    let close = value[open..].find('"')?;
    Some(&value[open..open + close])
}

#[derive(Debug, Clone)]
struct Candidate {
    key: String,
    value: String,
    rows: String,
    source: KeySource,
}

/// A nonempty lookup whose value changes under prefix-first selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupChange {
    pub key: String,
    pub exact: Option<String>,
    pub selected: String,
    pub source: KeySource,
}

/// A fully resolved ODF with includes flattened under its lookup policy.
#[derive(Debug, Clone, Default)]
pub struct Odf {
    pub name: String,
    policy: LookupPolicy,
    value_rules: ValueRules,
    candidates: Vec<Candidate>,
    values: HashMap<String, String>,
    sources: HashMap<String, KeySource>,
    /// Table rows of the winning assignment of each key that has any, one
    /// row per line (a single allocation: Fleet Operations has millions of rows).
    rows: HashMap<String, String>,
    /// Keys in first-definition order, original case.
    order: Vec<String>,
    /// Includes of the root's own name that had no lower version left, so
    /// were skipped (stock files that include themselves).
    pub cut: Vec<String>,
}

impl Odf {
    /// Assignment-selection policy used by this resolved file.
    pub fn lookup_policy(&self) -> LookupPolicy {
        self.policy
    }

    /// How consumers that ask read typed values ([`quoted`](Self::quoted), [`number`](Self::number)).
    pub fn value_rules(&self) -> ValueRules {
        self.value_rules
    }

    /// This file with `rules` for its typed values.
    pub fn with_value_rules(mut self, rules: ValueRules) -> Self {
        self.value_rules = rules;
        self
    }

    /// A string key under the value rules. [`ValueRules::Lenient`]: [`str`](Self::str).
    /// [`ValueRules::Classic`]: the text between the first two `"` of the value; `None` when
    /// it has no such pair. Under [`LookupPolicy::PrefixFirst`] (Armada I) a matching line
    /// without a quote pair is passed over and the scan goes on to the next matching line
    /// (read from the executable, static).
    pub fn quoted(&self, key: &str) -> Option<&str> {
        if self.value_rules == ValueRules::Lenient {
            return self.str(key);
        }
        if self.policy == LookupPolicy::PrefixFirst {
            let key = key.to_ascii_lowercase();
            return self.candidates.iter()
                .filter(|entry| entry.key.starts_with(&key))
                .find_map(|entry| between_quotes(&entry.value));
        }
        between_quotes(self.raw(key)?)
    }

    /// A number key under the value rules. [`ValueRules::Lenient`]: [`f32`](Self::f32).
    /// [`ValueRules::Classic`]: the value's [`leading_number`], zero when there is none (a
    /// word or a quoted number); `None` only when the key is absent.
    pub fn number(&self, key: &str) -> Option<f64> {
        match self.value_rules {
            ValueRules::Lenient => self.f32(key).map(f64::from),
            // The engines store a float key in single precision.
            ValueRules::Classic => self.raw(key)
                .map(|raw| leading_number(raw).and_then(|(text, _)| text.parse::<f32>().ok()).map_or(0.0, f64::from)),
        }
    }

    fn candidate(&self, key: &str) -> Option<&Candidate> {
        let key = key.to_ascii_lowercase();
        self.candidates.iter().find(|entry| entry.key.starts_with(&key))
    }

    /// Exhaustive value-change audit for nonempty parsed-key queries: every
    /// possible successful prefix is checked, including names not authored as
    /// whole keys. Sorted independently of hash-map iteration. Unchanged values
    /// with different provenance are omitted.
    pub fn lookup_changes(&self) -> Vec<LookupChange> {
        if self.policy == LookupPolicy::Exact {
            return Vec::new();
        }
        let mut queries = BTreeSet::new();
        for entry in &self.candidates {
            for end in entry.key.char_indices().map(|(i, _)| i).skip(1).chain(std::iter::once(entry.key.len())) {
                queries.insert(&entry.key[..end]);
            }
        }
        queries.into_iter().filter_map(|key| {
            let selected = self.candidate(key)?;
            let exact = self.values.get(key);
            (exact.map(String::as_str) != Some(selected.value.as_str())).then(|| LookupChange {
                key: key.to_owned(), exact: exact.cloned(), selected: selected.value.clone(), source: selected.source.clone(),
            })
        }).collect()
    }

    fn set(&mut self, key: &str, value: &str, rows: &[String], source: KeySource) {
        let k = key.to_ascii_lowercase();
        self.sources.insert(k.clone(), source);
        // The rows belong to the assignment: a later assignment replaces them too.
        if rows.is_empty() {
            self.rows.remove(&k);
        } else {
            self.rows.insert(k.clone(), rows.join("\n"));
        }
        if self.values.insert(k, value.to_owned()).is_none() {
            self.order.push(key.to_owned());
        }
    }

    /// The table rows after the winning assignment of `key` (`"name" value...`
    /// lines, as written); none when it has none.
    pub fn rows(&self, key: &str) -> impl Iterator<Item = &str> {
        let rows = if self.policy == LookupPolicy::PrefixFirst {
            self.candidate(key).map(|entry| entry.rows.as_str())
        } else {
            self.rows.get(&key.to_ascii_lowercase()).map(String::as_str)
        };
        rows.unwrap_or("").lines()
    }

    /// Does the winning assignment of `key` have table rows?
    pub fn has_rows(&self, key: &str) -> bool {
        if self.policy == LookupPolicy::PrefixFirst {
            self.candidate(key).is_some_and(|entry| !entry.rows.is_empty())
        } else {
            self.rows.contains_key(&key.to_ascii_lowercase())
        }
    }

    /// The file, layer copy and line whose assignment of `key` won.
    pub fn source(&self, key: &str) -> Option<&KeySource> {
        if self.policy == LookupPolicy::PrefixFirst {
            self.candidate(key).map(|entry| &entry.source)
        } else {
            self.sources.get(&key.to_ascii_lowercase())
        }
    }

    /// The assignments whose text has a quote but no pair of them: key, value and place. Every classic
    /// engine takes a text between two quotes, so it ignores these ([`ValueRules::Classic`]). Under
    /// [`LookupPolicy::PrefixFirst`] every line counts, since a lookup can reach any of them.
    pub fn unclosed_strings(&self) -> Vec<(&str, &str, &KeySource)> {
        let all: Vec<(&str, &str, &KeySource)> = if self.policy == LookupPolicy::PrefixFirst {
            self.candidates.iter().map(|c| (c.key.as_str(), c.value.as_str(), &c.source)).collect()
        } else {
            self.keys().filter_map(|key| Some((key, self.raw(key)?, self.source(key)?))).collect()
        };
        all.into_iter().filter(|(_, value, _)| value.contains('"') && between_quotes(value).is_none()).collect()
    }

    /// Raw value text (quotes retained).
    pub fn raw(&self, key: &str) -> Option<&str> {
        if self.policy == LookupPolicy::PrefixFirst {
            self.candidate(key).map(|entry| entry.value.as_str())
        } else {
            self.values.get(&key.to_ascii_lowercase()).map(String::as_str)
        }
    }

    /// String value with surrounding quotes removed.
    pub fn str(&self, key: &str) -> Option<&str> {
        self.raw(key).map(unquote)
    }

    /// First number of the value. Accepts the suffixes stock files use: `1.0f`,
    /// a trailing `;` (physics ODFs: `forwardAccel = 1;`), and both.
    pub fn f32(&self, key: &str) -> Option<f32> {
        number(self.str(key)?)?.parse().ok()
    }

    pub fn i64(&self, key: &str) -> Option<i64> {
        let first = number(self.str(key)?)?;
        first.parse().ok().or_else(|| first.parse::<f64>().ok().map(|f| f as i64))
    }

    /// Flag value: `1`/`true`/`yes` or `0`/`false`/`no`, case ignored. A trailing `;` is
    /// accepted as it is on numbers ([`f32`](Self::f32), [`i64`](Self::i64)): the classic
    /// engines read a flag as the value's leading number, so `canTrade = 1;` is 1 there (read
    /// from the executables, static; see [`ValueRules::Classic`]).
    pub fn bool(&self, key: &str) -> Option<bool> {
        match self.str(key)?.trim_end_matches(';').trim_end().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some(true),
            "0" | "false" | "no" => Some(false),
            _ => None,
        }
    }

    /// Whitespace-separated list values (e.g. vectors, build lists).
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.str(key).map(|s| s.split_whitespace().collect()).unwrap_or_default()
    }

    pub fn class_label(&self) -> Option<&str> {
        self.str("classLabel")
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.order.iter().map(String::as_str)
    }
}

/// Resolve `name` and all of its includes. `load` maps an ODF file name (e.g.
/// `"fdefiant.odf"`) to its text, typically by searching the ODF folders of a VFS.
/// Only one version of each file exists, so a self-include is cut.
pub fn resolve(name: &str, load: &mut dyn FnMut(&str) -> Option<String>) -> Result<Odf, OdfError> {
    resolve_layered(name, &mut |n, version| if version == 0 { load(n) } else { None })
}

/// Resolve `name` over layered files. `load(name, version)` returns the text of
/// `name`'s `version`-th copy counting down from the highest-priority layer
/// (0 = the copy normally seen, 1 = the one it hides, ...), or `None`.
pub fn resolve_layered(name: &str, load: &mut dyn FnMut(&str, usize) -> Option<String>) -> Result<Odf, OdfError> {
    resolve_layered_with_policy(name, LookupPolicy::Exact, load)
}

/// Layered resolution with an explicit assignment-selection policy. The
/// ordinary resolver remains exact for callers without profile information.
pub fn resolve_layered_with_policy(name: &str, policy: LookupPolicy, load: &mut dyn FnMut(&str, usize) -> Option<String>) -> Result<Odf, OdfError> {
    let mut odf = Odf {
        name: name.to_owned(),
        policy,
        ..Default::default()
    };
    let mut walk = Walk {
        root: with_odf_ext(name).to_ascii_lowercase(),
        version: 0,
        stack: Vec::new(),
    };
    apply(name, 0, load, &mut odf, &mut walk)?;
    Ok(odf)
}

struct Walk {
    /// Root file name, lower case, with `.odf`.
    root: String,
    /// Last version of the root taken.
    version: usize,
    /// Files being applied, outermost first, as `name@version`.
    stack: Vec<(String, usize)>,
}

fn apply(
    name: &str,
    version: usize,
    load: &mut dyn FnMut(&str, usize) -> Option<String>,
    odf: &mut Odf,
    w: &mut Walk,
) -> Result<(), OdfError> {
    let file = with_odf_ext(name);
    let key = file.to_ascii_lowercase();
    let text = load(&file, version).ok_or_else(|| OdfError::IncludeNotFound(name.to_owned()))?;
    let raw = parse(&text);
    let file_arc: std::sync::Arc<str> = file.as_str().into();
    w.stack.push((key, version));
    // Prefix selection scans each file before its includes. Keep all candidates,
    // including shadowed duplicates, while retaining the exact baseline maps.
    if odf.policy == LookupPolicy::PrefixFirst {
        odf.candidates.extend(raw.entries.iter().map(|entry| Candidate {
            key: entry.key.to_ascii_lowercase(), value: entry.value.clone(), rows: entry.rows.join("\n"),
            source: KeySource { file: std::sync::Arc::clone(&file_arc), version, line: entry.line },
        }));
    }
    if odf.policy == LookupPolicy::FirstDefinition {
        for entry in &raw.entries {
            if odf.raw(&entry.key).is_none() {
                odf.set(&entry.key, &entry.value, &entry.rows, KeySource {
                    file: std::sync::Arc::clone(&file_arc), version, line: entry.line,
                });
            }
        }
    }
    for inc in &raw.includes {
        let inc_key = with_odf_ext(inc).to_ascii_lowercase();
        if inc_key == w.root {
            // The root's own name: its next version down, if there is one.
            let next = w.version + 1;
            if load(&with_odf_ext(inc), next).is_none() {
                odf.cut.push(inc.clone());
                continue;
            }
            w.version = next;
            apply(inc, next, load, odf, w)?;
        } else if w.stack.iter().any(|(k, _)| *k == inc_key) {
            let mut chain: Vec<String> = w.stack.iter().map(|(k, _)| k.clone()).collect();
            chain.push(inc_key);
            return Err(OdfError::IncludeCycle(chain.join(" -> ")));
        } else {
            apply(inc, 0, load, odf, w)?;
        }
    }
    w.stack.pop();
    if odf.policy == LookupPolicy::FirstDefinition {
        return Ok(());
    }
    let mut seen_in_file = std::collections::HashSet::new();
    for e in &raw.entries {
        if odf.policy == LookupPolicy::ExactFirst && !seen_in_file.insert(e.key.to_ascii_lowercase()) {
            continue;
        }
        odf.set(&e.key, &e.value, &e.rows, KeySource { file: std::sync::Arc::clone(&file_arc), version, line: e.line });
    }
    Ok(())
}

fn with_odf_ext(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".odf") {
        name.to_owned()
    } else {
        format!("{name}.odf")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries_comments_and_includes() {
        let raw = parse(
            "// header\n#include \"base.odf\"\nclassLabel = \"starship\" // trailing\n\
             tooltip = \"Uses // inside\"\n\nmaxHealth=1200\n",
        );
        assert_eq!(raw.includes, ["base.odf"]);
        assert_eq!(raw.entries.len(), 3);
        assert_eq!(raw.entries[1].value, "\"Uses // inside\"");
        assert_eq!(raw.entries[2].line, 6);
    }

    #[test]
    fn table_rows_stay_with_their_assignment() {
        let text = "hitChance = 0.9f // base\n\"fbattle.odf\" 0.5 // slow\n\n\"fscout.odf\"\t0.25\nrange = 600\n\"stray.odf\" 1\n";
        let raw = parse(text);
        assert_eq!(raw.entries.len(), 2);
        assert_eq!(raw.entries[0].value, "0.9f");
        assert_eq!(raw.entries[0].rows, ["\"fbattle.odf\" 0.5", "\"fscout.odf\"\t0.25"]);
        assert_eq!(raw.entries[1].rows, ["\"stray.odf\" 1"]);
        let odf = resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        assert_eq!(odf.f32("hitChance"), Some(0.9));
        assert_eq!(odf.rows("HITCHANCE").collect::<Vec<_>>(), ["\"fbattle.odf\" 0.5", "\"fscout.odf\"\t0.25"]);
        assert!(odf.has_rows("hitChance") && !odf.has_rows("range2") && odf.rows("absent").next().is_none());
        // A row before any assignment, and a name list, are not table rows.
        assert!(parse("\"a.odf\" 1\nx = 2\n").entries[0].rows.is_empty());
        assert!(parse("names = \"A\"\n\"B\" \"C\"\n").entries[0].rows.is_empty());
    }

    #[test]
    fn a_later_assignment_replaces_the_rows_too() {
        let base = "damageBase = 10\n\"a.odf\" 2\n";
        let odf = resolve("w", &mut |n| Some(if n.eq_ignore_ascii_case("base.odf") { base.to_owned() } else { "#include \"base.odf\"\ndamageBase = 20\n".to_owned() })).unwrap();
        assert_eq!(odf.f32("damageBase"), Some(20.0));
        assert!(!odf.has_rows("damageBase"));
        let odf = resolve("w", &mut |n| Some(if n.eq_ignore_ascii_case("base.odf") { base.to_owned() } else { "#include \"base.odf\"\n".to_owned() })).unwrap();
        assert_eq!(odf.rows("damageBase").collect::<Vec<_>>(), ["\"a.odf\" 2"]);
    }

    #[test]
    fn quoted_lists_continue_across_blank_and_comment_rows() {
        let raw = parse(
            "possibleCraftNames = \"USS A\" \"USS B\" // inline\n\
             // between rows\n\n\
             \"USS C\" \"A=B // C\" \"https://fleet.example/ship\" // trailing\n\
             maxHealth = 12\n",
        );
        assert_eq!(raw.entries.len(), 2);
        assert_eq!(raw.entries[0].line, 1);
        assert_eq!(raw.entries[0].value, "\"USS A\" \"USS B\" \"USS C\" \"A=B // C\" \"https://fleet.example/ship\"");
        assert_eq!(raw.entries[1].value, "12");

        let empty_first = parse("possibleCraftNames =\n\"USS A\" \"USS B\"\n\"USS C\"\n");
        assert_eq!(empty_first.entries[0].value, "\"USS A\" \"USS B\" \"USS C\"");
    }

    #[test]
    fn continuation_stops_at_content_boundaries_and_new_assignments() {
        let raw = parse(
            "names = \"first\"\n\
             stray content\n\"not added\"\n\
             #include \"parent.odf\"\n\"not added either\"\n\
             names =\n\
             [section]\n\"still not added\"\n\
             names = \"last\"\n\"A=B\"\n",
        );
        assert_eq!(raw.includes, ["parent.odf"]);
        assert_eq!(raw.entries.iter().map(|entry| entry.value.as_str()).collect::<Vec<_>>(), ["\"first\"", "", "\"last\" \"A=B\""]);
        assert_eq!(raw.entries.iter().map(|entry| entry.line).collect::<Vec<_>>(), [1, 6, 9]);
        let duplicates = raw.duplicates();
        assert_eq!(duplicates.len(), 2);
        assert_eq!(duplicates[1].replacement.line, 9);
    }

    #[test]
    fn quoted_list_includes_and_layered_override_keep_precedence() {
        let mut load = |name: &str, version: usize| match (name, version) {
            ("ship.odf", 0) => Some("#include \"ship.odf\"\npossibleCraftNames = \"Mod Ship\"\n".to_owned()),
            ("ship.odf", 1) => Some("#include \"shared.odf\"\npossibleCraftNames =\n\"Parent Ship\"\n".to_owned()),
            ("shared.odf", 0) => Some("possibleCraftNames = \"Shared Ship\"\n".to_owned()),
            _ => None,
        };
        let odf = resolve_layered("ship", &mut load).unwrap();
        assert_eq!(odf.raw("possibleCraftNames"), Some("\"Mod Ship\""));

        let mut load = |name: &str| match name {
            "child.odf" => Some("#include \"parent.odf\"\n".to_owned()),
            "parent.odf" => Some("possibleCraftNames =\n\"Parent Ship\"\n".to_owned()),
            _ => None,
        };
        assert_eq!(resolve("child", &mut load).unwrap().raw("possibleCraftNames"), Some("\"Parent Ship\""));

        let raw = parse("possibleCraftNames = \"Old\"\npossibleCraftNames =\n");
        assert_eq!(raw.entries[1].value, "");
        let mut load = |_: &str| Some("possibleCraftNames = \"Old\"\npossibleCraftNames =\n".to_owned());
        assert_eq!(resolve("ship", &mut load).unwrap().raw("possibleCraftNames"), Some(""));
    }

    #[test]
    fn resolves_includes_with_override() {
        let files: HashMap<&str, &str> = HashMap::from([
            ("base.odf", "classLabel = \"starship\"\nmaxHealth = 500\nspeed = 1.5f\n"),
            ("ship.odf", "#include \"base\"\nMAXHEALTH = 900\nbuildList = \"a b c\"\n"),
        ]);
        let mut load = |n: &str| files.get(n.to_ascii_lowercase().as_str()).map(|s| s.to_string());
        let odf = resolve("ship", &mut load).unwrap();
        assert_eq!(odf.class_label(), Some("starship"));
        assert_eq!(odf.i64("maxHealth"), Some(900));
        assert_eq!(odf.f32("speed"), Some(1.5));
        assert_eq!(odf.list("buildList"), ["a", "b", "c"]);
        let phys = resolve("p", &mut |_| Some("forwardAccel = 1;\nturnOmega = .5f;\nmaxCount = 3;\n".into())).unwrap();
        assert_eq!(phys.f32("forwardAccel"), Some(1.0));
        assert_eq!(phys.f32("turnOmega"), Some(0.5));
        assert_eq!(phys.i64("maxCount"), Some(3));
    }

    #[test]
    fn detects_include_cycle() {
        // a -> b -> c -> b: a loop not through the root's own name.
        let next = |n: &str| match n {
            "a.odf" => "b",
            "b.odf" => "c",
            _ => "b",
        };
        let mut load = |n: &str| Some(format!("#include \"{}\"\n", next(n)));
        let err = resolve("a", &mut load).unwrap_err();
        assert_eq!(err, OdfError::IncludeCycle("a.odf -> b.odf -> c.odf -> b.odf".into()));
    }

    #[test]
    fn self_include_without_lower_version_is_cut() {
        // Stock: one version only. The game skips the include; so do we.
        let mut load = |_: &str| Some("#include \"a.odf\"\nmaxHealth = 5\n".to_string());
        let odf = resolve("a", &mut load).unwrap();
        assert_eq!(odf.i64("maxHealth"), Some(5));
        assert_eq!(odf.cut, ["a.odf"]);
    }

    /// Layered fixture loader: `fixtures/odf/<layer>/<name>`, top layer first.
    fn fixture_loader(layers: &'static [&'static str]) -> impl FnMut(&str, usize) -> Option<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/odf");
        move |name, version| {
            layers
                .iter()
                .filter_map(|l| std::fs::read_to_string(root.join(l).join(name.to_ascii_lowercase())).ok())
                .nth(version)
        }
    }

    #[test]
    fn self_include_takes_next_layer_down() {
        let mut load = fixture_loader(&["mod", "parent", "base"]);
        let odf = resolve_layered("fcruiser", &mut load).unwrap();
        // mod overrides, parent's change kept, base fills the rest.
        assert_eq!(odf.i64("maxHealth"), Some(1500));
        assert_eq!(odf.f32("maxSpeed"), Some(4.0));
        assert_eq!(odf.class_label(), Some("craft"));
        assert_eq!(odf.str("unitName"), Some("Cruiser (mod)"));
        // base's own include of a shared file still applies.
        assert_eq!(odf.str("race"), Some("federation"));
        assert!(odf.cut.is_empty(), "{:?}", odf.cut);
    }

    #[test]
    fn self_include_through_another_file_takes_next_version() {
        // mod/fdestroy.odf includes fdestroy_tweak.odf, which includes fdestroy.odf:
        // that reaches the next version down too (a2fmt counts any include of the root).
        let mut load = fixture_loader(&["mod", "parent", "base"]);
        let odf = resolve_layered("fdestroy", &mut load).unwrap();
        assert_eq!(odf.i64("maxHealth"), Some(800));
        assert_eq!(odf.f32("shotDelay"), Some(0.5));
        assert_eq!(odf.class_label(), Some("craft"));
    }

    #[test]
    fn true_cycle_in_layers_is_still_an_error() {
        let mut load = fixture_loader(&["cycle"]);
        assert!(matches!(resolve_layered("loop_a", &mut load), Err(OdfError::IncludeCycle(_))));
    }

    #[test]
    fn layered_self_include_runs_out_of_versions() {
        // Only two layers hold fcruiser.odf here; parent's self-include is cut.
        let mut load = fixture_loader(&["mod", "parent"]);
        let odf = resolve_layered("fcruiser", &mut load).unwrap();
        assert_eq!(odf.i64("maxHealth"), Some(1500));
        assert_eq!(odf.class_label(), None);
        assert_eq!(odf.cut, ["fcruiser.odf"]);
    }

    /// #1728, #1783: the classic engines' getters. Strings need a quote pair (a value without
    /// one counts as absent; text outside the pair is ignored); numbers are the leading number
    /// of the raw text (a word or a quoted number reads as zero, trailing text is ignored).
    /// Armada I passes over a matching line without quotes. Invented values.
    #[test]
    fn classic_value_rules_read_quotes_and_leading_numbers() {
        let text = "wpn = Foo\ntip = Foo\"\ntex = x \"y\" z\nrate = fast\nr2 = 40abc\nr3 = \"40\"\nr4 = -1.5e2;\nr5 = .5f\n";
        let lenient = resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        let classic = lenient.clone().with_value_rules(ValueRules::Classic);
        assert_eq!((classic.quoted("wpn"), classic.quoted("tip"), classic.quoted("tex")), (None, None, Some("y")));
        assert_eq!(lenient.quoted("wpn"), Some("Foo"));
        let n = |key| classic.number(key);
        assert_eq!([n("rate"), n("r2"), n("r3"), n("r4"), n("r5")], [Some(0.0), Some(40.0), Some(0.0), Some(-150.0), Some(0.5)]);
        assert_eq!((n("absent"), lenient.number("rate"), lenient.number("r3")), (None, None, Some(40.0)));
        assert_eq!(leading_number("  1 0.5 0"), Some(("1", 3)));
        assert_eq!(leading_number("."), None);
        let a1 = resolve_layered_with_policy("w", LookupPolicy::PrefixFirst, &mut |_, v| (v == 0).then(|| "nameA = plain\nnameB = \"quoted\"\n".to_owned()))
            .unwrap().with_value_rules(ValueRules::Classic);
        assert_eq!(a1.quoted("name"), Some("quoted"));
    }

    #[test]
    fn strings_without_a_closing_quote_are_listed_with_their_file_and_line() {
        let base = "tint = \"open\nname = \"closed\"\nsize = 4\nsound = \"a\"b\"\nlast = open\"\n";
        let odf = resolve("ship", &mut |name| Some(if name.starts_with("ship") { "#include \"base.odf\"\nname = \"cut\n" } else { base }.to_owned())).unwrap();
        let mut found: Vec<_> = odf.unclosed_strings().into_iter().map(|(key, _, at)| (key, &*at.file, at.line)).collect();
        found.sort();
        assert_eq!(found, [("last", "base.odf", 5), ("name", "ship.odf", 2), ("tint", "base.odf", 1)]);
        // Armada I's lookup takes the first line that starts with the key: each line is listed under its own key.
        let a1 = resolve_layered_with_policy("ship", LookupPolicy::PrefixFirst, &mut |_, v| (v == 0).then(|| "nameLong = \"open\nname = \"cut\n".to_owned())).unwrap();
        let found: Vec<_> = a1.unclosed_strings().into_iter().map(|(key, _, at)| (key.to_ascii_lowercase(), at.line)).collect();
        assert_eq!(found, [("namelong".to_owned(), 1), ("name".to_owned(), 2)]);
    }

    #[test]
    fn a_flag_accepts_the_trailing_semicolon_numbers_already_accept() {
        let odf = resolve("r", &mut |_| Some("a = 1;\nb = 0;\nc = 1 ;\nd = true;\ne = 1\nf = ;\ng = 1;;\nh = x;\n".to_owned())).unwrap();
        assert_eq!(odf.bool("a"), Some(true));
        assert_eq!(odf.bool("b"), Some(false));
        assert_eq!(odf.bool("c"), Some(true));
        assert_eq!(odf.bool("d"), Some(true));
        assert_eq!(odf.bool("e"), Some(true));
        assert_eq!(odf.bool("f"), None, "a bare semicolon is no flag");
        assert_eq!(odf.bool("g"), Some(true));
        assert_eq!(odf.bool("h"), None, "a word with a semicolon is still no flag");
        // Matches the number readers on the same text.
        assert_eq!(odf.i64("a"), Some(1));
    }

    #[test]
    fn a_case_variant_duplicate_with_semicolons_follows_the_lookup_policy() {
        // The KA2 race file pattern: the same key twice, case differing, each with a `;`.
        let text = "canTrade = 0;\ncantrade = 1;\n";
        let last = resolve_layered_with_policy("r", LookupPolicy::Exact, &mut |_, v| (v == 0).then(|| text.to_owned())).unwrap();
        assert_eq!(last.bool("cantrade"), Some(true), "last assignment wins");
        let first = resolve_layered_with_policy("r", LookupPolicy::ExactFirst, &mut |_, v| (v == 0).then(|| text.to_owned())).unwrap();
        assert_eq!(first.bool("CANTRADE"), Some(false), "first assignment wins");
    }
}
