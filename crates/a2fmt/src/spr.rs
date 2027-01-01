//! Sprite tables: the text files in `Sprites/` (`*.spr`).
//!
//! A table defines sprites (a rectangle of a texture), and around them:
//! `@sprite_node`s (the look of a SOD sprite node or of a particle: a sprite, an
//! animation, a size and a colour), `@animation`s (keyframed colour, visibility or
//! texture-offset tracks, also the texture flipbooks SOD meshes bind to), and
//! `@emitter`s (particle emitter templates). Directives such as `@reference=` and
//! `@tmaterial=` set state that applies to every sprite line after them.
//!
//! `sprites.spr` is the root of the 3D tables and `@include`s the rest; the GUI tables
//! and the fonts are loaded on their own. [`SpriteTable::load`] follows includes
//! through a caller-supplied closure; [`SpriteTable::parse`] reads one file alone.
//!
//! The parser is lenient, as the engine's is: a line it cannot read is recorded in
//! [`SpriteTable::warnings`] and skipped, never fatal.
//!
//! How the engines of Armada I and II read a table (read from the executables, static; the Fleet Operations family
//! runs Armada II's reader), and what this parser follows:
//!
//! - A comment is a line whose first character after blanks is `#`. A `#` later in a line starts none.
//! - Words end at a blank or at `=` ([`words`]).
//! - A directive is known by its first letters, whatever follows them (`@tmaterialX` is `@tmaterial`).
//! - Every `@include`d file starts with settings of its own (no reference size, no material, no key colour) and hands
//!   none back to the file that included it.
//! - A name is bound where the line that uses it stands: a sprite's `@anim`, a `@sprite_node`'s sprite and animation
//!   and an emitter's sprite node take the newest definition above them, and a later definition of the same name
//!   does not change what an earlier line took. A sprite or sprite node that follows only further down is not
//!   found. A lookup by name after loading finds the newest definition.
//! - An `@animation` with fewer than two keys does not exist, and neither does an emitter without a sprite node.
//! - The lines of an `@animation` or `@emitter` block are read by the same words and the same comment rule; a
//!   blank line inside a block counts as a line (`SpriteTable::animation_block`, `SpriteTable::emitter_block`).
//!
//! Kept on purpose where the engines differ (docs/DIFFERENCES.md): a file without the `sprite_table` header line is
//! read, line ends of one character are read, a group in parentheses may hold blanks, a line the engines would
//! take for a sprite of an odd name is passed over with a warning, a block that runs into the end of the file
//! ends there, and an animation is also found when it stands below the line that names it.

use alloc::string::String;
use alloc::vec::Vec;

use crate::text::{lines, parse_f32, parse_i32, parse_tuple};

/// Colour-key transparency for the sprites after it (`@skip=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// No `@skip` seen yet.
    Unset,
    /// `@skip=off`.
    Off,
    /// `@skip=(r,g,b)`: texels of this colour are transparent.
    Colour([u8; 3]),
}

/// One sprite: a rectangle of a texture.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub name: String,
    /// Texture name, no extension.
    pub texture: String,
    /// `u v w h` in texels of `reference`, not of the texture: a bigger texture
    /// keeps the same rectangle. Divide by `reference` for 0..1 coordinates.
    pub rect: [f32; 4],
    /// The texel space of `rect` (`@reference=`, `@referenceWidth=`,
    /// `@referenceHeight=`). `None` where the file has not set it.
    pub reference: [Option<f32>; 2],
    /// `@tmaterial=` in force: `interface`, `additive`, `default`, `font`,
    /// `alphathreshold`, `add_nomipf`, or empty when unset. Lower case.
    pub material: String,
    pub skip: Skip,
    /// `@anim=<id>` flags (up to two: a U and a V track).
    pub anims: Vec<String>,
    /// `@origin=(x,y)`: the hotspot, in texels.
    pub origin: Option<[f32; 2]>,
    pub cursor: bool,
    pub chromakey: bool,
    pub snap_to_pixel: bool,
    pub tile_u: bool,
    /// Any other `@flag` on the line, as written.
    pub other_flags: Vec<String>,
}

impl Sprite {
    /// `rect` as 0..1 texture coordinates, when the reference size is known.
    pub fn uv_rect(&self) -> Option<[f32; 4]> {
        let (rw, rh) = (self.reference[0]?, self.reference[1]?);
        if rw <= 0.0 || rh <= 0.0 {
            return None;
        }
        Some([self.rect[0] / rw, self.rect[1] / rh, self.rect[2] / rw, self.rect[3] / rh])
    }
}

/// `@sprite_node <id> <sprite> <animation|const> (w,h) (r,g,b) [billboard]`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpriteNodeDef {
    pub id: String,
    pub sprite: String,
    /// `None` for `const`.
    pub animation: Option<String>,
    /// For a billboard a half extent (the quad is 2w by 2h); for an oriented quad the
    /// full extent in the node's XY plane.
    pub size: [f32; 2],
    pub colour: [f32; 3],
    /// The word after the colour is `billboard`, in any case; otherwise the quad is oriented.
    pub billboard: bool,
}

/// What an animation drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// Visibility; keys are integers (`0.8` reads as off).
    Draw,
    Colour,
    /// The texture offset (both axes); keys are texels of the current reference.
    Offset,
    UOffset,
    VOffset,
    /// A sprite's UV width (the `@tile_u` sprites).
    Width,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Step,
    Linear,
    /// Linear, wrapping from the last key back to the first.
    TiledLinear,
}

/// `@auto=` key generation for flipbooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Auto {
    Square,
    Row,
    Column,
    Scalar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyValue {
    Bool(bool),
    Colour([f32; 3]),
    /// Texels of the animation's reference size.
    Offset([f32; 2]),
    Scalar(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// Absolute time in seconds (a `+t` time is already added to the previous key's).
    /// `None` when the animation's length is 0 (then the keys carry no times).
    pub time: Option<f32>,
    pub value: KeyValue,
}

/// `@animation <id>`, its `<field> <nKeys> <length> <interp>` line, optional
/// `@auto=`, `@origin`, `@size`, and `@keyframes` with its rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub id: String,
    pub field: Field,
    /// The declared key count.
    pub key_count: u32,
    /// Seconds.
    pub length: f32,
    pub interp: Interp,
    pub auto: Option<Auto>,
    /// `@origin` for `@auto`, in 0..1 texture units.
    pub auto_origin: [f32; 2],
    /// `@size` for `@auto`, in 0..1 texture units, when given.
    pub auto_size: Option<[f32; 2]>,
    /// False when the `@keyframes` line is missing: the engine then leaves the
    /// animation with no keys, so it never animates (stock has two such).
    pub has_keyframes_line: bool,
    /// Explicit keys as written (empty for `@auto`).
    pub keys: Vec<Key>,
    /// The reference size in force where the animation was defined (offset keys are
    /// texels of it).
    pub reference: [Option<f32>; 2],
}

impl Animation {
    /// Offsets in 0..1 texture units for an `@auto` animation, as the engine
    /// generates them. `square` uses a grid of floor(sqrt(n)) and ignores the origin's
    /// y (keys past the grid stay at zero); `scalar` scrolls one axis (in `[0]`) and has
    /// one extra key for `tiled_linear`.
    pub fn auto_offsets(&self) -> Vec<[f32; 2]> {
        let Some(auto) = self.auto else { return Vec::new() };
        let n = self.key_count as usize;
        let o = self.auto_origin;
        let mut out = alloc::vec![[0.0f32; 2]; n];
        match auto {
            Auto::Square => {
                let g = (libm::floorf(libm::sqrtf(n as f32)) as usize).max(1);
                let s = self.auto_size.unwrap_or([1.0 / g as f32; 2]);
                for r in 0..g {
                    for c in 0..g {
                        let k = r * g + c;
                        if k < n {
                            out[k] = [o[0] + c as f32 * s[0], r as f32 * s[1]];
                        }
                    }
                }
            }
            Auto::Row => {
                let s = self.auto_size.unwrap_or([1.0 / n.max(1) as f32; 2]);
                for (i, v) in out.iter_mut().enumerate() {
                    *v = [o[0] + i as f32 * s[0], o[1]];
                }
            }
            Auto::Column => {
                let s = self.auto_size.unwrap_or([1.0 / n.max(1) as f32; 2]);
                for (i, v) in out.iter_mut().enumerate() {
                    *v = [o[0], o[1] + i as f32 * s[1]];
                }
            }
            Auto::Scalar => {
                let s = self.auto_size.unwrap_or([1.0 / n.max(1) as f32; 2]);
                let m = if self.interp == Interp::TiledLinear { n + 1 } else { n };
                out = (0..m).map(|i| [o[0] - i as f32 * s[0], 0.0]).collect();
            }
        }
        out
    }

    /// Whether the engine discards the explicit key times and plays the keys evenly
    /// spaced over `length`. Its test is one-sided: times are dropped when every gap
    /// is shorter than `length / n + 1e-5`, so authored gaps that are *shorter* than
    /// even (the double-flash strobes) are flattened too. This is the stock look of
    /// every running light.
    ///
    /// Only visibility and colour keys keep a time at all: the engines read the time column of the other fields and
    /// store nothing, so offsets and widths always play evenly (read from the executables, static).
    pub fn plays_evenly(&self) -> bool {
        let n = self.keys.len();
        if !matches!(self.field, Field::Draw | Field::Colour) {
            return true;
        }
        if n < 2 || self.keys.iter().any(|k| k.time.is_none()) {
            return true;
        }
        let even = self.length / n as f32;
        self.keys
            .windows(2)
            .all(|w| (w[1].time.unwrap_or(0.0) - w[0].time.unwrap_or(0.0)) < even + 1e-5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmitterType {
    Spray,
    Cloud,
    Beam,
}

/// `@emitter <id>` ... `@end_emitter`. Every number defaults to 0.
#[derive(Clone, Debug, PartialEq)]
pub struct EmitterDef {
    pub id: String,
    pub emitter_type: EmitterType,
    /// A `@sprite_node` id, one that stands above the emitter's `sprite` line. The engines make no emitter without
    /// one, and the table holds none.
    pub sprite: Option<String>,
    /// Stored by the engine, never used.
    pub pixel: [f32; 3],
    pub velocity: f32,
    pub expansion_rate: f32,
    pub lifespan: f32,
    pub firing_period: f32,
    /// Degrees.
    pub spread_angle: f32,
    pub particle_count: i32,
    pub cloud_radius: f32,
    /// Keys the engine does not know, as written.
    pub unknown: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// The file it came from, as named to the loader (empty for [`SpriteTable::parse`]).
    pub file: String,
    /// 1-based.
    pub line: usize,
    pub message: &'static str,
}

/// Directive state that applies to the sprite lines after it.
#[derive(Clone, Debug)]
struct State {
    reference: [Option<f32>; 2],
    material: String,
    skip: Skip,
    /// Lower-cased names of the files being read, root first: an `@include` of one of
    /// them is a loop and is skipped.
    stack: Vec<String>,
    /// Files still allowed to be opened by `@include` in this load.
    includes_left: u32,
}

/// Most files one [`SpriteTable::load`] opens through `@include`. Stock needs a few
/// dozen; the cap stops a file tree that includes the same files over and over from
/// costing exponential time.
const MAX_INCLUDES: u32 = 512;

/// Most keys an `@animation` may declare. Stock uses a handful (a 4x4 flipbook is 16);
/// without a cap a typo'd count makes `auto_offsets` allocate gigabytes.
pub const MAX_KEYS: u32 = 4096;

impl Default for State {
    fn default() -> Self {
        State {
            reference: [None, None],
            material: String::new(),
            skip: Skip::Unset,
            stack: Vec::new(),
            includes_left: MAX_INCLUDES,
        }
    }
}

/// The words of a line as the engines read them (Armada I and II, read from the executables, static): blanks are
/// passed over, a word runs to the next blank or `=`, and that one character is passed over with it. So `@anim=x`,
/// `@anim= x` and `@anim x` are the same two words, while a blank before the equals sign leaves an empty word between
/// them: `@tmaterial = x` names no material. STA64's own allowance: a group in parentheses is one word and blanks
/// inside it are dropped.
pub fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return out;
        }
        let mut word = String::new();
        let mut depth = 0u32;
        // The separator that ends the word is taken with it.
        for c in chars.by_ref() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                c if depth == 0 && (c.is_whitespace() || c == '=') => break,
                c if c.is_whitespace() => continue,
                _ => {}
            }
            word.push(c);
        }
        out.push(word);
    }
}

/// The reference size a sprite or animation line gets: where a file has set one axis only, the other is the
/// engines' default of 256 (read from the executables, static). With neither set the caller decides.
fn reference_in_force(reference: [Option<f32>; 2]) -> [Option<f32>; 2] {
    match reference {
        [None, None] => reference,
        [w, h] => [w.or(Some(DEFAULT_REFERENCE)), h.or(Some(DEFAULT_REFERENCE))],
    }
}

/// The reference size of a table that sets none, in every engine (read from the executables, static).
pub const DEFAULT_REFERENCE: f32 = 256.0;

/// The name under which an older definition stays reachable for the lines that took it, once a newer one has its
/// name. No table can spell it.
fn kept_name(name: &str, index: usize) -> String {
    alloc::format!("{name}\u{1}{index}")
}

/// The name a line keeps for a sprite or sprite node that does not stand above it: no lookup finds anything by it,
/// also when a definition follows further down.
fn unbound_name(name: &str) -> String {
    alloc::format!("{name}\u{1}")
}

/// A name as the table wrote it, without the mark [`SpriteTable`] puts on a name it bound to an older definition or
/// to none. For messages.
pub fn written_name(name: &str) -> &str {
    name.split('\u{1}').next().unwrap_or(name)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpriteTable {
    pub sprites: Vec<Sprite>,
    pub sprite_nodes: Vec<SpriteNodeDef>,
    pub animations: Vec<Animation>,
    pub emitters: Vec<EmitterDef>,
    /// `@include`d names, in the order met (as written).
    pub includes: Vec<String>,
    /// Files an include named that the loader could not supply.
    pub missing_includes: Vec<String>,
    pub warnings: Vec<Warning>,
}

impl SpriteTable {
    /// One file, includes not followed (they are listed in `includes`).
    pub fn parse(data: &[u8]) -> SpriteTable {
        let mut t = SpriteTable::default();
        let mut st = State::default();
        let mut none = |_: &str| None;
        t.parse_into(data, "", &mut st, &mut none, 0);
        t
    }

    /// A file and everything it includes, depth first in place; each included file has
    /// directive state of its own. `fetch` returns a file's bytes by
    /// the name written after `@include` (look it up case-insensitively).
    pub fn load<F>(root: &str, mut fetch: F) -> SpriteTable
    where
        F: FnMut(&str) -> Option<Vec<u8>>,
    {
        let mut t = SpriteTable::default();
        let mut st = State::default();
        match fetch(root) {
            Some(d) => {
                st.stack.push(root.to_ascii_lowercase());
                t.parse_into(&d, root, &mut st, &mut fetch, 0)
            }
            None => t.missing_includes.push(String::from(root)),
        }
        t
    }

    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        // A later definition of the same name replaces the earlier.
        self.sprites.iter().rev().find(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn sprite_node(&self, id: &str) -> Option<&SpriteNodeDef> {
        // Stock Armada II registers a node at the front and searches forward
        // (static). The parser appends, so search newest first.
        self.sprite_nodes.iter().rev().find(|s| s.id.eq_ignore_ascii_case(id))
    }

    pub fn animation(&self, id: &str) -> Option<&Animation> {
        self.animations.iter().rev().find(|s| s.id.eq_ignore_ascii_case(id))
    }

    pub fn emitter(&self, id: &str) -> Option<&EmitterDef> {
        self.emitters.iter().rev().find(|s| s.id.eq_ignore_ascii_case(id))
    }

    fn warn(&mut self, file: &str, line: usize, message: &'static str) {
        self.warnings.push(Warning { file: String::from(file), line, message });
    }

    fn parse_into(
        &mut self,
        data: &[u8],
        file: &str,
        st: &mut State,
        fetch: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        depth: u32,
    ) {
        let all = lines(data);
        let mut i = 0;
        while i < all.len() {
            let lno = i + 1;
            let line = all[i].trim();
            i += 1;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let toks = words(line);
            let lower = toks[0].to_ascii_lowercase();
            if lower == "sprite_table" {
                continue;
            }
            if lower.starts_with("@include") {
                // The file name is the second word between blanks; an equals sign splits nothing here.
                let Some(name) = line.split_whitespace().nth(1).map(String::from) else {
                    self.warn(file, lno, "@include without a name");
                    continue;
                };
                self.includes.push(name.clone());
                if depth >= 16 {
                    self.warn(file, lno, "@include nested too deep");
                    continue;
                }
                let lower = name.to_ascii_lowercase();
                if st.stack.contains(&lower) {
                    self.warn(file, lno, "@include loops back to a file being read");
                    continue;
                }
                if st.includes_left == 0 {
                    self.warn(file, lno, "too many @includes (limit reached)");
                    continue;
                }
                st.includes_left -= 1;
                match fetch(&name) {
                    Some(d) => {
                        // The engines read an included file with a reader of its own: it starts from
                        // the defaults and what it sets ends with it.
                        let outer = (st.reference, core::mem::take(&mut st.material), st.skip);
                        st.reference = [None, None];
                        st.skip = Skip::Unset;
                        st.stack.push(lower);
                        self.parse_into(&d, &name, st, fetch, depth + 1);
                        st.stack.pop();
                        (st.reference, st.material, st.skip) = outer;
                    }
                    None => self.missing_includes.push(name),
                }
            } else if lower.starts_with("@animation") {
                i = self.animation_block(&all, i, &toks, file, lno, st);
            } else if lower.starts_with("@sprite_node") {
                self.sprite_node_line(&toks, file, lno);
            } else if lower.starts_with("@emitter") {
                i = self.emitter_block(&all, i, &toks, file, lno);
            } else if lower.starts_with("@reference") {
                // Whole numbers: `64.9` is 64.
                match toks.get(1).and_then(|v| parse_i32(v)).filter(|v| *v > 0) {
                    Some(v) => {
                        let v = Some(v as f32);
                        if !lower.starts_with("@referenceheight") {
                            st.reference[0] = v;
                        }
                        if !lower.starts_with("@referencewidth") {
                            st.reference[1] = v;
                        }
                    }
                    None => self.warn(file, lno, "unreadable reference size"),
                }
            } else if lower.starts_with("@tmate") {
                // The engines compare six letters only. No word after it is an empty name, and so is a word that
                // follows a lone equals sign.
                st.material = toks.get(1).map(|v| v.to_ascii_lowercase()).unwrap_or_default();
            } else if lower.starts_with("@skip") {
                // `off` has to follow the word and its one separator at once.
                let rest = line.get(toks[0].len() + 1..).unwrap_or("");
                if rest.get(..3).is_some_and(|r| r.eq_ignore_ascii_case("off")) {
                    st.skip = Skip::Off;
                } else {
                    match toks.get(1).and_then(|v| parse_tuple::<3>(v)) {
                        Some(c) => st.skip = Skip::Colour(c.map(|x| x.clamp(0.0, 255.0) as u8)),
                        None => self.warn(file, lno, "unreadable @skip"),
                    }
                }
            } else if lower.starts_with('@') {
                // The engines read any other line as a sprite line, which gives a sprite nothing can name.
                if !matches!(lower.as_str(), "@define" | "@todo") {
                    self.warn(file, lno, "unknown directive");
                }
            } else {
                self.sprite_line(&toks, file, lno, st);
            }
        }
    }

    fn sprite_line(&mut self, toks: &[String], file: &str, lno: usize, st: &State) {
        if toks.len() < 6 {
            self.warn(file, lno, "sprite line with fewer than six fields");
            return;
        }
        let mut rect = [0.0f32; 4];
        for k in 0..4 {
            // Whole numbers, as the engines read them: `12.7` is 12.
            match parse_i32(&toks[2 + k]) {
                Some(v) => rect[k] = v as f32,
                None => {
                    self.warn(file, lno, "sprite rectangle is not numeric");
                    return;
                }
            }
        }
        let mut s = Sprite {
            name: toks[0].clone(),
            texture: toks[1].clone(),
            rect,
            reference: reference_in_force(st.reference),
            material: st.material.clone(),
            skip: st.skip,
            anims: Vec::new(),
            origin: None,
            cursor: false,
            chromakey: false,
            snap_to_pixel: false,
            tile_u: false,
            other_flags: Vec::new(),
        };
        // Everything after the rectangle is read as options, to the end of the line.
        let mut k = 6;
        while k < toks.len() {
            let t = &toks[k];
            let l = t.to_ascii_lowercase();
            k += 1;
            if l.starts_with("@anim") {
                // The id is the next word.
                let id = toks.get(k).cloned().unwrap_or_default();
                k += 1;
                s.anims.push(self.animation_above(id));
            } else if l.starts_with("@origin") {
                s.origin = toks.get(k).and_then(|o| parse_tuple::<2>(o));
                k += 1;
                if s.origin.is_none() {
                    self.warn(file, lno, "unreadable @origin");
                }
            } else {
                match l.as_str() {
                    "@cursor" => s.cursor = true,
                    "@chromakey" => s.chromakey = true,
                    "@snap_to_pixel" => s.snap_to_pixel = true,
                    "@tile_u" => s.tile_u = true,
                    _ => s.other_flags.push(t.clone()),
                }
            }
        }
        // A sprite node above this line keeps the sprite it took.
        if let Some(old) = self.sprites.iter().rposition(|o| o.name.eq_ignore_ascii_case(&s.name)) {
            let kept = kept_name(&self.sprites[old].name, old);
            let mut used = false;
            for n in self.sprite_nodes.iter_mut().filter(|n| n.sprite.eq_ignore_ascii_case(&s.name)) {
                n.sprite = kept.clone();
                used = true;
            }
            if used {
                self.sprites[old].name = kept;
            }
        }
        self.sprites.push(s);
    }

    fn sprite_node_line(&mut self, toks: &[String], file: &str, lno: usize) {
        if toks.len() < 6 {
            self.warn(file, lno, "@sprite_node with fewer than five fields");
            return;
        }
        let size = parse_tuple::<2>(&toks[4]);
        let mut colour = parse_tuple::<3>(&toks[5]);
        if size.is_none() || colour.is_none() {
            self.warn(file, lno, "@sprite_node size or colour unreadable");
        }
        if colour.is_some_and(|c| c.iter().any(|v| !(0.0..=1.0).contains(v))) {
            // The engines warn and take white.
            self.warn(file, lno, "@sprite_node colour outside 0 to 1 (white)");
            colour = None;
        }
        // The sprite has to stand above this line.
        let sprite = match self.sprite(&toks[2]) {
            Some(s) => s.name.clone(),
            None => {
                self.warn(file, lno, "@sprite_node names a sprite that is not defined above it");
                unbound_name(&toks[2])
            }
        };
        let animation = (!toks[3].eq_ignore_ascii_case("const")).then(|| self.animation_above(toks[3].clone()));
        let id = toks[1].clone();
        // An emitter above this line keeps the sprite node it took.
        if let Some(old) = self.sprite_nodes.iter().rposition(|o| o.id.eq_ignore_ascii_case(&id)) {
            let kept = kept_name(&self.sprite_nodes[old].id, old);
            let mut used = false;
            for e in self.emitters.iter_mut().filter(|e| e.sprite.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(&id))) {
                e.sprite = Some(kept.clone());
                used = true;
            }
            if used {
                self.sprite_nodes[old].id = kept;
            }
        }
        self.sprite_nodes.push(SpriteNodeDef {
            id,
            sprite,
            animation,
            size: size.unwrap_or([5.0, 5.0]),
            colour: colour.unwrap_or([1.0, 1.0, 1.0]),
            billboard: toks.get(6).is_some_and(|t| t.eq_ignore_ascii_case("billboard")),
        });
    }

    /// The name a line keeps for an animation it uses: the newest definition above the line, in its spelling. Where
    /// none stands above, the name as written, so that a definition further down is found by it: the engines find
    /// none then (docs/DIFFERENCES.md).
    fn animation_above(&self, id: String) -> String {
        self.animation(&id).map_or(id, |a| a.id.clone())
    }

    /// Adds an animation. Sprites and sprite nodes above it that took an older animation of the same name keep it.
    fn push_animation(&mut self, anim: Animation) {
        if let Some(old) = self.animations.iter().rposition(|o| o.id.eq_ignore_ascii_case(&anim.id)) {
            let kept = kept_name(&self.animations[old].id, old);
            let mut used = false;
            for a in self.sprites.iter_mut().flat_map(|s| s.anims.iter_mut()).filter(|a| a.eq_ignore_ascii_case(&anim.id)) {
                *a = kept.clone();
                used = true;
            }
            for n in self.sprite_nodes.iter_mut().filter(|n| n.animation.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&anim.id))) {
                n.animation = Some(kept.clone());
                used = true;
            }
            if used {
                self.animations[old].id = kept;
            }
        }
        self.animations.push(anim);
    }

    /// Reads an `@animation` block starting after its header line; returns the index of the next line to read.
    ///
    /// As the engines read it (read from the executables, static): the line after the header is the definition, and
    /// a blank line counts as one. With fewer than two keys, or a field the engines do not know, the block ends
    /// there and its other lines are read as lines of the table. After the definition every line is passed over
    /// until one starts with `@keyframes`; `@auto`, `@origin` and `@size` on the way are taken. So a block that has
    /// no `@keyframes` line takes the keys of the next block that has one, and the animations between do not exist.
    /// Then, without `@auto`, exactly as many lines as the definition declares are keys, whatever they hold.
    fn animation_block(
        &mut self,
        all: &[String],
        mut i: usize,
        head: &[String],
        file: &str,
        lno: usize,
        st: &State,
    ) -> usize {
        let Some(id) = head.get(1) else {
            self.warn(file, lno, "@animation without an id");
            return i;
        };
        let Some(def) = block_line(all, &mut i) else {
            self.warn(file, lno, "@animation at end of file");
            return i;
        };
        let def = words(def);
        let word = |k: usize| def.get(k).map_or("", String::as_str);
        let mut key_count = parse_i32(word(1)).unwrap_or(0).max(0) as u32;
        if key_count < 2 {
            self.warn(file, lno, "@animation with fewer than two keys (the engine refuses it)");
            return i;
        }
        let field = match word(0).to_ascii_lowercase().as_str() {
            "draw" => Field::Draw,
            "colour" => Field::Colour,
            "offset" => Field::Offset,
            "u_offset" => Field::UOffset,
            "v_offset" => Field::VOffset,
            "width" => Field::Width,
            _ => {
                self.warn(file, lno, "@animation with an unknown field");
                return i;
            }
        };
        if key_count > MAX_KEYS {
            self.warn(file, lno, "@animation key count too large (clamped)");
            key_count = MAX_KEYS;
        }
        let length = parse_f32(word(2)).unwrap_or(0.0);
        let mut anim = Animation {
            id: id.clone(),
            field,
            key_count,
            length,
            interp: Interp::Step,
            auto: None,
            auto_origin: [0.0, 0.0],
            auto_size: None,
            has_keyframes_line: false,
            keys: Vec::new(),
            reference: reference_in_force(st.reference),
        };
        anim.interp = match word(3).to_ascii_lowercase().as_str() {
            "step" => Interp::Step,
            "linear" => Interp::Linear,
            "tiled_linear" => Interp::TiledLinear,
            _ => {
                // The engines stop reading the block here. What their animation without keys plays was not read:
                // here it exists and never animates.
                self.warn(file, lno, "@animation with an unknown interpolation (it never animates)");
                self.push_animation(anim);
                return i;
            }
        };
        loop {
            let Some(l) = block_line(all, &mut i) else {
                // The engines do not come back from a block that runs into the end of the file.
                self.warn(file, lno, "@animation without @keyframes (it never animates)");
                self.push_animation(anim);
                return i;
            };
            let w = words(l);
            let first = w.first().map(|f| f.to_ascii_lowercase()).unwrap_or_default();
            let value = w.get(1).map_or("", String::as_str);
            if first.starts_with("@keyframes") {
                anim.has_keyframes_line = true;
                break;
            }
            match first.as_str() {
                "@auto" => {
                    anim.auto = match value.to_ascii_lowercase().as_str() {
                        "square" => Some(Auto::Square),
                        "row" => Some(Auto::Row),
                        "column" => Some(Auto::Column),
                        "scalar" => Some(Auto::Scalar),
                        _ => {
                            // The block ends here, as an unknown interpolation ends it.
                            self.warn(file, i, "unknown @auto (the animation never animates)");
                            self.push_animation(anim);
                            return i;
                        }
                    }
                }
                "@origin" | "@size" => match parse_tuple::<2>(value) {
                    Some(v) if first == "@origin" => anim.auto_origin = v,
                    Some(v) => anim.auto_size = Some(v),
                    None => self.warn(file, i, "unreadable @origin/@size"),
                },
                f if f.starts_with("@animation") => {
                    self.warn(file, i, "@animation inside a block that still waits for @keyframes: it does not exist, and the block above takes its keys")
                }
                _ => {}
            }
        }
        if anim.auto.is_none() {
            let timed = length > 0.0;
            let mut last_t = 0.0f32;
            while (anim.keys.len() as u32) < key_count {
                let Some(l) = block_line(all, &mut i) else {
                    self.warn(file, lno, "@animation has fewer keys than declared");
                    break;
                };
                let t = words(l);
                let mut at = 0;
                let time = timed.then(|| {
                    let tt = t.first().map_or("", String::as_str);
                    let v = parse_f32(tt.trim_start_matches('+')).unwrap_or(0.0);
                    at = 1;
                    last_t = if tt.starts_with('+') { last_t + v } else { v };
                    last_t
                });
                let arg = |k: usize| t.get(at + k).map(|s| s.as_str());
                // Every line is a key. Where the engines read a number that is not there they get 0.
                let value = match field {
                    // An integer read: `0.8` and `.8` are 0, so off.
                    Field::Draw => arg(0).and_then(parse_f32).map(|v| KeyValue::Bool(v as i32 != 0)).ok_or(KeyValue::Bool(false)),
                    // A colour outside 0 to 1 is white, as on a sprite node. What the engines take for a colour that
                    // is not there (a blank line among the keys) was not determined: the colour of the key before
                    // it here, so that a fade which ends on such a line stays where it ended.
                    Field::Colour => match arg(0).and_then(parse_tuple::<3>) {
                        Some(c) if c.iter().all(|v| (0.0..=1.0).contains(v)) => Ok(KeyValue::Colour(c)),
                        Some(_) => {
                            self.warn(file, i, "keyframe colour outside 0 to 1 (white)");
                            Ok(KeyValue::Colour([1.0; 3]))
                        }
                        None => Err(anim.keys.last().map_or(KeyValue::Colour([1.0; 3]), |k| k.value)),
                    },
                    Field::Offset => match (arg(0).and_then(parse_i32), arg(1).and_then(parse_i32)) {
                        (Some(u), Some(v)) => Ok(KeyValue::Offset([u as f32, v as f32])),
                        (u, v) => Err(KeyValue::Offset([u.unwrap_or(0) as f32, v.unwrap_or(0) as f32])),
                    },
                    // Whole numbers, as the engines read them.
                    Field::UOffset | Field::VOffset | Field::Width => {
                        arg(0).and_then(parse_f32).map(|v| KeyValue::Scalar(libm::truncf(v))).ok_or(KeyValue::Scalar(0.0))
                    }
                };
                let value = value.unwrap_or_else(|zero| {
                    self.warn(file, i, "keyframe value unreadable (a number reads as 0, a colour as the key before it)");
                    zero
                });
                anim.keys.push(Key { time, value });
            }
        }
        self.push_animation(anim);
        i
    }

    /// Reads an `@emitter` block starting after its header line; returns the index of the next line to read.
    ///
    /// As the engines read it (read from the executables, static): every line to `@end_emitter` is a word and its
    /// value, split as everywhere ([`words`]), and a line they do not know is passed over with a warning. The sprite
    /// node is looked up where its line stands. Without one the engines make no emitter, so an older emitter of
    /// the same name stays the one that is found.
    fn emitter_block(
        &mut self,
        all: &[String],
        mut i: usize,
        head: &[String],
        file: &str,
        lno: usize,
    ) -> usize {
        let mut e = EmitterDef {
            id: head.get(1).cloned().unwrap_or_default(),
            emitter_type: EmitterType::Spray,
            sprite: None,
            pixel: [1.0, 1.0, 1.0],
            velocity: 0.0,
            expansion_rate: 0.0,
            lifespan: 0.0,
            firing_period: 0.0,
            spread_angle: 0.0,
            particle_count: 0,
            cloud_radius: 0.0,
            unknown: Vec::new(),
        };
        if e.id.is_empty() {
            self.warn(file, lno, "@emitter without an id");
        }
        loop {
            let Some(l) = block_line(all, &mut i) else {
                // The engines do not come back from a block that runs into the end of the file.
                self.warn(file, lno, "@emitter without @end_emitter");
                break;
            };
            let w = words(l);
            let key = w.first().map(|k| k.to_ascii_lowercase()).unwrap_or_default();
            let val = w.get(1).map_or("", String::as_str);
            let f = || parse_f32(val).unwrap_or(0.0);
            match key.as_str() {
                "@end_emitter" => break,
                "type" => match val.to_ascii_lowercase().as_str() {
                    "cloud" => e.emitter_type = EmitterType::Cloud,
                    "beam" => e.emitter_type = EmitterType::Beam,
                    "spray" => e.emitter_type = EmitterType::Spray,
                    // The kind in force stays.
                    _ => self.warn(file, i, "unknown emitter type (the kind above it stays)"),
                },
                "sprite" => {
                    e.sprite = self.sprite_node(val).map(|n| n.id.clone());
                    if e.sprite.is_none() {
                        self.warn(file, i, "@emitter names a sprite node that is not defined above it (no emitter is made)");
                    }
                }
                "pixel" => e.pixel = parse_tuple::<3>(val).unwrap_or(e.pixel),
                "velocity" => e.velocity = f(),
                "expansion_rate" => e.expansion_rate = f(),
                "lifespan" => e.lifespan = f(),
                "firing_period" => e.firing_period = f(),
                "spread_angle" => e.spread_angle = f(),
                "particle_count" => e.particle_count = parse_i32(val).unwrap_or(0),
                "cloud_radius" => e.cloud_radius = f(),
                _ => {
                    self.warn(file, i, "unknown emitter line");
                    e.unknown.push((key, String::from(val)));
                }
            }
        }
        if e.sprite.is_some() {
            self.emitters.push(e);
        }
        i
    }
}

/// The next line of a block, as the engines take it: a line whose first character after blanks is `#` is passed
/// over, every other line counts, a blank one too. `i` ends after the line.
fn block_line<'a>(all: &'a [String], i: &mut usize) -> Option<&'a str> {
    while let Some(l) = all.get(*i) {
        *i += 1;
        let l = l.trim();
        if !l.starts_with('#') {
            return Some(l);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    const SAMPLE: &str = "sprite_table\r\n\
@reference=64\r\n\
@tmaterial=additive\r\n\
softdot\t\txparticle\t0\t0\t32\t32\r\n\
@referenceWidth=128\r\n\
plasma xsmoke 0 32 32 32 @anim=tex4x4 @origin=(16,16) @cursor\r\n\
@sprite_node ventplas plasma fade3 (2,2) (1,1,1) billboard\r\n\
@sprite_node crew1 plasma const (2,2) (1,1,1) //billboard\r\n\
@animation strobe\r\n\
draw 4 2.0 step\r\n\
@keyframes\r\n\
0.0\t1\r\n\
0.1 0\r\n\
+0.1\t0.8 # reads as off\r\n\
0.3\t0\r\n\
@animation tex4x4\r\n\
offset 16 4.0 step\r\n\
@auto=square\r\n\
@keyframes\r\n\
@emitter rift\r\n\
type=cloud\r\n\
sprite=ventplas\r\n\
spread_angle=3.0\r\n\
particle_count=30\r\n\
@end_emitter\r\n\
@animation broken\r\n\
colour 2 1 linear\r\n";

    #[test]
    fn later_sprite_node_with_the_same_id_wins() {
        let table = SpriteTable::parse(
            b"sprite_table\n@sprite_node beacon sample const (7,11) (1,1,1)\n\
              @sprite_node beacon sample const (13,17) (1,1,1) billboard\n",
        );
        assert_eq!(table.sprite_nodes.len(), 2);
        let node = table.sprite_node("beacon").unwrap();
        assert_eq!(node.size, [13.0, 17.0]);
        assert!(node.billboard);
    }

    #[test]
    fn sample() {
        let t = SpriteTable::parse(SAMPLE.as_bytes());
        assert_eq!(t.sprites.len(), 2);
        assert_eq!(t.sprites[0].reference, [Some(64.0), Some(64.0)]);
        assert_eq!(t.sprites[1].reference, [Some(128.0), Some(64.0)]);
        assert_eq!(t.sprites[1].origin, Some([16.0, 16.0]));
        assert!(t.sprites[1].cursor);
        assert_eq!(t.sprites[0].material, "additive");
        assert!(t.sprite_nodes[0].billboard);
        assert!(!t.sprite_nodes[1].billboard);
        let s = t.animation("strobe").unwrap();
        assert_eq!(s.keys.len(), 4);
        assert_eq!(s.keys[2].time, Some(0.2));
        assert_eq!(s.keys[2].value, KeyValue::Bool(false));
        assert!(s.plays_evenly());
        let f = t.animation("tex4x4").unwrap();
        assert_eq!(f.auto_offsets()[5], [0.25, 0.25]);
        assert!(!t.animation("broken").unwrap().has_keyframes_line);
        let e = t.emitter("rift").unwrap();
        assert_eq!(e.emitter_type, EmitterType::Cloud);
        assert_eq!(e.particle_count, 30);
        assert_eq!(e.sprite.as_deref(), Some("ventplas"));
    }

    #[test]
    fn unknown_emitter_type_warns_with_included_file_and_line_and_keeps_the_kind_in_force() {
        let t = SpriteTable::load("root.spr", |name| match name {
            "root.spr" => Some(b"dot x 0 0 1 1\n@sprite_node puff dot const (1,1) (1,1,1)\n@include child.spr\n".to_vec()),
            "child.spr" => Some(b"@emitter unknown\ntype=cloud\ntype=mist\nsprite=puff\n@end_emitter\n".to_vec()),
            _ => None,
        });

        assert_eq!(t.emitter("unknown").unwrap().emitter_type, EmitterType::Cloud);
        assert_eq!(
            t.warnings,
            [Warning {
                file: String::from("child.spr"),
                line: 3,
                message: "unknown emitter type (the kind above it stays)",
            }]
        );
    }

    #[test]
    fn supported_and_default_emitter_types_do_not_warn() {
        let t = SpriteTable::parse(
            b"dot x 0 0 1 1\n@sprite_node puff dot const (1,1) (1,1,1)\n@emitter default\nsprite=puff\n@end_emitter\n@emitter spray\ntype=Spray\nsprite=puff\n@end_emitter\n\
              @emitter cloud\ntype=cloud\nsprite=puff\n@end_emitter\n@emitter beam\ntype=BEAM\nsprite=puff\n@end_emitter\n",
        );

        assert_eq!(t.emitter("default").unwrap().emitter_type, EmitterType::Spray);
        assert_eq!(t.emitter("spray").unwrap().emitter_type, EmitterType::Spray);
        assert_eq!(t.emitter("cloud").unwrap().emitter_type, EmitterType::Cloud);
        assert_eq!(t.emitter("beam").unwrap().emitter_type, EmitterType::Beam);
        assert!(t.warnings.is_empty());
    }

    #[test]
    fn include_loops_and_fanout_are_bounded() {
        // A file that includes itself four times: a loop, skipped at once.
        let t = SpriteTable::load("a.spr", |_| {
            Some(b"x y 0 0 1 1\n@include a.spr\n@include a.spr\n@include a.spr\n@include a.spr\n".to_vec())
        });
        assert_eq!(t.sprites.len(), 1);
        // A chain where each file includes the next twice is not a loop but doubles per
        // level; the total-include budget ends it.
        let mut opened = 0u32;
        let t = SpriteTable::load("f0.spr", |n| {
            opened += 1;
            let k: u32 = n[1..n.len() - 4].parse().ok()?;
            Some(alloc_chain(k + 1))
        });
        assert!(opened <= MAX_INCLUDES + 1, "opened {opened}");
        assert!(t.warnings.iter().any(|w| w.message.contains("too many")));
    }

    fn alloc_chain(next: u32) -> Vec<u8> {
        format!("@include f{next}.spr\n@include f{next}.spr\n").into_bytes()
    }

    #[test]
    fn same_file_twice_is_allowed() {
        let t = SpriteTable::load("r.spr", |n| match n {
            "r.spr" => Some(b"@include a.spr\n@include a.spr\n".to_vec()),
            "a.spr" => Some(b"a y 0 0 1 1\n".to_vec()),
            _ => None,
        });
        assert_eq!(t.sprites.len(), 2);
    }

    #[test]
    fn huge_key_count_is_clamped() {
        let t = SpriteTable::parse(b"@animation x\noffset 2000000000 1 step\n@auto=row\n@keyframes\n");
        let a = t.animation("x").unwrap();
        assert_eq!(a.key_count, MAX_KEYS);
        assert_eq!(a.auto_offsets().len(), MAX_KEYS as usize);
        assert!(t.warnings.iter().any(|w| w.message.contains("clamped")));
    }

    #[test]
    fn includes() {
        let t = SpriteTable::load("root.spr", |n| match n {
            "root.spr" => Some(b"@reference=32\n@include a.spr\nb x 0 0 1 1\n".to_vec()),
            "a.spr" => Some(b"a y 0 0 1 1\n@include nope.spr\n".to_vec()),
            _ => None,
        });
        assert_eq!(t.sprites.len(), 2);
        assert_eq!(t.sprites[0].name, "a");
        assert_eq!(t.missing_includes, ["nope.spr"]);
    }

    /// An included file starts with settings of its own and hands none back.
    #[test]
    fn an_included_file_neither_takes_nor_leaves_settings() {
        let t = SpriteTable::load("root.spr", |n| match n {
            "root.spr" => Some(b"@reference=32
@tmaterial=additive
@skip=(1,2,3)
before x 0 0 1 1
@include child.spr
after x 0 0 1 1
".to_vec()),
            "child.spr" => Some(b"plain y 0 0 1 1
@reference=64
@tmaterial=alpha
@skip=(9,9,9)
own y 0 0 1 1
".to_vec()),
            _ => None,
        });
        let of = |n: &str| {
            let s = t.sprite(n).unwrap();
            (s.reference, s.material.clone(), s.skip)
        };
        let outer = ([Some(32.0), Some(32.0)], String::from("additive"), Skip::Colour([1, 2, 3]));
        assert_eq!(of("before"), outer);
        assert_eq!(of("plain"), ([None, None], String::new(), Skip::Unset), "nothing of the including file");
        assert_eq!(of("own"), ([Some(64.0), Some(64.0)], String::from("alpha"), Skip::Colour([9, 9, 9])));
        assert_eq!(of("after"), outer, "nothing of the included file");
    }

    #[test]
    fn words_end_at_a_blank_or_an_equals_sign_and_take_that_one_character() {
        assert_eq!(words("@anim=x"), ["@anim", "x"]);
        assert_eq!(words("@anim= x"), ["@anim", "x"]);
        assert_eq!(words("@anim x"), ["@anim", "x"]);
        assert_eq!(words("@tmaterial = x"), ["@tmaterial", "", "x"], "a blank before the sign leaves an empty word");
        assert_eq!(words("  a\tb  (1, 2 ,3) c="), ["a", "b", "(1,2,3)", "c"]);
        // So a material named after a lone equals sign is no name, and one without any sign is read.
        let t = SpriteTable::parse(b"@tmaterial = additive\na x 0 0 1 1\n@tmaterial alpha\nb x 0 0 1 1\n@tmaterial= Cut\nc x 0 0 1 1\n");
        assert_eq!(["a", "b", "c"].map(|n| t.sprite(n).unwrap().material.clone()), ["", "alpha", "cut"]);
        assert!(t.warnings.is_empty());
    }

    #[test]
    fn a_directive_is_known_by_its_first_letters() {
        let t = SpriteTable::parse(b"@tmaterials=alpha\n@referenceWidthX=64\n@referenceHeights 32.9\na x 0 0 1 1\n@reference_all=16\n@skipper=off\nb x 0 0 1 1\n");
        let a = t.sprite("a").unwrap();
        assert_eq!((a.material.as_str(), a.reference), ("alpha", [Some(64.0), Some(32.0)]));
        let b = t.sprite("b").unwrap();
        assert_eq!(b.reference, [Some(16.0), Some(16.0)]);
        assert_eq!(b.skip, Skip::Off);
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        // `off` has to follow the word and its one separator at once.
        let t = SpriteTable::parse(b"@skip=(1,2,3)\n@skip  off\na x 0 0 1 1\n");
        assert_eq!(t.sprite("a").unwrap().skip, Skip::Colour([1, 2, 3]));
        assert_eq!(t.warnings.len(), 1);
    }

    /// One axis set, the other is the engines' 256; neither set is left to the caller.
    #[test]
    fn a_reference_for_one_axis_leaves_the_other_at_the_default() {
        let t = SpriteTable::parse(b"none x 0 0 1 1\n@referenceWidth=64\nwide x 0 0 1 1\n@animation flip\noffset 2 1 step\n@keyframes\n0 0 0\n0.5 8 8\n");
        assert_eq!(t.sprite("none").unwrap().reference, [None, None]);
        assert_eq!(t.sprite("wide").unwrap().reference, [Some(64.0), Some(DEFAULT_REFERENCE)]);
        assert_eq!(t.animation("flip").unwrap().reference, [Some(64.0), Some(DEFAULT_REFERENCE)]);
    }

    #[test]
    fn a_comment_starts_only_at_the_start_of_a_line() {
        let t = SpriteTable::parse(b"  # a x 0 0 1 1\nb x 0 0 1 1 # @cursor\nc x 0 0 1 1 // @anim=none\n// d x 0 0 1 1\n");
        assert_eq!(t.sprites.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["b", "c"]);
        assert!(t.sprite("b").unwrap().cursor, "the rest of the line is read as options");
        assert_eq!(t.sprite("c").unwrap().anims, ["none"]);
        // The last line is a sprite line that cannot be read, not a comment.
        assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
    }

    /// A line takes the newest definition above it and keeps it; a lookup by name finds the newest of all.
    #[test]
    fn a_name_is_bound_where_the_line_that_uses_it_stands() {
        let t = SpriteTable::parse(
            b"@animation pulse\ncolour 2 1 step\n@keyframes\n0 (1,0,0)\n0.5 (0,0,0)\n\
              dot one 0 0 1 1 @anim=pulse\n\
              @sprite_node lamp dot pulse (1,1) (1,1,1) billboard\n\
              @emitter puff\nsprite=lamp\n@end_emitter\n\
              @animation pulse\ncolour 2 3 step\n@keyframes\n0 (0,1,0)\n0.5 (0,0,0)\n\
              dot two 0 0 1 1\n\
              @sprite_node lamp dot const (2,2) (1,1,1)\n\
              @sprite_node early late later (1,1) (1,1,1)\n\
              ahead one 0 0 1 1 @anim=LATER\n\
              @emitter soon\nsprite=after\n@end_emitter\n\
              late one 0 0 1 1\n\
              @sprite_node after dot const (1,1) (1,1,1)\n\
              @animation later\ncolour 2 1 step\n@keyframes\n0 (1,1,1)\n0.5 (0,0,0)\n",
        );
        // By name: the newest.
        assert_eq!(t.sprite("dot").unwrap().texture, "two");
        assert_eq!(t.sprite_node("lamp").unwrap().size, [2.0, 2.0]);
        assert_eq!(t.animation("pulse").unwrap().length, 3.0);
        // The emitter above keeps the first node, that node the first sprite and animation, that sprite its animation.
        let node = t.sprite_node(t.emitter("puff").unwrap().sprite.as_deref().unwrap()).unwrap();
        assert_eq!(node.size, [1.0, 1.0]);
        let sprite = t.sprite(&node.sprite).unwrap();
        assert_eq!(sprite.texture, "one");
        assert_eq!(t.animation(node.animation.as_deref().unwrap()).unwrap().length, 1.0);
        assert_eq!(t.animation(&sprite.anims[0]).unwrap().length, 1.0);
        // A sprite or a sprite node that stands only further down is not found.
        let early = t.sprite_node("early").unwrap();
        assert!(t.sprite(&early.sprite).is_none());
        assert_eq!(written_name(&early.sprite), "late");
        // An emitter whose sprite node stands only further down is not made.
        assert!(t.emitter("soon").is_none());
        assert_eq!(t.warnings.len(), 2, "{:?}", t.warnings);
        // An animation is (ours).
        assert!(t.animation(early.animation.as_deref().unwrap()).is_some());
        assert!(t.animation(&t.sprite("ahead").unwrap().anims[0]).is_some());
    }

    #[test]
    fn an_animation_with_fewer_than_two_keys_does_not_exist() {
        let t = SpriteTable::parse(b"@animation one\ncolour 1 1 step\n@keyframes\n0 (1,0,0)\ndot x 0 0 1 1 @anim=one\n@sprite_node lamp dot one (1,1) (1,1,1)\n");
        assert!(t.animation("one").is_none());
        assert!(t.sprite("dot").unwrap().anims.iter().all(|a| t.animation(a).is_none()));
        assert!(t.sprite_node("lamp").unwrap().animation.as_deref().is_none_or(|a| t.animation(a).is_none()));
    }

    /// The block of a refused animation is not passed over: its lines are lines of the table.
    #[test]
    fn the_lines_after_a_refused_animation_are_read_as_lines_of_the_table() {
        let t = SpriteTable::parse(b"@animation one\ncolour 1 1 step\ndot x 0 0 1 1\n@animation wrong\nshade 2 1 step\nspot x 0 0 1 1\n");
        assert!(t.animation("one").is_none() && t.animation("wrong").is_none());
        assert!(t.sprite("dot").is_some() && t.sprite("spot").is_some());
    }

    /// Inside a block every line counts but a comment line, and words end as everywhere.
    #[test]
    fn an_animation_block_is_read_by_the_words_and_lines_of_the_engines() {
        // No `@keyframes`: the block runs on to the next one, whose animation does not exist.
        let t = SpriteTable::parse(b"@animation bare\ncolour 2 2 linear\n0 (1,0,0)\n1 (0,1,0)\n\n# next\n@animation fade\ncolour 2 5 linear\n@keyframes\n0 (1,1,1)\n5 (0,0,0)\n");
        assert!(t.animation("fade").is_none());
        let bare = t.animation("bare").unwrap();
        assert_eq!((bare.length, bare.keys.len(), bare.keys[1]), (2.0, 2, Key { time: Some(5.0), value: KeyValue::Colour([0.0; 3]) }));
        assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
        // Among the keys a blank line is a key of zeros and a comment line is none; what follows a key is not read.
        let t = SpriteTable::parse(b"@animation k\noffset 3 0 step\n@keyframes\n8 8 # first\n\n# not a key\n16 0 // third\n24 0\n");
        let keys: Vec<_> = t.animation("k").unwrap().keys.iter().map(|k| k.value).collect();
        assert_eq!(keys, [KeyValue::Offset([8.0, 8.0]), KeyValue::Offset([0.0, 0.0]), KeyValue::Offset([16.0, 0.0])]);
        // A fade whose last key is a blank line ends on the colour it had, at time 0 as the engines read the line.
        let t = SpriteTable::parse(b"@animation fade\ncolour 3 2 linear\n@keyframes\n0 (1,1,1)\n2 (0,0,0)\n\n");
        let fade = t.animation("fade").unwrap();
        assert_eq!(fade.keys[2], Key { time: Some(0.0), value: KeyValue::Colour([0.0; 3]) });
        assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
        // A colour key outside 0 to 1 is white.
        let t = SpriteTable::parse(b"@animation hot\ncolour 2 0 step\n@keyframes\n(0.5,0,0)\n(2,0,0)\n");
        assert_eq!(t.animation("hot").unwrap().keys.iter().map(|k| k.value).collect::<Vec<_>>(), [KeyValue::Colour([0.5, 0.0, 0.0]), KeyValue::Colour([1.0; 3])]);
        // `@auto`, `@origin` and `@size` split as every word does; a blank before the sign leaves the value empty.
        let t = SpriteTable::parse(b"@animation a\noffset 4 1 step\n@auto row\n@origin=(8,0)\n@size = (4,4)\n@keyframes\n");
        let a = t.animation("a").unwrap();
        assert_eq!((a.auto, a.auto_origin, a.auto_size), (Some(Auto::Row), [8.0, 0.0], None));
        // The American spelling is no field of the engines.
        assert!(SpriteTable::parse(b"@animation c\ncolor 2 1 step\n@keyframes\n0 (1,1,1)\n1 (0,0,0)\n").animation("c").is_none());
    }

    #[test]
    fn an_emitter_block_is_read_by_the_words_and_lines_of_the_engines() {
        let t = SpriteTable::parse(
            b"dot x 0 0 1 1\n@sprite_node puff dot const (1,1) (1,1,1)\n\
              @emitter vent\ntype cloud\nsprite=puff # the node\nvelocity 3\nlifespan = 9\n# lifespan=7\n\nspread_angle=30 // degrees\n@end_emitter\n",
        );
        let e = t.emitter("vent").unwrap();
        assert_eq!((e.emitter_type, e.sprite.as_deref(), e.velocity, e.lifespan, e.spread_angle), (EmitterType::Cloud, Some("puff"), 3.0, 0.0, 30.0));
        // The blank line is a line the engines do not know.
        assert_eq!(t.warnings.len(), 1, "{:?}", t.warnings);
    }

    /// An emitter that is not made does not stand in front of an older one of its name.
    #[test]
    fn an_emitter_without_its_sprite_node_leaves_the_older_one_of_its_name() {
        let t = SpriteTable::parse(
            b"dot x 0 0 1 1\n@sprite_node puff dot const (1,1) (1,1,1)\n\
              @emitter vent\nsprite=puff\nvelocity=3\n@end_emitter\n\
              @emitter vent\nsprite=later\nvelocity=5\n@end_emitter\n\
              @emitter vent\nvelocity=7\n@end_emitter\n\
              @sprite_node later dot const (1,1) (1,1,1)\n",
        );
        assert_eq!(t.emitter("vent").unwrap().velocity, 3.0);
        assert_eq!(t.emitters.len(), 1);
    }

    #[test]
    fn a_sprite_node_reads_billboard_in_any_case_and_takes_white_for_a_colour_out_of_range() {
        let t = SpriteTable::parse(b"dot x 0 0 1 1\n@sprite_node a dot const (1,1) (0.5,0.25,1) BillBoard\n@sprite_node b dot const (1,1) (255,0,0) billboards\n");
        let (a, b) = (t.sprite_node("a").unwrap(), t.sprite_node("b").unwrap());
        assert_eq!((a.colour, a.billboard), ([0.5, 0.25, 1.0], true));
        assert_eq!((b.colour, b.billboard), ([1.0, 1.0, 1.0], false));
    }

    /// Only visibility and colour keep their key times; the other fields play evenly whatever the file says.
    #[test]
    fn offsets_and_scalars_lose_their_key_times() {
        let table = |field: &str, a: &str, b: &str| {
            SpriteTable::parse(format!("@animation k\n{field} 3 3 step\n@keyframes\n0 {a}\n0.1 {b}\n2.9 {a}\n").as_bytes())
        };
        assert!(!table("colour", "(1,1,1)", "(0,0,0)").animation("k").unwrap().plays_evenly());
        assert!(!table("draw", "1", "0").animation("k").unwrap().plays_evenly());
        for (field, a, b) in [("offset", "0 0", "8 8"), ("u_offset", "0", "8"), ("v_offset", "0", "8"), ("width", "4", "8")] {
            assert!(table(field, a, b).animation("k").unwrap().plays_evenly(), "{field}");
        }
        // Scalars are whole numbers.
        assert_eq!(table("u_offset", "7.9", "0").animation("k").unwrap().keys[0].value, KeyValue::Scalar(7.0));
    }
}
