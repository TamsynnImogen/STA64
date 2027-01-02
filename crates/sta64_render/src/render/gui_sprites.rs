//! Mod-authored GUI button and static panel pictures. GUI art consults the
//! selected table then the global table; missing art preserves text fallback.
//! The table is read through the mounted VFS (D1, D3); no executable content is
//! loaded (D2).
//! Button art uses its static SPR rectangle. How art takes its picture's alpha follows its material in the
//! mounted game ([`interface_alpha`]: blended, solid or cut at a threshold); a colour key stays clear in each.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageAddressMode, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sta_assets::a2fmt::spr::{Animation, Field, Skip, Sprite, SpriteTable};
use sta_assets::spr_anim;

use crate::shared::widgets::{UiButton, WidgetState};
use crate::shared::mounted::Mounted;

/// A display-space tint's factors as bit patterns (a hashable key).
type TintKey = Option<[u32; 3]>;
type PageKey = (String, Option<[u8; 3]>, AlphaRule, GuiImageSampling, TintKey);
struct AtlasPage {
    size: UVec2,
    // An ordinary crop and one crossing an edge can share the same sheet.
    handles: HashMap<[bool; 2], Handle<Image>>,
}

fn wrapped_axes(sprite: &Sprite, size: UVec2) -> [bool; 2] {
    crop(sprite, size).map_or([false; 2], |r| [
        r.min.x < 0.0 || r.max.x > size.x as f32,
        r.min.y < 0.0 || r.max.y > size.y as f32,
    ])
}
type ArtKey = (Vec<String>, usize, GuiImageSource, bool, GuiImageSampling, TintKey);
/// A picture and its rectangle at rest, and for one that moves, how and over a page of which size.
type ResolvedArt = Option<(Handle<Image>, Rect, Option<(Motion, UVec2)>)>;
/// Decoded page pixels by lower-case texture name, key colour and how the alpha is taken.
type CpuPages = HashMap<(String, Option<[u8; 3]>, AlphaRule), Option<std::sync::Arc<sta_assets::Rgba>>>;

#[derive(Resource, Default)]
pub struct GuiSkin {
    pub table: Option<String>,
}

#[derive(Resource, Default)]
pub struct GuiSprites {
    selected_path: Option<String>,
    selected: Option<SpriteTable>,
    global: Option<SpriteTable>,
    /// The game whose content is mounted, asked once per load.
    profile: Option<sta_content::Profile>,
    /// [`interface_is_smoothed`] of the mount, asked once per load.
    interface_smoothed: Option<bool>,
    pages: HashMap<PageKey, Option<AtlasPage>>,
    /// Decoded, colour-keyed page pixels on the CPU, by texture, key colour and whether the alpha is ignored:
    /// only composites read them.
    cpu_pages: CpuPages,
    /// Counts the reloads of the tables, so a recharge composite built from older art is built again.
    generation: u32,
    /// The time of this frame on the sprites' clock, which every `@anim` in the interface shares.
    seconds: f32,
    resolved: HashMap<ArtKey, ResolvedArt>,
    loaded: bool,
}

/// The animations of a sprite that move its rectangle over its page (`@anim`). The originals run them in every
/// interface draw, looping, in game time and in one phase for all pictures (read from the executables, static; the
/// pace and the shared phase measured in Armada II and Roots). Colour and visibility animations are not played.
#[derive(Clone, Debug)]
pub(crate) struct Motion(std::sync::Arc<[Animation]>);

impl Motion {
    /// The moving animations of `sprite`, each looked up by `find`; `None` for a still picture.
    fn of<'a>(sprite: &Sprite, find: impl Fn(&str) -> Option<&'a Animation>) -> Option<Motion> {
        if sprite.anims.is_empty() {
            return None;
        }
        let moving = |a: &&Animation| matches!(a.field, Field::Offset | Field::UOffset | Field::VOffset);
        let anims: Vec<Animation> = sprite.anims.iter().filter_map(|id| find(id)).filter(moving).cloned().collect();
        (!anims.is_empty()).then(|| Motion(anims.into()))
    }

    /// How far the rectangle stands from its place at `seconds`, in whole texels of a page of `size`.
    fn shift(&self, seconds: f32, size: UVec2) -> Vec2 {
        let offset = self.0.iter().fold(Vec2::ZERO, |at, a| at + Vec2::from_array(spr_anim::offset_of(spr_anim::value(a, seconds, spr_anim::LOOP))));
        let shift = (offset * size.as_vec2()).round();
        if shift.is_finite() { shift } else { Vec2::ZERO }
    }
}

impl GuiSprites {
    /// The [`Motion`] of `sprite`, its animations looked up as a sprite is, in `shared` for art of that table.
    fn motion(&self, sprite: &Sprite, shared: Option<&SpriteTable>) -> Option<Motion> {
        let tables = match shared {
            Some(table) => [Some(table), None],
            None => table_order(self.selected.as_ref(), self.global.as_ref()),
        };
        Motion::of(sprite, |id| tables.into_iter().flatten().find_map(|table| table.animation(id)))
    }
}

/// Ordered authored sprite name candidates for one button.
#[derive(Component)]
pub struct GuiButton {
    pub names: Vec<String>,
    pub keep_label: bool,
}

/// Optional tint palette for a GUI button's artwork.
#[derive(Component)]
pub struct GuiButtonColors {
    pub normal: Color,
    pub hovered: Color,
    pub pressed: Color,
    pub disabled: Color,
    pub active: Color,
}

impl Default for GuiButtonColors {
    fn default() -> Self {
        Self {
            normal: Color::WHITE,
            hovered: Color::srgb(0.85, 0.85, 1.0),
            pressed: Color::srgb(0.7, 0.7, 0.7),
            disabled: Color::srgb(0.5, 0.5, 0.5),
            active: Color::WHITE,
        }
    }
}

/// Opt-in per button: the picture is replaced by a copy multiplied per channel in display (sRGB-encoded) values
/// and clamped at white, drawn with a white tint, instead of the generic tint (which multiplies in linear light).
/// The factors are the shared button ODF's colours of the five states; the first that applies wins: disabled,
/// pressed, active (an armed command, a lit special), hovered, normal (read from the executables and the Fleet
/// Operations hooks, static). Buttons without this component are untouched.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct DisplayTint {
    pub normal: [f32; 3],
    pub hovered: [f32; 3],
    pub pressed: [f32; 3],
    pub active: [f32; 3],
    pub disabled: [f32; 3],
}

impl DisplayTint {
    /// The factors of a button in `state`, `active` when it is armed or lit.
    pub fn factors(&self, state: WidgetState, active: bool) -> [f32; 3] {
        match state {
            WidgetState::Disabled => self.disabled,
            WidgetState::Pressed => self.pressed,
            _ if active => self.active,
            WidgetState::Hovered => self.hovered,
            WidgetState::Normal => self.normal,
        }
    }
}

/// Multiply RGBA8 pixels per channel in display values, rounded and clamped to 0..=255; alpha is untouched.
pub(crate) fn display_multiply(rgba: &mut [u8], k: [f32; 3]) {
    for px in rgba.chunks_exact_mut(4) {
        for (c, k) in px[..3].iter_mut().zip(k) {
            *c = (*c as f32 * k + 0.5).floor().clamp(0.0, 255.0) as u8;
        }
    }
}

/// A special weapon's recharge fill on its button (the Evolution and Roots hooks, `ui::hud::recharge_fill`): the
/// fraction of a turn drawn at the full state colour, the rest of the face at half of it; `None` draws the face
/// whole. Only a button with a [`DisplayTint`] that is not disabled takes it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct RechargeFill(pub Option<f32>);

#[path = "picture_fill.rs"]
pub mod picture_fill;
use picture_fill::{PictureFill, PictureFillArt};

/// The recharge composite a button shows, and what it was built from.
#[derive(Component)]
pub struct RechargeArt {
    handle: Handle<Image>,
    rect: Rect,
    key: (Vec<String>, TintKey, u32, u32),
    moved: Moved,
}

/// Where a composite cut from a moving picture stood, to cut it again when the picture has moved on.
#[derive(Clone, Debug, Default)]
pub(crate) struct Moved(Option<(Motion, UVec2, Vec2)>);

impl Moved {
    /// Whether the picture still stands there at `seconds`.
    fn stands(&self, seconds: f32) -> bool {
        self.0.as_ref().is_none_or(|(motion, size, shift)| motion.shift(seconds, *size) == *shift)
    }
}

/// Whether the face point at `(u, v)` (0..1 across the face, `v` down) lies in a recharge sweep of fraction `f`:
/// the sweep starts at the top centre and turns towards the left (counterclockwise on screen) about the face's
/// centre, its angle taken in the face's own proportions. The hooks draw it as a triangle fan through the centre,
/// the edge midpoints and the corners, the last point placed on the edge at the exact angle (read from the Roots
/// hook, static).
pub(crate) fn in_sweep(u: f32, v: f32, f: f32) -> bool {
    let (dx, dy) = (u - 0.5, v - 0.5);
    let mut angle = (-dx).atan2(-dy);
    if angle < 0.0 {
        angle += std::f32::consts::TAU;
    }
    angle < f * std::f32::consts::TAU
}

/// A face's RGBA8 pixels (`w` by `h`) multiplied in display values by `k` inside the recharge sweep of fraction
/// `f` and by half of `k` outside it.
fn sweep_composite(rgba: &mut [u8], w: u32, h: u32, k: [f32; 3], f: f32) {
    two_colour_sweep(rgba, w, h, k, k.map(|c| c * 0.5), f);
}

/// A face's pixels multiplied in display values by `inside` within the sweep of fraction `f` ([`in_sweep`]) and by
/// `outside` elsewhere.
pub(crate) fn two_colour_sweep(rgba: &mut [u8], w: u32, h: u32, inside: [f32; 3], outside: [f32; 3], f: f32) {
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % w.max(1)) as f32, (i as u32 / w.max(1)) as f32);
        let within = in_sweep((x + 0.5) / w as f32, (y + 0.5) / h.max(1) as f32, f);
        display_multiply(px, if within { inside } else { outside });
    }
}

/// How interface art takes the alpha of its picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AlphaRule {
    /// Blended by the picture's alpha.
    #[default]
    Blended,
    /// No blending and no alpha test: the picture covers its whole rectangle whatever its alpha holds.
    Solid,
    /// No blending, with an alpha test: a texel from [`CUT_FROM`] up is drawn at full strength, one below not at
    /// all, so the rim is hard.
    Cut,
}

/// The lowest alpha a cut picture keeps: the alpha test passes from half up (Armada I, read from the executable,
/// static; in a frame of the original no kept texel is darkened).
pub const CUT_FROM: u8 = 128;

/// How the game draws interface art under `material`. A sprite without a material has `default`.
pub fn interface_alpha(profile: sta_content::Profile, material: &str) -> AlphaRule {
    use sta_content::Profile;
    let default = material.is_empty() || material.eq_ignore_ascii_case("default");
    let named = |name: &str| material.eq_ignore_ascii_case(name);
    let solid = |solid: bool| if solid { AlphaRule::Solid } else { AlphaRule::Blended };
    match profile {
        // Read from the executable, static: `default` has no blending and no test, `interface` no blending and the
        // alpha test. `opaque` is no material of this game and stays blended (not measured).
        Profile::Sta1Classic => if named("interface") { AlphaRule::Cut } else { solid(default) },
        // `default` seen in the original, the rest read from the executable, static; `interface` is blended.
        Profile::Sta2Classic => solid(default || named("opaque")),
        // The same table and draw as Armada II (read from the executables, static).
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => solid(default || named("opaque")),
        Profile::Native => AlphaRule::Blended, // Ours: the picture's alpha counts.
    }
}

/// [`interface_alpha`] for `sprite` in the mounted game.
pub fn alpha_rule(sprite: &Sprite, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> AlphaRule {
    let profile = *cache.profile.get_or_insert_with(|| sta_content::Profile::detect(vfs));
    interface_alpha(profile, &sprite.material)
}

/// Apply a colour key and the rule to every other texel.
fn settle_alpha(rgba: &mut [u8], key_colour: Option<[u8; 3]>, rule: AlphaRule) {
    if rule == AlphaRule::Blended && key_colour.is_none() {
        return;
    }
    for px in rgba.chunks_exact_mut(4) {
        if key_colour.is_some_and(|colour| px[..3] == colour) {
            px[3] = 0;
        } else {
            px[3] = match rule {
                AlphaRule::Blended => px[3],
                AlphaRule::Solid => 255,
                AlphaRule::Cut => if px[3] >= CUT_FROM { 255 } else { 0 },
            };
        }
    }
}

/// The page pixels of a sprite on the CPU, colour key applied (as [`page_tinted`] reads them).
fn cpu_page(sprite: &Sprite, rule: AlphaRule, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<std::sync::Arc<sta_assets::Rgba>> {
    let key_colour = match sprite.skip {
        Skip::Colour(c) => Some(c),
        Skip::Unset | Skip::Off => None,
    };
    let key = (sprite.texture.to_ascii_lowercase(), key_colour, rule);
    if let Some(found) = cache.cpu_pages.get(&key) {
        return found.clone();
    }
    let found = (|| {
        let (path, format) = sta_assets::find_texture(vfs, &sprite.texture)?;
        let mut rgba = sta_assets::decode_rgba(vfs, &path, format).ok()?;
        settle_alpha(&mut rgba.pixels, key_colour, rule);
        (rgba.width > 0 && rgba.height > 0).then(|| std::sync::Arc::new(rgba))
    })();
    cache.cpu_pages.insert(key, found.clone());
    found
}

/// The pixels of one sprite on the CPU (RGBA8, `w` by `h`), colour key applied.
#[derive(Clone)]
pub(crate) struct Face {
    pub pixels: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

impl Face {
    /// The face of `sprite` with its picture's alpha, `None` where the picture cannot be read on the CPU.
    pub(crate) fn of(sprite: &Sprite, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<Face> {
        Face::read(sprite, AlphaRule::Blended, vfs, cache)
    }

    /// The page of `sprite` on the CPU, its alpha the picture's own, and the sprite's rectangle on it: for a face
    /// that is cut again as the sprite's animation moves the rectangle ([`Face::moved`]).
    pub(crate) fn page_of(sprite: &Sprite, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<(std::sync::Arc<sta_assets::Rgba>, Rect)> {
        let page = cpu_page(sprite, AlphaRule::Blended, vfs, cache)?;
        let rect = crop(sprite, UVec2::new(page.width, page.height))?;
        Some((page, rect))
    }

    /// The face of `rect` on `page` moved by `shift` texels; a rectangle over the page's edge wraps.
    pub(crate) fn moved(page: &sta_assets::Rgba, rect: Rect, shift: Vec2) -> Option<Face> {
        Face::cut(page, Rect { min: rect.min + shift, max: rect.max + shift })
    }

    /// The face of `sprite` as interface art, at the time the cache holds: its alpha as its material takes it
    /// ([`interface_alpha`]), its rectangle moved as its animation has it ([`Motion`]).
    fn of_interface_now(sprite: &Sprite, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<(Face, Moved)> {
        let rule = alpha_rule(sprite, vfs, cache);
        let page = cpu_page(sprite, rule, vfs, cache)?;
        let size = UVec2::new(page.width, page.height);
        let rect = crop(sprite, size)?;
        let moved = Moved(cache.motion(sprite, None).map(|motion| {
            let shift = motion.shift(cache.seconds, size);
            (motion, size, shift)
        }));
        let shift = moved.0.as_ref().map_or(Vec2::ZERO, |m| m.2);
        let face = Face::cut(&page, Rect { min: rect.min + shift, max: rect.max + shift })?;
        Some((face, moved))
    }

    fn read(sprite: &Sprite, rule: AlphaRule, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<Face> {
        let page = cpu_page(sprite, rule, vfs, cache)?;
        Face::cut(&page, crop(sprite, UVec2::new(page.width, page.height))?)
    }

    fn cut(page: &sta_assets::Rgba, rect: Rect) -> Option<Face> {
        if page.width == 0 || page.height == 0 {
            return None;
        }
        let [w, h] = rect.size().round().max(Vec2::ONE).as_uvec2().to_array();
        let count = u64::from(w) * u64::from(h);
        if count > sta_assets::a2fmt::dds::MAX_PIXELS {
            return None;
        }
        let stride = (page.width as usize).checked_mul(4)?;
        if stride.checked_mul(page.height as usize)? != page.pixels.len() {
            return None;
        }
        let x0 = (rect.min.x.round() as i64).rem_euclid(i64::from(page.width)) as usize;
        let y0 = (rect.min.y.round() as i64).rem_euclid(i64::from(page.height)) as usize;
        let mut pixels = Vec::with_capacity(count as usize * 4);
        for offset in 0..h as usize {
            let y = (y0 + offset) % page.height as usize;
            let row = &page.pixels[y * stride..(y + 1) * stride];
            let mut x = x0;
            let mut left = w as usize;
            while left > 0 {
                let copy = left.min(page.width as usize - x);
                pixels.extend_from_slice(&row[x * 4..(x + copy) * 4]);
                left -= copy;
                x = 0;
            }
        }
        Some(Face { pixels, w, h })
    }
}

/// The part `rect` of the page of `sprite` drawn at `size` pixels and cut out at half alpha, each pixel whole or clear:
/// with `smooth` sampled between the texels, never beyond `rect`, else the texel it lies in. `None` where the picture cannot be read on the CPU.
pub fn cut_to_size(sprite: &Sprite, rect: Rect, size: UVec2, smooth: bool, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Option<Image> {
    if size.min_element() == 0 || size.max_element() > 1024 {
        return None;
    }
    let face = Face::cut(&*cpu_page(sprite, AlphaRule::Blended, vfs, cache)?, rect)?;
    let texel = |x: u32, y: u32| {
        let at = ((y * face.w + x) * 4) as usize;
        Vec4::from_array(std::array::from_fn(|c| f32::from(face.pixels[at + c])))
    };
    // The two texels a pixel's centre lies between and how far it is from the first.
    let between = |pixel: u32, pixels: u32, texels: u32| {
        if !smooth {
            let at = (2 * pixel + 1) * texels / (2 * pixels);
            return (at, at, 0.0);
        }
        let at = ((pixel as f32 + 0.5) * texels as f32 / pixels as f32 - 0.5).clamp(0.0, (texels - 1) as f32);
        (at as u32, (at as u32 + 1).min(texels - 1), at.fract())
    };
    let mut pixels = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in 0..size.y {
        let (top, bottom, down) = between(y, size.y, face.h);
        for x in 0..size.x {
            let (left, right, along) = between(x, size.x, face.w);
            let colour = texel(left, top).lerp(texel(right, top), along).lerp(texel(left, bottom).lerp(texel(right, bottom), along), down);
            let whole = colour.w >= 127.5;
            pixels.extend(if whole { [colour.x, colour.y, colour.z, 255.0].map(|c| c.round() as u8) } else { [0; 4] });
        }
    }
    Some(face_image(pixels, size.x, size.y, GuiImageSampling::Nearest))
}

/// A picture of its own from a face's pixels.
pub(crate) fn face_image(pixels: Vec<u8>, w: u32, h: u32, sampling: GuiImageSampling) -> Image {
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let mut image = Image::new(size, TextureDimension::D2, pixels, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    image.sampler = sampling.sampler();
    image
}

/// The recharge composite of a button's art at fraction `f` and factors `k`, rebuilt only when one of them or the
/// art changes. `None` where the art cannot be read on the CPU (the face then draws whole).
#[allow(clippy::too_many_arguments)]
fn recharge_art(
    entity: Entity,
    names: &[String],
    k: [f32; 3],
    f: f32,
    held: Option<&RechargeArt>,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    commands: &mut Commands,
) -> Option<(Handle<Image>, Rect)> {
    let key = (names.to_vec(), tint_key(k), f.to_bits(), cache.generation);
    if let Some(held) = held.filter(|h| h.key == key && h.moved.stands(cache.seconds)) {
        return Some((held.handle.clone(), held.rect));
    }
    let candidates = ordered_sprites(names, cache.selected.as_ref(), cache.global.as_ref());
    let (sprite, Face { mut pixels, w, h }, moved) = candidates.iter().find_map(|sprite| {
        let (face, moved) = Face::of_interface_now(sprite, vfs, cache)?;
        Some((sprite, face, moved))
    })?;
    sweep_composite(&mut pixels, w, h, k, f);
    let sampling = sampling_of(sprite, GuiImageSampling::Nearest, vfs, cache);
    let handle = images.add(sprite_face_image(sprite, pixels, w, h, sampling, vfs, cache));
    let rect = Rect::new(0.0, 0.0, w as f32, h as f32);
    commands.entity(entity).insert(RechargeArt { handle: handle.clone(), rect, key, moved });
    Some((handle, rect))
}

fn tint_key(k: [f32; 3]) -> TintKey {
    Some(k.map(f32::to_bits))
}

/// Marks an armed command so its normal artwork can use the active tint.
#[derive(Component)]
pub struct GuiActive(pub bool);

/// Mark a direct child label of a [`GuiButton`] for picture/text fallback.
#[derive(Component)]
pub struct GuiButtonLabel;

/// A button of the original that draws nothing while no sprite table of the install has an entry for it: no face and no
/// label. It stays in place and can be clicked (read from the executable, static). An entry whose texture is missing is
/// not blank: the original fills it plain white (measured), STA64 keeps the button's own face.
#[derive(Component)]
pub struct BlankWithoutArt;

/// Which sprite table supplies a static GUI picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GuiImageSource {
    #[default]
    Gui,
    SharedSprites,
}

/// Texture filtering for one GUI picture. Buttons and ordinary pictures keep
/// the crisp sampling unless a consumer explicitly opts in or the game smooths
/// the sprite's material ([`interface_is_smoothed`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GuiImageSampling {
    #[default]
    Nearest,
    Linear,
}

impl GuiImageSampling {
    fn sampler(self) -> ImageSampler {
        match self {
            Self::Nearest => ImageSampler::nearest(),
            Self::Linear => ImageSampler::linear(),
        }
    }
}

/// Whether the engine filters art under its built-in `interface` material linearly. `font` and `nofilter` stay
/// unfiltered in every game.
fn interface_is_smoothed(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        // The hooks change the material's filter (read from the hooks, static; seen in a frame of Roots).
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // Read from the executable, static.
        Profile::Sta2Classic => false, // Measured.
        Profile::Native => false,      // Ours.
    }
}

/// Whether `sprite` is drawn smoothed because of its material, whatever its user asked for.
fn smoothed(sprite: &Sprite, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> bool {
    sprite.material.eq_ignore_ascii_case("interface")
        && *cache.interface_smoothed.get_or_insert_with(|| interface_is_smoothed(sta_content::Profile::detect(vfs)))
}

/// How `sprite` is filtered where its user asks for `asked`. A cut picture is never smoothed: its material has the
/// point filter (read from the executable, static), and smoothing would blend the rim the cut makes hard.
pub(crate) fn sampling_of(sprite: &Sprite, asked: GuiImageSampling, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> GuiImageSampling {
    if smoothed(sprite, vfs, cache) {
        GuiImageSampling::Linear
    } else if alpha_rule(sprite, vfs, cache) == AlphaRule::Cut {
        GuiImageSampling::Nearest
    } else {
        asked
    }
}

/// Whether the picture of `sprite` in the file `format` is sampled from its smaller levels where it is drawn smaller than
/// its texels. A DDS of the Fleet Operations family has levels under every material, and the hooks filter `interface`
/// between them; a TGA there has its one size (read from the executable and the hooks, static).
fn has_levels(sprite: &Sprite, format: sta_assets::TextureFormat, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> bool {
    format == sta_assets::TextureFormat::Dds && sta_assets::dds_levels_completed(vfs) && smoothed(sprite, vfs, cache)
}

/// [`face_image`] of a cell of `sprite`, with smaller levels where its page has them ([`has_levels`]).
pub(crate) fn sprite_face_image(sprite: &Sprite, pixels: Vec<u8>, w: u32, h: u32, sampling: GuiImageSampling, vfs: &sta_vfs::Vfs, cache: &mut GuiSprites) -> Image {
    if sta_assets::find_texture(vfs, &sprite.texture).is_some_and(|(_, format)| has_levels(sprite, format, vfs, cache)) {
        let face = sta_assets::Rgba { width: w, height: h, pixels, has_alpha: true };
        let mut image = super::textures::upload(&sta_assets::pixels::generate_mips(&face), true);
        image.sampler = sampling.sampler();
        return image;
    }
    face_image(pixels, w, h, sampling)
}

/// A static SPR picture. `names` are ordered prefix candidates; `frame` selects
/// the native `<prefix>.<frame>` entry when one exists.
#[derive(Component)]
pub struct GuiImage {
    /// Optional normalised window within the resolved SPR frame, applied before stretching.
    pub region: Option<Rect>,
    pub names: Vec<String>,
    pub frame: usize,
    pub color: Color,
    pub source: GuiImageSource,
    pub sampling: GuiImageSampling,
}

impl GuiImage {
    pub fn new(name: impl Into<String>) -> Self {
        Self { region: None, names: vec![name.into()], frame: 0, color: Color::WHITE, source: GuiImageSource::Gui, sampling: GuiImageSampling::Nearest }
    }

    pub fn with_frame(mut self, frame: usize) -> Self {
        self.frame = frame;
        self
    }

    pub fn with_color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_source(mut self, source: GuiImageSource) -> Self {
        self.source = source;
        self
    }

    pub fn with_sampling(mut self, sampling: GuiImageSampling) -> Self {
        self.sampling = sampling;
        self
    }
}

#[derive(Component)]
pub struct GuiImageFallbackColor(Color);

/// Opt-in per static picture, as [`DisplayTint`] is per button: the picture is replaced by a copy multiplied per
/// channel in display (sRGB-encoded) values and drawn with a white tint at the alpha of [`GuiImage::color`],
/// instead of that colour as the generic tint (which multiplies in linear light). The originals tint a sprite with
/// its vertex colour, which multiplies the stored texel values (read from the executables, static). Where the
/// copy cannot be built (a format not decoded here, a filled or cropped picture) the generic tint stays.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct GuiImageDisplayTint(pub [f32; 3]);

/// An authored crop in texture pixels for a single static picture.
#[derive(Component)]
pub struct GuiAtlasCrop(pub [f32; 4]);

fn table_path(name: &str) -> Option<String> {
    let path = sta_vfs::normalize(name);
    let path = path.strip_prefix("sprites/").unwrap_or(&path);
    (!path.is_empty() && path.ends_with(".spr") && !path.contains("..")).then(|| format!("sprites/{path}"))
}

pub fn read_table(vfs: &sta_vfs::Vfs, path: &str) -> SpriteTable {
    SpriteTable::load(path, |name| {
        let path = table_path(name)?;
        vfs.read(&path).and_then(Result::ok)
    })
}

pub fn crop(sprite: &Sprite, size: UVec2) -> Option<Rect> {
    if size.x == 0 || size.y == 0 {
        return None;
    }
    let [x, y, w, h] = sprite.rect;
    let [rw, rh] = [
        sprite.reference[0].unwrap_or(size.x as f32),
        sprite.reference[1].unwrap_or(size.y as f32),
    ];
    if ![x, y, w, h, rw, rh].into_iter().all(f32::is_finite)
        || w <= 0.0 || h <= 0.0 || rw <= 0.0 || rh <= 0.0
    {
        return None;
    }
    // Roots samples through the far edge of a GUI sheet (measured). Keep the
    // full rectangle. Scale in f64 before converting to Bevy's texture pixels.
    let sx = f64::from(size.x) / f64::from(rw);
    let sy = f64::from(size.y) / f64::from(rh);
    let edges = [
        f64::from(x) * sx, f64::from(y) * sy,
        (f64::from(x) + f64::from(w)) * sx, (f64::from(y) + f64::from(h)) * sy,
    ];
    // Beyond this magnitude f32 cannot distinguish neighbouring texels.
    if edges.iter().any(|v| v.abs() > (1_u32 << 24) as f64) {
        return None;
    }
    let [left, top, right, bottom] = edges.map(|v| v as f32);
    (right > left && bottom > top).then(|| Rect::new(left, top, right, bottom))
}

pub fn page(
    sprite: &Sprite,
    sampling: GuiImageSampling,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    formats: CompressedImageFormats,
) -> Option<(Handle<Image>, UVec2)> {
    page_tinted(sprite, sampling, vfs, cache, images, formats, None, AlphaRule::Blended)
}

/// [`page`] for art the interface draws in 2D: its alpha as its material takes it in the mounted game
/// ([`interface_alpha`]), a cut picture unsmoothed.
pub fn interface_page(
    sprite: &Sprite,
    sampling: GuiImageSampling,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    formats: CompressedImageFormats,
) -> Option<(Handle<Image>, UVec2)> {
    let rule = alpha_rule(sprite, vfs, cache);
    page_tinted(sprite, sampling, vfs, cache, images, formats, None, rule)
}

/// [`page`], optionally multiplied in display space (decoded pages only: `None` for a format that is not
/// decoded to CPU pixels here, so the caller keeps the plain picture).
#[allow(clippy::too_many_arguments)]
fn page_tinted(
    sprite: &Sprite,
    sampling: GuiImageSampling,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    formats: CompressedImageFormats,
    tint: Option<[f32; 3]>,
    rule: AlphaRule,
) -> Option<(Handle<Image>, UVec2)> {
    let key_colour = match sprite.skip {
        Skip::Colour(c) => Some(c),
        Skip::Unset | Skip::Off => None,
    };
    // Smoothed interface art is cut at the plain edges of its rectangle, as in the originals: an edge takes in some of
    // the cell beside it, and at the edge of the page some of the opposite one (the former measured in Roots, the
    // latter from the textures' repeat, read from the executable, static).
    let smooth = smoothed(sprite, vfs, cache);
    let sampling = match rule {
        _ if smooth => GuiImageSampling::Linear,
        AlphaRule::Cut => GuiImageSampling::Nearest, // See [`sampling_of`].
        AlphaRule::Blended | AlphaRule::Solid => sampling,
    };
    // A picture that moves may leave its page, which repeats.
    let wraps = |size| if smooth || !sprite.anims.is_empty() { [true; 2] } else { wrapped_axes(sprite, size) };
    let key = (sprite.texture.to_ascii_lowercase(), key_colour, rule, sampling, tint.and_then(tint_key));
    if let Some(found) = cache.pages.get(&key) {
        let page = found.as_ref()?;
        if let Some(handle) = page.handles.get(&wraps(page.size)) {
            return Some((handle.clone(), page.size));
        }
    }
    let result = (|| {
        let (path, format) = sta_assets::find_texture(vfs, &sprite.texture)?;
        let decoded = if has_levels(sprite, format, vfs, cache) {
            sta_assets::read(vfs, &path).ok().and_then(|data| sta_assets::dds::complete_levels(&data).ok())
        } else {
            sta_assets::decode_rgba(vfs, &path, format).ok().map(|page| vec![page])
        };
        let mut image = if let Some(mut levels) = decoded {
            for level in &mut levels {
                settle_alpha(&mut level.pixels, key_colour, rule);
                if let Some(k) = tint {
                    display_multiply(&mut level.pixels, k);
                }
            }
            super::textures::upload(&levels, true)
        } else {
            // Bevy handles PNG/KTX2. Colour-keyed pages need CPU pixels, so
            // unsupported keyed formats deliberately fall back to the label.
            if key_colour.is_some() || tint.is_some() {
                return None;
            }
            let ext = match format {
                sta_assets::TextureFormat::Png => "png",
                sta_assets::TextureFormat::Ktx2 => "ktx2",
                _ => return None,
            };
            let bytes = vfs.read(&path)?.ok()?;
            let mut image = Image::from_buffer(
                &bytes,
                ImageType::Extension(ext),
                formats,
                true,
                sampling.sampler(),
                RenderAssetUsages::RENDER_WORLD,
            )
            .ok()?;
            // A PNG stands for the picture it replaces. A compressed KTX2 page keeps its alpha.
            if rule != AlphaRule::Blended && image.texture_descriptor.format == TextureFormat::Rgba8UnormSrgb
                && let Some(data) = image.data.as_mut()
            {
                settle_alpha(data, None, rule);
            }
            image
        };
        image.sampler = sampling.sampler();
        let size = UVec2::new(
            image.texture_descriptor.size.width,
            image.texture_descriptor.size.height,
        );
        if size.x == 0 || size.y == 0 {
            return None;
        }
        let wrap = wraps(size);
        let sampler = image.sampler.get_or_init_descriptor();
        if wrap[0] {
            sampler.address_mode_u = ImageAddressMode::Repeat;
        }
        if wrap[1] {
            sampler.address_mode_v = ImageAddressMode::Repeat;
        }
        Some((images.add(image), size, wrap))
    })();
    let Some((handle, size, wrap)) = result else {
        cache.pages.entry(key).or_insert(None);
        return None;
    };
    let page = cache.pages.entry(key).or_default().get_or_insert_with(|| AtlasPage {
        size,
        handles: HashMap::new(),
    });
    page.handles.insert(wrap, handle.clone());
    Some((handle, size))
}

/// The tables in the order a name is looked up: the race's table, then the common one. Every game
/// reads the common table first and the race's table after it into one list, and finds the
/// definition read last, so the race's definition wins where both define a name (Armada II,
/// Roots and Armada I: measured; Fleet Operations 4: measured on one button; 3.x: Armada II's code,
/// no change found in the hook library, static). The race key
/// `interfaceSpritesOverrideGlobal` of earlier STA64 versions is accepted and changes nothing.
fn table_order<'a>(selected: Option<&'a SpriteTable>, global: Option<&'a SpriteTable>) -> [Option<&'a SpriteTable>; 2] {
    [selected, global]
}

/// The table a [`GuiSkin`] names, as a path in the mount.
pub fn skin_path(skin: Option<&GuiSkin>) -> Option<String> {
    skin.and_then(|s| s.table.as_deref()).and_then(table_path)
}

/// The interface's one list of a match, for users outside [`paint`] (the objectives panel, the bridge, the marks over
/// units): the local race's table and the common one, looked up in [`table_order`]. The originals look their marks,
/// the objectives panel and the bridge up in the same list as the HUD (read from the executables, static; for
/// Armada I the list itself, not each user of it).
pub struct InterfaceTables {
    race: Option<SpriteTable>,
    common: SpriteTable,
}

impl InterfaceTables {
    /// Read the tables of `vfs`; `race` is the race's table ([`skin_path`]).
    pub fn read(vfs: &sta_vfs::Vfs, race: Option<&str>) -> Self {
        InterfaceTables { race: race.map(|path| read_table(vfs, path)), common: read_table(vfs, "sprites/gui_global.spr") }
    }

    /// The sprite `name`: the race's definition, else the common one.
    pub fn sprite(&self, name: &str) -> Option<&Sprite> {
        table_order(self.race.as_ref(), Some(&self.common)).into_iter().flatten().find_map(|table| table.sprite(name))
    }

    /// The animation `id`, looked up as a sprite is.
    pub fn animation(&self, id: &str) -> Option<&sta_assets::a2fmt::spr::Animation> {
        table_order(self.race.as_ref(), Some(&self.common)).into_iter().flatten().find_map(|table| table.animation(id))
    }
}

/// The sprites of the candidate `names`, best first. The tables are one list in the originals, so a name is
/// looked for in both of them before the next name is tried.
fn ordered_sprites(
    names: &[String],
    selected: Option<&SpriteTable>,
    global: Option<&SpriteTable>,
) -> Vec<Sprite> {
    let tables = table_order(selected, global);
    names.iter().flat_map(|name| tables.into_iter().flatten().filter_map(move |table| table.sprite(name))).cloned().collect()
}

/// As [`ordered_sprites`] for frame `frame` of each name: `<name>.<frame>` in both tables, then, for the first
/// frame, the bare name in both.
fn frame_sprites(
    names: &[String],
    frame: usize,
    selected: Option<&SpriteTable>,
    global: Option<&SpriteTable>,
) -> Vec<Sprite> {
    let suffix = format!(".{frame}");
    let mut entries = Vec::new();
    for name in names {
        let numbered = name.ends_with(&suffix);
        entries.push(if numbered { name.clone() } else { format!("{name}{suffix}") });
        if frame == 0 && !numbered {
            entries.push(name.clone());
        }
    }
    ordered_sprites(&entries, selected, global)
}

#[allow(clippy::too_many_arguments)]
fn art(
    names: &[String],
    frame: usize,
    source: GuiImageSource,
    button: bool,
    sampling: GuiImageSampling,
    shared: Option<&SpriteTable>,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    formats: CompressedImageFormats,
) -> Option<(Handle<Image>, Rect)> {
    art_tinted(names, frame, source, button, sampling, shared, vfs, cache, images, formats, None)
}

#[allow(clippy::too_many_arguments)]
fn art_tinted(
    names: &[String],
    frame: usize,
    source: GuiImageSource,
    button: bool,
    sampling: GuiImageSampling,
    shared: Option<&SpriteTable>,
    vfs: &sta_vfs::Vfs,
    cache: &mut GuiSprites,
    images: &mut Assets<Image>,
    formats: CompressedImageFormats,
    tint: Option<[f32; 3]>,
) -> Option<(Handle<Image>, Rect)> {
    let key = (names.to_vec(), frame, source, button, sampling, tint.and_then(tint_key));
    let seconds = cache.seconds;
    let now = move |found: &ResolvedArt| {
        found.as_ref().map(|(handle, rect, motion)| {
            let shift = motion.as_ref().map_or(Vec2::ZERO, |(motion, size)| motion.shift(seconds, *size));
            (handle.clone(), Rect { min: rect.min + shift, max: rect.max + shift })
        })
    };
    if let Some(found) = cache.resolved.get(&key) {
        return now(found);
    }
    let candidates = match source {
        GuiImageSource::Gui if button => ordered_sprites(names, cache.selected.as_ref(), cache.global.as_ref()),
        GuiImageSource::Gui => frame_sprites(names, frame, cache.selected.as_ref(), cache.global.as_ref()),
        GuiImageSource::SharedSprites => frame_sprites(names, frame, shared, None),
    };
    let mut found = None;
    for sprite in candidates {
        let rule = alpha_rule(&sprite, vfs, cache);
        let Some((handle, size)) = page_tinted(&sprite, sampling, vfs, cache, images, formats, tint, rule) else {
            continue;
        };
        if let Some(rect) = crop(&sprite, size) {
            let shared = (source == GuiImageSource::SharedSprites).then_some(shared).flatten();
            found = Some((handle, rect, cache.motion(&sprite, shared).map(|motion| (motion, size))));
            break;
        }
    }
    let shown = now(&found);
    cache.resolved.insert(key, found);
    shown
}

/// Which of the button names have no picture in the race table `table` and the global one of a mounted install (for
/// tests).
pub fn without_art(vfs: &sta_vfs::Vfs, table: Option<&str>, buttons: &[Vec<String>]) -> Vec<bool> {
    let mut cache = GuiSprites {
        selected: table.and_then(table_path).map(|path| read_table(vfs, &path)),
        global: Some(read_table(vfs, "sprites/gui_global.spr")),
        ..default()
    };
    let mut images = Assets::<Image>::default();
    buttons.iter().map(|names| art(names, 0, GuiImageSource::Gui, true, GuiImageSampling::Nearest, None,
        vfs, &mut cache, &mut images, CompressedImageFormats::empty()).is_none()).collect()
}

/// Paint after widget state/background systems. Deferred image insertion is
/// flushed by Bevy at the end of the chained HUD systems.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn paint(
    mut commands: Commands,
    mounted: Option<Res<Mounted>>,
    skin: Option<Res<GuiSkin>>,
    sprites: Option<ResMut<GuiSprites>>,
    images: Option<ResMut<Assets<Image>>>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    shared: Option<Res<crate::render::sprites::SpriteTables>>,
    clock: crate::render::sprites::SpriteClock,
    mut buttons: Query<
        (
            Entity,
            &GuiButton,
            &WidgetState,
            Option<&GuiButtonColors>,
            Option<&GuiActive>,
            Option<&mut ImageNode>,
            Option<&Children>,
            Option<&mut BackgroundColor>,
            Option<&DisplayTint>,
            (Option<&RechargeFill>, Option<&RechargeArt>, Has<BlankWithoutArt>),
        ),
        (With<UiButton>, Without<GuiImage>),
    >,
    mut panels: Query<
        (Entity, &GuiImage, Option<&GuiAtlasCrop>, Option<&mut ImageNode>, Option<&mut BackgroundColor>, Option<&GuiImageFallbackColor>,
            (Option<&PictureFill>, Option<&PictureFillArt>, Option<&GuiImageDisplayTint>)),
        Without<GuiButton>,
    >,
    mut labels: Query<&mut Visibility, With<GuiButtonLabel>>,
) {
    let (Some(mut sprites), Some(mut images)) = (sprites, images) else {
        for (entity, _, _, _, _, image, children, _, _, _) in &mut buttons {
            if image.is_some() {
                commands.entity(entity).remove::<ImageNode>();
            }
            if let Some(children) = children {
                for child in children.iter() {
                    if let Ok(mut visibility) = labels.get_mut(child) {
                        *visibility = Visibility::Inherited;
                    }
                }
            }
        }
        for (entity, _, _, image, background, fallback, _) in &mut panels {
            if image.is_some() {
                commands.entity(entity).remove::<ImageNode>();
            }
            if let (Some(mut background), Some(fallback)) = (background, fallback) {
                background.0 = fallback.0;
            }
        }
        return;
    };
    sprites.seconds = clock.seconds();
    let selected_path = skin_path(skin.as_deref());
    let reload = !sprites.loaded
        || mounted.as_ref().is_some_and(|m| m.is_changed())
        || skin.as_ref().is_some_and(|s| s.is_changed())
        || shared.as_ref().is_some_and(|s| s.is_changed())
        || sprites.selected_path != selected_path;
    if reload {
        sprites.pages.clear();
        sprites.cpu_pages.clear();
        sprites.generation = sprites.generation.wrapping_add(1);
        sprites.resolved.clear();
        sprites.selected_path = selected_path.clone();
        sprites.profile = None;
        sprites.interface_smoothed = None;
        sprites.selected = mounted
            .as_ref()
            .and_then(|m| selected_path.as_deref().map(|p| read_table(&m.0, p)));
        sprites.global = mounted.as_ref().map(|m| read_table(&m.0, "sprites/gui_global.spr"));
        sprites.loaded = true;
    }
    let has_sources = mounted.is_some() && skin.is_some();
    let formats = device
        .as_ref()
        .map(|d| CompressedImageFormats::from_features(d.features()))
        .unwrap_or_else(CompressedImageFormats::empty);
    if !has_sources {
        sprites.pages.clear();
        sprites.cpu_pages.clear();
        sprites.generation = sprites.generation.wrapping_add(1);
        sprites.resolved.clear();
        sprites.interface_smoothed = None;
        sprites.selected = None;
        sprites.global = None;
        sprites.profile = None;
        sprites.loaded = false;
    }
    for (entity, button, state, colors, active, image, children, background, display_tint, (fill, held, blank)) in &mut buttons {
        // A display-space tint draws a pre-multiplied copy with a white tint; where that copy cannot be
        // built, the plain picture keeps the generic tint.
        let factors = display_tint.map(|t| t.factors(*state, active.is_some_and(|a| a.0)));
        let fill = fill.and_then(|f| f.0).filter(|_| *state != WidgetState::Disabled);
        let mut copy = None;
        if has_sources && let (Some(k), Some(f)) = (factors, fill) {
            copy = recharge_art(entity, &button.names, k, f, held, &mounted.as_ref().unwrap().0, &mut sprites, &mut images, &mut commands);
        }
        if copy.is_none() && has_sources && let Some(k) = factors {
            copy = art_tinted(&button.names, 0, GuiImageSource::Gui, true, GuiImageSampling::Nearest, None,
                &mounted.as_ref().unwrap().0, &mut sprites, &mut images, formats, Some(k));
        }
        let found = if copy.is_some() {
            copy.clone()
        } else if has_sources {
            art(&button.names, 0, GuiImageSource::Gui, true, GuiImageSampling::Nearest, None,
                &mounted.as_ref().unwrap().0, &mut sprites, &mut images, formats)
        } else {
            None
        };
        if let Some((handle, rect)) = &found {
            let default_colors = GuiButtonColors::default();
            let colors = colors.unwrap_or(&default_colors);
            let node = ImageNode {
                image: handle.clone(),
                rect: Some(*rect),
                image_mode: bevy::ui::widget::NodeImageMode::Stretch,
                color: if copy.is_some() { Color::WHITE } else { match state {
                    WidgetState::Normal if active.is_some_and(|a| a.0) => colors.active,
                    WidgetState::Normal => colors.normal,
                    WidgetState::Hovered => colors.hovered,
                    WidgetState::Pressed => colors.pressed,
                    WidgetState::Disabled => colors.disabled,
                } },
                ..default()
            };
            if let Some(mut image) = image {
                if image.image != node.image || image.rect != node.rect || image.color != node.color || image.image_mode != node.image_mode {
                    *image = node;
                }
            } else {
                commands.entity(entity).insert(node);
            }
            if let Some(mut background) = background
                && background.0 != Color::NONE
            {
                background.0 = Color::NONE;
            }
        } else {
            if image.is_some() {
                commands.entity(entity).remove::<ImageNode>();
            }
            // The widget painter fills the face again every frame.
            if blank && has_sources && let Some(mut background) = background && background.0 != Color::NONE
                && ordered_sprites(&button.names, sprites.selected.as_ref(), sprites.global.as_ref()).is_empty()
            {
                background.0 = Color::NONE;
            }
        }
        if let Some(children) = children {
            let want = if found.is_some() && !button.keep_label { Visibility::Hidden } else { Visibility::Inherited };
            for child in children.iter() {
                if let Ok(mut visibility) = labels.get_mut(child)
                    && *visibility != want
                {
                    *visibility = want;
                }
            }
        }
    }
    for (entity, panel, atlas_crop, image, background, fallback, (fill, held, display)) in &mut panels {
        let filled = fill.and_then(|fill| fill.0).filter(|_| has_sources).and_then(|fill| {
            picture_fill::art(entity, &panel.names, panel.sampling, fill, held, &mounted.as_ref()?.0, &mut sprites, &mut images, &mut commands)
        });
        let color = if filled.is_some() { Color::WHITE } else { panel.color };
        let source = match panel.source {
            GuiImageSource::Gui if has_sources => Some((panel.source, None)),
            GuiImageSource::SharedSprites if mounted.is_some() =>
                shared.as_ref().map(|table| (GuiImageSource::SharedSprites, Some(table.0.as_ref()))),
            _ => None,
        };
        let mut display_copy = false;
        let found = if filled.is_some() {
            filled
        } else if let Some(atlas_crop) = atlas_crop {
            mounted.as_ref().and_then(|mounted| {
                let name = panel.names.first()?;
                let mut sprite = frame_sprites(&panel.names, panel.frame, sprites.selected.as_ref(), sprites.global.as_ref())
                    .into_iter().next().unwrap_or_else(|| Sprite {
                        name: name.clone(), texture: name.clone(), rect: atlas_crop.0,
                        // No table names it, so no material hides its alpha.
                        reference: [None; 2], material: "alpha".into(), skip: Skip::Unset, anims: Vec::new(),
                        origin: None, cursor: false, chromakey: false, snap_to_pixel: false,
                        tile_u: false, other_flags: Vec::new(),
                    });
                sprite.rect = atlas_crop.0;
                sprite.reference = [None; 2];
                let rule = alpha_rule(&sprite, &mounted.0, &mut sprites);
                let (handle, size) = page_tinted(&sprite, panel.sampling, &mounted.0, &mut sprites, &mut images, formats, None, rule)?;
                // This is an explicit pixel crop of a GUI picture, not an SPR entry.
                let rect = crop(&sprite, size)?;
                (rect.min.cmpge(Vec2::ZERO).all() && rect.max.cmple(size.as_vec2()).all())
                    .then_some((handle, rect))
            })
        } else {
            source.and_then(|(source, table)| {
                let vfs = &mounted.as_ref().unwrap().0;
                if let Some(tint) = display
                    && let Some(copy) = art_tinted(&panel.names, panel.frame, source, false, panel.sampling, table,
                        vfs, &mut sprites, &mut images, formats, Some(tint.0))
                {
                    display_copy = true;
                    return Some(copy);
                }
                art(&panel.names, panel.frame, source, false, panel.sampling, table, vfs, &mut sprites, &mut images, formats)
            })
        };
        // The copy carries the colour already; only the alpha is left to the tint.
        let color = if display_copy { Color::WHITE.with_alpha(panel.color.alpha()) } else { color };
        if let Some((handle, rect)) = found {
            let rect = panel.region.map_or(rect, |region| {
                Rect::from_corners(rect.min + region.min * rect.size(), rect.min + region.max * rect.size())
            });
            let node = ImageNode { image: handle, rect: Some(rect), color, image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() };
            if let Some(mut image) = image {
                if image.image != node.image || image.rect != node.rect || image.color != node.color || image.image_mode != node.image_mode {
                    *image = node;
                }
            } else {
                commands.entity(entity).insert(node);
            }
            if let Some(mut background) = background {
                if fallback.is_none() {
                    commands.entity(entity).insert(GuiImageFallbackColor(background.0));
                }
                if background.0 != Color::NONE {
                    background.0 = Color::NONE;
                }
            }
        } else {
            if image.is_some() {
                commands.entity(entity).remove::<ImageNode>();
            }
            if let (Some(mut background), Some(fallback)) = (background, fallback)
                && background.0 != fallback.0
            {
                background.0 = fallback.0;
            }
        }
    }
}

#[cfg(test)]
#[path = "gui_motion_tests.rs"]
mod motion_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn display_multiply_scales_each_channel_in_display_values_clamps_at_white_and_keeps_alpha() {
        let k = [1.5, 0.5, 0.8];
        // 200 * 1.5 = 300 clamps; 100 * 0.5 = 50; 0 stays 0; alpha untouched.
        let mut px = [200, 100, 0, 77, 10, 10, 10, 255];
        display_multiply(&mut px, k);
        // A dark texel: 15, 5, 8.
        assert_eq!(px, [255, 50, 0, 77, 15, 5, 8, 255]);
        let mut unit = [1, 2, 3, 4];
        display_multiply(&mut unit, [1.0; 3]);
        assert_eq!(unit, [1, 2, 3, 4]);
    }

    /// The sweep starts at the top centre and turns counterclockwise on screen: through the left edge at a
    /// quarter, the bottom at a half, the right edge at three quarters.
    #[test]
    fn the_recharge_sweep_turns_from_the_top_towards_the_left() {
        let (top_left, bottom_left, bottom_right, top_right) = ((0.25, 0.25), (0.25, 0.75), (0.75, 0.75), (0.75, 0.25));
        let inside = |(u, v): (f32, f32), f| in_sweep(u, v, f);
        assert!(inside(top_left, 0.25) && !inside(bottom_left, 0.25) && !inside(top_right, 0.25));
        assert!(inside(bottom_left, 0.5) && !inside(bottom_right, 0.5));
        assert!(inside(bottom_right, 0.75) && !inside(top_right, 0.75));
        assert!(inside(top_right, 0.99));
        assert!(!inside(top_left, 0.0) && !inside(top_right, 0.0));
        // The angle is the face's own: on a wide face the top-left corner is still an eighth of a turn.
        assert!(inside((0.01, 0.01), 0.126) && !inside((0.01, 0.01), 0.124));
    }

    /// Outside the sweep the face is at half its colour, inside at the full colour.
    #[test]
    fn the_recharge_composite_draws_half_colour_outside_the_sweep() {
        // A 2 by 2 white face, alpha kept: at a quarter turn only the top-left texel is in the sweep.
        let mut px = [200u8, 200, 200, 255].repeat(4);
        sweep_composite(&mut px, 2, 2, [1.0, 0.5, 1.0], 0.25);
        assert_eq!(&px[0..4], &[200, 100, 200, 255]);
        for texel in px[4..].chunks_exact(4) {
            assert_eq!(texel, &[100, 50, 100, 255]);
        }
    }

    /// A mount of a game by `profile` whose common table is `table`, with a 2 by 1 picture of 32 bits in
    /// `textures/rgb/atlas.tga`: one clear texel, one faint one.
    fn clear_art_app(name: &str, profile: &str, table: &str) -> (App, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("sta64-{name}-{profile}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("Data");
        fs::create_dir_all(data.join("sprites")).unwrap();
        fs::create_dir_all(data.join("textures/rgb")).unwrap();
        fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
        fs::write(data.join("sprites/gui_global.spr"), table).unwrap();
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 2, 1, 32, 8);
        tga.extend_from_slice(&[40, 100, 150, 0, 60, 120, 200, 80]);
        fs::write(data.join("textures/rgb/atlas.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::from_name(profile).unwrap());
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>().init_resource::<GuiSprites>().init_resource::<GuiSkin>()
            .insert_resource(Mounted(vfs)).add_systems(Update, paint);
        (app, root)
    }

    fn shown_alphas(app: &App, entity: Entity) -> Vec<u8> {
        let node = app.world().get::<ImageNode>(entity).unwrap();
        let image = app.world().resource::<Assets<Image>>().get(&node.image).unwrap();
        image.data.as_ref().unwrap().chunks_exact(4).map(|px| px[3]).collect()
    }

    /// `default` (also unnamed) and `opaque` art covers its rectangle in the games whose material ignores the alpha,
    /// however it is drawn; a colour key still cuts, and blended materials and our own content keep the alpha.
    /// Armada I's `interface` is cut: the faint texel goes.
    #[test]
    fn interface_art_ignores_its_alpha_where_the_games_material_does() {
        const TABLE: &str = "implicit atlas 0 0 2 1\n@tmaterial=default\nface atlas 0 0 2 1\n@tmaterial=opaque\nsolid atlas 0 0 2 1\n\
            @tmaterial=interface\nsoft atlas 0 0 2 1\n@tmaterial=default\n@skip=(150,100,40)\nkeyed atlas 0 0 2 1\n";
        for (profile, default, opaque) in [
            ("sta1-classic", true, false), ("sta2-classic", true, true), ("fo3", true, true),
            ("fleetops4", true, true), ("fo4", true, true), ("native", false, false),
        ] {
            let (mut app, root) = clear_art_app("interface-alpha", profile, TABLE);
            let ones = DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [1.0; 3] };
            let half = picture_fill::Fill { part: picture_fill::FillPart::Left, share: 0.5, inside: [1.0; 3], outside: [0.5; 3] };
            let mut expected = Vec::new();
            let cut = profile == "sta1-classic";
            for (name, ignored) in [("implicit", default), ("face", default), ("solid", opaque), ("soft", false)] {
                let alphas = if ignored { [255, 255] } else if cut && name == "soft" { [0, 0] } else { [0, 80] };
                let button = || (UiButton, WidgetState::Normal, GuiButton { names: vec![name.into()], keep_label: false });
                let world = app.world_mut();
                for (what, entity) in [
                    ("button", world.spawn(button()).id()),
                    ("tinted button", world.spawn((button(), ones)).id()),
                    ("recharging button", world.spawn((button(), ones, RechargeFill(Some(0.5)))).id()),
                    ("picture", world.spawn(GuiImage::new(name)).id()),
                    ("tinted picture", world.spawn((GuiImage::new(name), GuiImageDisplayTint([1.0; 3]))).id()),
                    ("filled picture", world.spawn((GuiImage::new(name), PictureFill(Some(half)))).id()),
                    ("crop", world.spawn((GuiImage::new(name), GuiAtlasCrop([0.0, 0.0, 2.0, 1.0]))).id()),
                ] {
                    expected.push((format!("{profile}: {name}, {what}"), entity, alphas));
                }
            }
            let keyed = app.world_mut().spawn(GuiImage::new("keyed")).id();
            expected.push((format!("{profile}: colour key"), keyed, if default { [0, 255] } else { [0, 80] }));
            let no_entry = app.world_mut().spawn((GuiImage::new("atlas"), GuiAtlasCrop([0.0, 0.0, 2.0, 1.0]))).id();
            expected.push((format!("{profile}: a picture no table names"), no_entry, [0, 80]));
            app.update();
            for (what, entity, alphas) in expected {
                assert_eq!(shown_alphas(&app, entity), alphas, "{what}");
            }
            fs::remove_dir_all(root).unwrap();
        }
    }

    /// Armada I draws `interface` art without blending and with the alpha test: texels from half up at full strength
    /// with their own colour, the rest not at all, and never smoothed, whoever draws it. Every other game blends it.
    #[test]
    fn armada_one_cuts_interface_art_at_half_alpha_and_keeps_the_rest_whole() {
        const RAMP: [u8; 5] = [0, 100, 127, 128, 255];
        for (profile, alphas) in [
            ("sta1-classic", [0, 0, 0, 255, 255]), ("sta2-classic", RAMP), ("fo3", RAMP), ("fleetops4", RAMP), ("fo4", RAMP), ("native", RAMP),
        ] {
            let (mut app, root) = clear_art_app("interface-cut", profile, "@tmaterial=interface
ramp ramp 0 0 5 1
@tmaterial=alpha
plain ramp 0 0 5 1
");
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16], tga[17]) = (2, 5, 1, 32, 8);
            tga.extend(RAMP.iter().flat_map(|&a| [40, 100, 150, a]));
            fs::write(root.join("Data/textures/rgb/ramp.tga"), tga).unwrap();
            app.insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()));
            let ones = DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [1.0; 3] };
            let half = picture_fill::Fill { part: picture_fill::FillPart::Left, share: 1.0, inside: [1.0; 3], outside: [0.5; 3] };
            let button = || (UiButton, WidgetState::Normal, GuiButton { names: vec!["ramp".into()], keep_label: false });
            let world = app.world_mut();
            let users = [
                ("button", world.spawn(button()).id()),
                ("recharging button", world.spawn((button(), ones, RechargeFill(Some(0.5)))).id()),
                ("picture", world.spawn(GuiImage::new("ramp")).id()),
                ("picture asked smooth", world.spawn(GuiImage::new("ramp").with_sampling(GuiImageSampling::Linear)).id()),
                ("filled picture", world.spawn((GuiImage::new("ramp").with_sampling(GuiImageSampling::Linear), PictureFill(Some(half)))).id()),
                ("crop", world.spawn((GuiImage::new("ramp"), GuiAtlasCrop([0.0, 0.0, 5.0, 1.0]))).id()),
            ];
            let plain = world.spawn(GuiImage::new("plain").with_sampling(GuiImageSampling::Linear)).id();
            app.update();
            let linear = |entity| {
                let image = app.world().get::<ImageNode>(entity).unwrap().image.clone();
                let mut sampler = app.world().resource::<Assets<Image>>().get(&image).unwrap().sampler.clone();
                sampler.get_or_init_descriptor().mag_filter == bevy::image::ImageFilterMode::Linear
            };
            for (what, entity) in users {
                assert_eq!(shown_alphas(&app, entity), alphas, "{profile}: {what}");
                if profile == "sta1-classic" {
                    assert!(!linear(entity), "{profile}: {what} is not smoothed");
                }
                if what == "picture asked smooth" {
                    assert_eq!(linear(entity), profile != "sta1-classic", "{profile}: {what}");
                    let node = app.world().get::<ImageNode>(entity).unwrap();
                    let image = app.world().resource::<Assets<Image>>().get(&node.image).unwrap();
                    assert!(image.data.as_ref().unwrap().chunks_exact(4).all(|px| px[..3] == [150, 100, 40]), "{profile}: the colour is kept");
                }
            }
            assert_eq!(shown_alphas(&app, plain), RAMP, "{profile}: a blended material keeps its alpha");
            assert!(linear(plain), "{profile}: a blended picture keeps the filter asked for");
            fs::remove_dir_all(root).unwrap();
        }
    }

    /// A PNG that replaces such a picture is solid too.
    #[test]
    fn a_png_under_the_default_material_ignores_its_alpha() {
        for (profile, alphas) in [("sta2-classic", [255, 255]), ("native", [0, 80])] {
            let (mut app, root) = clear_art_app("interface-png", profile, "face sheet 0 0 2 1\n");
            let image = Image::new(Extent3d { width: 2, height: 1, depth_or_array_layers: 1 }, TextureDimension::D2,
                vec![150, 100, 40, 0, 200, 120, 60, 80], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
            image.try_into_dynamic().unwrap().save(root.join("Data/textures/rgb/sheet.png")).unwrap();
            // A mount lists its files when it is made.
            app.insert_resource(Mounted(sta_vfs::Vfs::mount_install(&root, None).unwrap()));
            let face = app.world_mut().spawn(GuiImage::new("face")).id();
            app.update();
            assert_eq!(shown_alphas(&app, face), alphas, "{profile}");
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn a_display_tint_button_draws_a_premultiplied_copy_by_state_in_the_original_order_and_no_other_button_changes() {
        let root = std::env::temp_dir().join(format!("sta64-display-tint-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("Data");
        fs::create_dir_all(data.join("sprites")).unwrap();
        fs::create_dir_all(data.join("textures/rgb")).unwrap();
        fs::write(data.join("sprites/gui_global.spr"), b"face face 0 0 2 2\n").unwrap();
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 2;
        tga[14] = 2;
        tga[16] = 24;
        for _ in 0..4 {
            tga.extend_from_slice(&[40, 100, 150]); // blue, green, red
        }
        fs::write(data.join("textures/rgb/face.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<GuiSprites>()
            .insert_resource(GuiSkin { table: None })
            .insert_resource(Mounted(vfs))
            .add_systems(Update, paint);
        let tint = DisplayTint { normal: [0.5, 0.75, 1.0], hovered: [1.25, 0.5, 0.8], pressed: [1.5, 1.0, 0.5], active: [0.2, 1.0, 2.0], disabled: [1.0, 0.5, 0.0] };
        let spawn = |app: &mut App, with: bool| {
            let mut e = app.world_mut().spawn((UiButton, WidgetState::Normal, GuiButton { names: vec!["face".into()], keep_label: false }, Node::default(), BackgroundColor(Color::WHITE)));
            if with {
                e.insert(tint);
            }
            e.id()
        };
        let (tinted, plain) = (spawn(&mut app, true), spawn(&mut app, false));
        let pixel = |app: &App, e: Entity| {
            let node = app.world().get::<ImageNode>(e).unwrap();
            (app.world().resource::<Assets<Image>>().get(&node.image).unwrap().data.as_ref().unwrap()[..3].to_vec(), node.color)
        };
        app.update();
        assert_eq!(pixel(&app, tinted), (vec![75, 75, 40], Color::WHITE), "normal: multiplied by its colour");
        assert_eq!(pixel(&app, plain).0, vec![150, 100, 40], "normal: a button without the component keeps the picture");
        for (state, expect) in [(WidgetState::Hovered, [188, 50, 32]), (WidgetState::Pressed, [225, 100, 20])] {
            *app.world_mut().get_mut::<WidgetState>(tinted).unwrap() = state;
            *app.world_mut().get_mut::<WidgetState>(plain).unwrap() = state;
            app.update();
            assert_eq!(pixel(&app, tinted), (expect.to_vec(), Color::WHITE), "{state:?}: multiplied in display values, white tint");
            let (data, colour) = pixel(&app, plain);
            assert_eq!(data, vec![150, 100, 40], "{state:?}: a button without the component keeps the picture");
            assert_ne!(colour, Color::WHITE, "{state:?}: and the generic tint");
        }
        // An armed button takes the active colour, hovered or not; pressed and disabled still come first.
        app.world_mut().entity_mut(tinted).insert(GuiActive(true));
        for (state, expect) in [(WidgetState::Normal, [30, 100, 80]), (WidgetState::Hovered, [30, 100, 80]), (WidgetState::Pressed, [225, 100, 20]), (WidgetState::Disabled, [150, 50, 0])] {
            *app.world_mut().get_mut::<WidgetState>(tinted).unwrap() = state;
            app.update();
            assert_eq!(pixel(&app, tinted), (expect.to_vec(), Color::WHITE), "armed, {state:?}");
        }
        app.world_mut().entity_mut(tinted).insert(GuiActive(false));
        app.update();
        assert_eq!(pixel(&app, tinted), (vec![150, 50, 0], Color::WHITE), "disabled: multiplied by its colour");
        let _ = fs::remove_dir_all(&root);
    }

    /// A static picture with a display tint draws a copy multiplied in display values, white at its colour's alpha;
    /// one without keeps the picture and its colour as the generic tint.
    #[test]
    fn a_display_tint_picture_draws_a_premultiplied_copy_and_keeps_only_the_alpha_as_tint() {
        let root = std::env::temp_dir().join(format!("sta64-display-tint-picture-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("Data");
        fs::create_dir_all(data.join("sprites")).unwrap();
        fs::create_dir_all(data.join("textures/rgb")).unwrap();
        fs::write(data.join("sprites/gui_global.spr"), b"frame frame 0 0 2 2\n").unwrap();
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 2;
        tga[14] = 2;
        tga[16] = 24;
        for _ in 0..4 {
            tga.extend_from_slice(&[40, 100, 150]); // blue, green, red
        }
        fs::write(data.join("textures/rgb/frame.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<GuiSprites>()
            .insert_resource(GuiSkin { table: None })
            .insert_resource(Mounted(vfs))
            .add_systems(Update, paint);
        let colour = Color::srgba(0.5, 0.75, 1.0, 0.5);
        let tinted = app.world_mut().spawn((GuiImage::new("frame").with_color(colour), GuiImageDisplayTint([0.5, 0.75, 1.0]))).id();
        let plain = app.world_mut().spawn(GuiImage::new("frame").with_color(colour)).id();
        let pixel = |app: &App, e: Entity| {
            let node = app.world().get::<ImageNode>(e).unwrap();
            (app.world().resource::<Assets<Image>>().get(&node.image).unwrap().data.as_ref().unwrap()[..3].to_vec(), node.color)
        };
        app.update();
        assert_eq!(pixel(&app, tinted), (vec![75, 75, 40], Color::WHITE.with_alpha(0.5)), "multiplied in display values");
        assert_eq!(pixel(&app, plain), (vec![150, 100, 40], colour), "without the component: the generic tint");
        // The factors follow the component.
        app.world_mut().get_mut::<GuiImageDisplayTint>(tinted).unwrap().0 = [1.0, 0.5, 0.0];
        app.update();
        assert_eq!(pixel(&app, tinted).0, vec![150, 50, 0]);
        let _ = fs::remove_dir_all(&root);
    }

    /// A button with a recharge fill shows the face at half its state colour with the sweep at the full colour; a
    /// disabled one, or one without a fill, draws the face whole.
    #[test]
    fn a_recharge_fill_draws_the_sweep_over_a_half_colour_face() {
        let root = std::env::temp_dir().join(format!("sta64-recharge-fill-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let data = root.join("Data");
        fs::create_dir_all(data.join("sprites")).unwrap();
        fs::create_dir_all(data.join("textures/rgb")).unwrap();
        fs::write(data.join("sprites/gui_global.spr"), b"face face 0 0 2 2\n").unwrap();
        let mut tga = vec![0u8; 18];
        tga[2] = 2;
        tga[12] = 2;
        tga[14] = 2;
        tga[16] = 24;
        // Bottom-up rows of blue, green, red.
        for _ in 0..4 {
            tga.extend_from_slice(&[40, 100, 200]);
        }
        fs::write(data.join("textures/rgb/face.tga"), tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<GuiSprites>()
            .insert_resource(GuiSkin { table: None })
            .insert_resource(Mounted(vfs))
            .add_systems(Update, paint);
        let tint = DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [0.5; 3] };
        let button = app.world_mut().spawn((UiButton, WidgetState::Normal, GuiButton { names: vec!["face".into()], keep_label: false },
            Node::default(), BackgroundColor(Color::WHITE), tint, RechargeFill(Some(0.25)))).id();
        let texels = |app: &App| {
            let node = app.world().get::<ImageNode>(button).unwrap();
            let image = app.world().resource::<Assets<Image>>().get(&node.image).unwrap();
            let data = image.data.as_ref().unwrap();
            let rect = node.rect.unwrap();
            let width = image.texture_descriptor.size.width as usize;
            let at = |x: usize, y: usize| data[(y * width + x) * 4..][..3].to_vec();
            let (x0, y0) = (rect.min.x as usize, rect.min.y as usize);
            [at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1)]
        };
        app.update();
        let (full, half) = (vec![200, 100, 40], vec![100, 50, 20]);
        assert_eq!(texels(&app), [full.clone(), half.clone(), half.clone(), half.clone()], "a quarter turn: the top-left texel");
        app.world_mut().get_mut::<RechargeFill>(button).unwrap().0 = Some(0.5);
        app.update();
        assert_eq!(texels(&app), [full.clone(), half.clone(), full.clone(), half.clone()], "half a turn: the left column");
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Disabled;
        app.update();
        assert_eq!(texels(&app), [half.clone(), half.clone(), half.clone(), half.clone()], "disabled: the whole face in its own colour");
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Normal;
        app.world_mut().get_mut::<RechargeFill>(button).unwrap().0 = None;
        app.update();
        assert_eq!(texels(&app), [full.clone(), full.clone(), full.clone(), full], "no fill: the whole face");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crop_scales_each_axis_and_rejects_invalid_rectangles() {
        let mut sprite = SpriteTable::parse(b"@referenceWidth=100\n@referenceHeight=50\nbutton tex 10 5 20 10\n")
            .sprite("button")
            .unwrap()
            .clone();
        assert_eq!(
            crop(&sprite, UVec2::new(200, 150)),
            Some(Rect::new(20.0, 15.0, 60.0, 45.0))
        );
        sprite.rect[2] = 0.0;
        assert_eq!(crop(&sprite, UVec2::new(200, 150)), None);
    }

    #[test]
    fn crossing_a_gui_sheet_keeps_the_face_size_and_wraps_each_axis_independently() {
        let page = sta_assets::Rgba {
            width: 3, height: 2, has_alpha: true,
            pixels: (0..6).flat_map(|n| [n, 50, 100, 255 - n]).collect(),
        };
        let size = UVec2::new(3, 2);
        let table = SpriteTable::parse(b"face page 0 0 2 2\n");
        let mut sprite = table.sprite("face").unwrap().clone();
        for (origin, axes, indices) in [
            ([0., 0.], [false, false], [0, 1, 3, 4]),
            ([1., 0.], [false, false], [1, 2, 4, 5]),
            ([2., 0.], [true, false], [2, 0, 5, 3]),
            ([0., 1.], [false, true], [3, 4, 0, 1]),
            ([2., 1.], [true, true], [5, 3, 2, 0]),
            ([-1., -1.], [true, true], [5, 3, 2, 0]),
            ([5., 3.], [true, true], [5, 3, 2, 0]),
        ] {
            sprite.rect = [origin[0], origin[1], 2., 2.];
            let rect = crop(&sprite, size).unwrap();
            assert_eq!(rect.size(), Vec2::splat(2.));
            assert_eq!(wrapped_axes(&sprite, size), axes);
            let face = Face::cut(&page, rect).unwrap();
            assert_eq!((face.w, face.h), (2, 2));
            let expected: Vec<_> = indices.iter().flat_map(|&n| [n, 50, 100, 255 - n]).collect();
            assert_eq!(face.pixels, expected, "{origin:?}");
        }
    }

    #[test]
    fn invalid_gui_entries_leave_later_entries_usable() {
        let table = SpriteTable::parse(b"bad page 0 0 0 1\nedge page 1 1 2 2\ngood page 0 0 1 1\n");
        let size = UVec2::splat(2);
        assert!(crop(table.sprite("bad").unwrap(), size).is_none());
        assert_eq!(crop(table.sprite("edge").unwrap(), size).unwrap().max, Vec2::splat(3.));
        let mut good = table.sprite("good").unwrap().clone();
        assert_eq!(crop(&good, size).unwrap().size(), Vec2::ONE);
        for value in [f32::NAN, f32::INFINITY, -1., 0., f32::MAX] {
            good.rect[2] = value;
            assert!(crop(&good, size).is_none());
        }
        good.rect = [0., 0., 1., 1.];
        good.reference[0] = Some(f32::MIN_POSITIVE);
        assert!(crop(&good, size).is_none());
        assert!(crop(&good, UVec2::ZERO).is_none());
        let page = sta_assets::Rgba { width: 1, height: 1, has_alpha: false, pixels: vec![0; 4] };
        assert!(Face::cut(&page, Rect::new(0., 0., 100_000., 100_000.)).is_none());
    }

    /// The Fleet Operations family filters art under `interface`; no other game and no other material is touched.
    #[test]
    fn interface_art_is_smoothed_in_the_fleet_operations_family_only() {
        let root = std::env::temp_dir().join(format!("sta64-smoothed-art-{}", std::process::id()));
        for (profile, smoothed) in [("fo3", true), ("fleetops4", true), ("fo4", true), ("sta1-classic", false), ("sta2-classic", false), ("native", false)] {
            let _ = fs::remove_dir_all(&root);
            let data = root.join("Data");
            fs::create_dir_all(data.join("sprites")).unwrap();
            fs::create_dir_all(data.join("textures/rgb")).unwrap();
            fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
            fs::write(data.join("sprites/gui_global.spr"), b"sprite_table\n@referenceWidth=4\n@referenceHeight=4\n@tmaterial=interface\nsoft page 0 0 2 2\n\
                @tmaterial=font\nletters page 0 0 2 2\n@tmaterial=nofilter\nhard page 0 0 2 2\n").unwrap();
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16]) = (2, 4, 4, 24);
            tga.extend([90u8; 48]);
            fs::write(data.join("textures/rgb/page.tga"), tga).unwrap();
            let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
            assert_eq!(sta_content::Profile::detect(&vfs), sta_content::Profile::from_name(profile).unwrap());
            let mut app = App::new();
            app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>().init_resource::<GuiSprites>().init_resource::<GuiSkin>()
                .insert_resource(Mounted(vfs)).add_systems(Update, paint);
            let button = app.world_mut().spawn((UiButton, WidgetState::Normal, GuiButton { names: vec!["soft".into()], keep_label: false }, Node::default())).id();
            let filling = app.world_mut().spawn((UiButton, WidgetState::Normal, GuiButton { names: vec!["soft".into()], keep_label: false }, Node::default(),
                DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [1.0; 3] }, RechargeFill(Some(0.5)))).id();
            let [soft, letters, hard] = ["soft", "letters", "hard"].map(|name| app.world_mut().spawn((GuiImage::new(name), Node::default())).id());
            let weapon = app.world_mut().spawn((GuiImage::new("soft"), Node::default(),
                PictureFill(Some(picture_fill::Fill { part: picture_fill::FillPart::Left, share: 0.5, inside: [1.0; 3], outside: [0.5; 3] })))).id();
            app.update();
            let linear = |entity| {
                let image = app.world().get::<ImageNode>(entity).unwrap().image.clone();
                let mut sampler = app.world().resource::<Assets<Image>>().get(&image).unwrap().sampler.clone();
                sampler.get_or_init_descriptor().mag_filter == bevy::image::ImageFilterMode::Linear
            };
            for (what, entity) in [("button", button), ("recharging button", filling), ("picture", soft), ("filled picture", weapon)] {
                assert_eq!(linear(entity), smoothed, "{profile}: {what}");
            }
            assert!(!linear(letters) && !linear(hard), "{profile}: `font` and `nofilter`");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// A white cell with a black key beside a red one: cut at its own size it is the picture, drawn larger every pixel
    /// is whole or clear, and nothing of the neighbour shows.
    #[test]
    fn a_cursor_is_cut_out_at_half_alpha_at_the_size_it_is_drawn() {
        let root = std::env::temp_dir().join(format!("sta64-cut-cursor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Data/textures/rgb")).unwrap();
        // Rows of 8 from the bottom up, blue first: two clear, two white, then the red cell.
        let mut tga = vec![0u8; 18];
        (tga[2], tga[12], tga[14], tga[16]) = (2, 8, 4, 24);
        for _ in 0..4 {
            tga.extend([[0u8; 3], [0; 3], [255; 3], [255; 3], [0, 0, 255], [0, 0, 255], [0, 0, 255], [0, 0, 255]].concat());
        }
        std::fs::write(root.join("Data/textures/pointers.tga"), &tga).unwrap();
        std::fs::write(root.join("Data/textures/rgb/pointers.tga"), &tga).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let table = SpriteTable::parse(b"@reference=4\n@skip=(0,0,0)\narrow pointers 0 0 4 4\n");
        let sprite = table.sprite("arrow").unwrap();
        let mut cache = GuiSprites::default();
        let mut cut = |width: u32, smooth: bool| {
            let image = cut_to_size(sprite, Rect::new(0.0, 0.0, 4.0, 4.0), UVec2::new(width, 4), smooth, &vfs, &mut cache).unwrap();
            image.data.unwrap()[..width as usize * 4].chunks_exact(4).map(|p| (p[0], p[1], p[3])).collect::<Vec<_>>()
        };
        let (clear, white) = ((0, 0, 0), (255, 255, 255));
        assert_eq!(cut(4, true), [clear, clear, white, white]);
        let larger = cut(7, true);
        assert!(larger.iter().all(|p| p.2 == 0 || p.2 == 255), "whole or clear: {larger:?}");
        assert_eq!((larger[0], larger[6]), (clear, white), "no neighbour at the edge");
        assert_eq!(cut(8, false), [[clear; 4], [white; 4]].concat(), "texel by texel");
        assert!(cut_to_size(sprite, Rect::new(0.0, 0.0, 4.0, 4.0), UVec2::ZERO, true, &vfs, &mut cache).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A DDS page of the Fleet Operations family under `interface` keeps the levels its file holds and gets the missing
    /// ones, so a picture drawn small does not flicker; a TGA page has one size, as every page of the Armada games.
    #[test]
    fn a_dds_page_has_its_smaller_levels_in_the_fleet_operations_family_only() {
        use super::super::textures::dds_file;
        let root = std::env::temp_dir().join(format!("sta64-levelled-art-{}", std::process::id()));
        // Blue, green, red, alpha: a dark base of 8 by 8 and a bright second level.
        let page = dds_file(None, 8, 2, &[[10u8, 10, 10, 255].repeat(64), [200u8, 200, 200, 255].repeat(16)].concat());
        for (profile, levels) in [("fo3", 4), ("fleetops4", 4), ("fo4", 4), ("sta2-classic", 1), ("native", 1)] {
            let _ = fs::remove_dir_all(&root);
            let data = root.join("Data");
            fs::create_dir_all(data.join("sprites")).unwrap();
            fs::create_dir_all(data.join("textures/rgb")).unwrap();
            fs::write(data.join("manifest.toml"), format!("[mod]\nid = \"art\"\nname = \"Art\"\nversion = \"1.0.0\"\nprofile = \"{profile}\"\n")).unwrap();
            fs::write(data.join("sprites/gui_global.spr"), b"sprite_table\n@reference=8\n@tmaterial=interface\nsoft page 0 0 4 4\nold sheet 0 0 4 4\n").unwrap();
            fs::write(data.join("textures/page.dds"), &page).unwrap();
            fs::write(data.join("textures/rgb/page.dds"), &page).unwrap();
            let mut tga = vec![0u8; 18];
            (tga[2], tga[12], tga[14], tga[16]) = (2, 8, 8, 24);
            tga.extend([90u8; 192]);
            fs::write(data.join("textures/sheet.tga"), &tga).unwrap();
            fs::write(data.join("textures/rgb/sheet.tga"), &tga).unwrap();
            let content = sta_content::Profile::from_name(profile).unwrap();
            let (vfs, _) = sta_content::profile::mount_install(&root, None).unwrap();
            assert_eq!(sta_content::Profile::detect(&vfs), content);
            let mut app = App::new();
            app.add_plugins(MinimalPlugins).init_resource::<Assets<Image>>().init_resource::<GuiSprites>().init_resource::<GuiSkin>()
                .insert_resource(Mounted(vfs)).add_systems(Update, paint);
            let filling = app.world_mut().spawn((UiButton, WidgetState::Normal, GuiButton { names: vec!["soft".into()], keep_label: false }, Node::default(),
                DisplayTint { normal: [1.0; 3], hovered: [1.0; 3], pressed: [1.0; 3], active: [1.0; 3], disabled: [1.0; 3] }, RechargeFill(Some(0.5)))).id();
            let [soft, old] = ["soft", "old"].map(|name| app.world_mut().spawn((GuiImage::new(name), Node::default())).id());
            app.update();
            let image = |entity| app.world().resource::<Assets<Image>>().get(&app.world().get::<ImageNode>(entity).unwrap().image).unwrap();
            assert_eq!(image(soft).texture_descriptor.mip_level_count, levels, "{profile}");
            assert_eq!(image(filling).texture_descriptor.mip_level_count, if levels > 1 { 3 } else { 1 }, "{profile}: the cell under a recharge");
            assert_eq!(image(old).texture_descriptor.mip_level_count, 1, "{profile}: a TGA");
            if levels > 1 {
                assert_eq!(image(soft).data.as_ref().unwrap()[64 * 4], 200, "{profile}: the file's own second level");
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// The list the objectives panel, the bridge and the marks over units read: the race's definition first, the
    /// common one where the race has none.
    #[test]
    fn the_interface_list_finds_the_races_definition_before_the_common_one() {
        let root = std::env::temp_dir().join(format!("sta64-interface-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sprites = root.join("Data/sprites");
        fs::create_dir_all(&sprites).unwrap();
        fs::write(sprites.join("gui_global.spr"), b"sprite_table\nmark common 0 0 2 2\nplain common 0 0 2 2\n").unwrap();
        fs::write(sprites.join("gui_race.spr"), b"sprite_table\nmark race 0 0 2 2\n").unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let path = skin_path(Some(&GuiSkin { table: Some("gui_race.spr".into()) }));
        assert_eq!(path.as_deref(), Some("sprites/gui_race.spr"));
        let both = InterfaceTables::read(&vfs, path.as_deref());
        assert_eq!(both.sprite("mark").unwrap().texture, "race");
        assert_eq!(both.sprite("plain").unwrap().texture, "common");
        assert!(both.sprite("absent").is_none());
        let common = InterfaceTables::read(&vfs, skin_path(Some(&GuiSkin::default())).as_deref());
        assert_eq!(common.sprite("mark").unwrap().texture, "common");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn race_table_wins_over_the_common_table() {
        // A name both define comes from the race's table; a name only one defines from that one.
        let selected = SpriteTable::parse(b"both chosen 0 0 8 8\nonly_race chosen 0 0 8 8\n");
        let global = SpriteTable::parse(b"both global 0 0 8 8\nonly_global global 0 0 8 8\n");
        let both = vec!["both".into()];
        assert_eq!(ordered_sprites(&both, Some(&selected), Some(&global))[0].texture, "chosen");
        assert_eq!(frame_sprites(&both, 0, Some(&selected), Some(&global))[0].texture, "chosen");
        let race_only = vec!["only_race".into()];
        assert_eq!(ordered_sprites(&race_only, Some(&selected), Some(&global))[0].texture, "chosen");
        let only_global = vec!["only_global".into()];
        assert_eq!(ordered_sprites(&only_global, Some(&selected), Some(&global))[0].texture, "global");
        // Candidate names: the first name that either table has, whichever table that is.
        let names = vec!["only_global".into(), "only_race".into()];
        assert_eq!(ordered_sprites(&names, Some(&selected), Some(&global))[0].texture, "global");
        assert_eq!(frame_sprites(&names, 0, Some(&selected), Some(&global))[0].texture, "global");
        let names = vec!["absent".into(), "both".into(), "only_global".into()];
        let found: Vec<_> = ordered_sprites(&names, Some(&selected), Some(&global)).into_iter().map(|s| (s.name, s.texture)).collect();
        assert_eq!(found, [("both", "chosen"), ("both", "global"), ("only_global", "global")].map(|(n, t)| (n.to_owned(), t.to_owned())));
        // No race table: the common one alone.
        assert_eq!(ordered_sprites(&both, None, Some(&global))[0].texture, "global");
        assert!(ordered_sprites(&both, None, None).is_empty());
    }

    #[test]
    fn numbered_frames_follow_name_then_table_priority_and_are_distinct() {
        let selected = SpriteTable::parse(b"first.0 chosen 0 0 2 2\nfirst.1 chosen 2 0 2 2\nbare chosen 0 0 2 2\n");
        let global = SpriteTable::parse(b"first.0 global 0 0 2 2\nfirst.1 global 0 0 2 2\nfirst.2 global 4 0 2 2\nsecond.2 global 6 0 2 2\nbare.0 global 0 0 2 2\n");
        let names = vec!["first".into(), "second".into()];
        let first = frame_sprites(&names, 0, Some(&selected), Some(&global));
        let second = frame_sprites(&names, 1, Some(&selected), Some(&global));
        assert_eq!(first[0].texture, "chosen");
        assert_eq!(second[0].texture, "chosen");
        assert_eq!(first[0].rect, [0.0, 0.0, 2.0, 2.0]);
        assert_eq!(second[0].rect, [2.0, 0.0, 2.0, 2.0]);
        // A frame the race's table lacks is the common table's, and the earlier name comes first.
        assert_eq!(frame_sprites(&names, 2, Some(&selected), Some(&global))[0].rect, [4.0, 0.0, 2.0, 2.0]);
        // The numbered entry of either table comes before the bare name of either.
        assert_eq!(frame_sprites(&["bare".into()], 0, Some(&selected), Some(&global))[0].texture, "global");
        assert_eq!(frame_sprites(&names, 0, None, Some(&global))[0].texture, "global");
        assert_eq!(ordered_sprites(&names, Some(&selected), Some(&global)).len(), 0);
    }

    #[test]
    fn shared_sprite_names_are_explicit() {
        let selected = SpriteTable::parse(b"wire gui 0 0 2 2\n");
        let shared = SpriteTable::parse(b"wire.0 shared 1 0 2 2\n");
        let names = vec!["wire".into()];
        assert_eq!(ordered_sprites(&names, Some(&selected), None)[0].texture, "gui");
        assert_eq!(frame_sprites(&names, 0, Some(&shared), None)[0].texture, "shared");
    }

    #[test]
    fn table_loader_follows_includes() {
        let table = SpriteTable::load("sprites/gui_test.spr", |path| match path {
            "sprites/gui_test.spr" => Some(b"@include gui_parts.spr\n".to_vec()),
            "gui_parts.spr" => Some(b"included page 0 0 8 8\n".to_vec()),
            _ => None,
        });
        assert!(table.sprite("included").is_some());
    }

    #[test]
    fn mounted_art_and_text_fallback_follow_skin_and_mount() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sta64-gui-sprites-{}-{}", std::process::id(), nonce));
        fs::create_dir(&root).unwrap();
        let data = root.join("Data");
        fs::create_dir_all(data.join("sprites")).unwrap();
        fs::create_dir_all(data.join("textures/rgb")).unwrap();
        fs::write(data.join("sprites/gui_choice.spr"), b"@include parts.spr\n").unwrap();
        fs::write(data.join("sprites/parts.spr"), b"first chosen 0 0 2 2\ntorn missing 0 0 2 2\npanel.0 chosen 0 0 2 2\npanel.1 chosen 2 0 2 2\ntwice chosen 2 0 2 2\n").unwrap();
        fs::write(data.join("sprites/gui_global.spr"), b"first global 0 0 2 2\nlost missing 0 0 2 2\ntwice global 0 0 2 2\nplain global 0 0 2 2\ntorn global 0 0 2 2\n").unwrap();
        let tga = |red: u8| {
            let mut bytes = vec![0u8; 18];
            bytes[2] = 2; // uncompressed true colour
            bytes[12] = 4;
            bytes[14] = 2;
            bytes[16] = 24;
            for _ in 0..8 {
                bytes.extend_from_slice(&[0, 0, red]);
            }
            bytes
        };
        fs::write(data.join("textures/rgb/chosen.tga"), tga(200)).unwrap();
        fs::write(data.join("textures/rgb/global.tga"), tga(80)).unwrap();
        let vfs = sta_vfs::Vfs::mount_install(&root, None).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<GuiSprites>()
            // Both tables define the button's first candidate name: the race's picture is drawn.
            .insert_resource(GuiSkin { table: Some("gui_choice.spr".into()) })
            .insert_resource(Mounted(vfs))
            .add_systems(Update, paint);
        let label = app.world_mut().spawn((GuiButtonLabel, Visibility::Inherited)).id();
        let button = app
            .world_mut()
            .spawn((
                UiButton,
                WidgetState::Normal,
                GuiButton {
                    names: vec!["first".into(), "second".into()],
                    keep_label: false,
                },
                Node::default(),
                BackgroundColor(Color::WHITE),
            ))
            .add_child(label)
            .id();
        let bare = |name: &str, blank: bool, app: &mut App| {
            let button = app.world_mut().spawn((
                UiButton, WidgetState::Normal, GuiButton { names: vec![name.into()], keep_label: false },
                Node::default(), BackgroundColor(Color::WHITE),
            )).id();
            if blank {
                app.world_mut().entity_mut(button).insert(BlankWithoutArt);
            }
            button
        };
        let (blank, faced) = (bare("nowhere", true, &mut app), bare("nowhere", false, &mut app));
        let lost = bare("lost", true, &mut app);
        let panel = app.world_mut().spawn((
            GuiImage::new("panel").with_frame(1).with_color(Color::srgb(0.2, 0.4, 0.6)),
            Node::default(),
            BackgroundColor(Color::srgb(0.1, 0.2, 0.3)),
            Visibility::Hidden,
        )).id();
        let smooth_panel = app.world_mut().spawn((
            GuiImage::new("panel").with_frame(1).with_sampling(GuiImageSampling::Linear),
            Node::default(),
        )).id();
        // One name in both tables: the race's rectangle.
        let doubled = app.world_mut().spawn((GuiImage::new("twice"), Node::default())).id();
        // Only the common table has this name.
        let common = app.world_mut().spawn((GuiImage::new("plain"), Node::default())).id();
        // The race's entry has no texture: the common table's entry of that name is drawn.
        let torn = app.world_mut().spawn((GuiImage::new("torn"), Node::default())).id();
        app.insert_resource(crate::render::sprites::SpriteTables(std::sync::Arc::new(
            SpriteTable::parse(b"wire.0 chosen 0 0 2 2\n"),
        )));
        let wire = app.world_mut().spawn((
            GuiImage::new("wire").with_source(GuiImageSource::SharedSprites),
            Node::default(),
        )).id();
        app.update();
        assert_eq!(app.world().get::<ImageNode>(wire).unwrap().rect, Some(Rect::new(0.0, 0.0, 2.0, 2.0)));
        assert_eq!(app.world().get::<ImageNode>(doubled).unwrap().rect, Some(Rect::new(2.0, 0.0, 4.0, 2.0)));
        assert_eq!(app.world().get::<ImageNode>(torn).unwrap().image, app.world().get::<ImageNode>(common).unwrap().image);
        // Without art an opener draws nothing; any other button keeps STA64's face under its text.
        assert_eq!(app.world().get::<BackgroundColor>(blank).unwrap().0, Color::NONE);
        assert_eq!(app.world().get::<BackgroundColor>(faced).unwrap().0, Color::WHITE);
        // An entry without its texture is no blank button either.
        assert_eq!(app.world().get::<BackgroundColor>(lost).unwrap().0, Color::WHITE);
        assert_eq!(app.world().get::<ImageNode>(panel).unwrap().rect, Some(Rect::new(2.0, 0.0, 4.0, 2.0)));
        let nearest = app.world().get::<ImageNode>(panel).unwrap().image.clone();
        let linear = app.world().get::<ImageNode>(smooth_panel).unwrap().image.clone();
        assert_ne!(nearest, linear);
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().image, nearest);
        assert_eq!(app.world().get::<ImageNode>(wire).unwrap().image, nearest);
        assert_eq!(app.world().get::<ImageNode>(smooth_panel).unwrap().rect, Some(Rect::new(2.0, 0.0, 4.0, 2.0)));
        let images = app.world().resource::<Assets<Image>>();
        assert_eq!(images.get(&nearest).unwrap().sampler, ImageSampler::nearest());
        assert_eq!(images.get(&linear).unwrap().sampler, ImageSampler::linear());
        assert_eq!(images.get(&nearest).unwrap().data, images.get(&linear).unwrap().data);
        assert_eq!(app.world().resource::<GuiSprites>().pages.len(), 4, "two samplings, the common page and the missing texture");
        assert_eq!(app.world().resource::<GuiSprites>().resolved.len(), 9);
        app.update();
        assert_eq!(app.world().get::<ImageNode>(panel).unwrap().image, nearest);
        assert_eq!(app.world().get::<ImageNode>(smooth_panel).unwrap().image, linear);
        assert_eq!(app.world().resource::<GuiSprites>().pages.len(), 4, "two samplings, the common page and the missing texture");
        app.world_mut().get_mut::<GuiImage>(panel).unwrap().sampling = GuiImageSampling::Linear;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(panel).unwrap().image, linear);
        app.world_mut().get_mut::<GuiImage>(panel).unwrap().sampling = GuiImageSampling::Nearest;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(panel).unwrap().image, nearest);
        assert_eq!(app.world().get::<ImageNode>(panel).unwrap().color, Color::srgb(0.2, 0.4, 0.6));
        assert_eq!(app.world().get::<Visibility>(panel), Some(&Visibility::Hidden));
        let image = app.world().get::<ImageNode>(button).unwrap();
        assert_eq!(
            app.world()
                .resource::<Assets<Image>>()
                .get(&image.image)
                .unwrap()
                .data
                .as_ref()
                .unwrap()[0],
            200
        );
        assert_eq!(app.world().get::<Visibility>(label), Some(&Visibility::Hidden));
        // The race's art stays; the common table's art shows once there is no race table.
        app.update();
        let image = app.world().get::<ImageNode>(button).unwrap();
        assert_eq!(
            app.world().resource::<Assets<Image>>().get(&image.image).unwrap().data.as_ref().unwrap()[0],
            200
        );
        app.world_mut().resource_mut::<GuiSkin>().table = None;
        app.update();
        let image = app.world().get::<ImageNode>(button).unwrap();
        assert_eq!(
            app.world()
                .resource::<Assets<Image>>()
                .get(&image.image)
                .unwrap()
                .data
                .as_ref()
                .unwrap()[0],
            80
        );
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Disabled;
        app.update();
        assert_eq!(
            app.world().get::<ImageNode>(button).unwrap().color,
            Color::srgb(0.5, 0.5, 0.5)
        );
        let palette = GuiButtonColors {
            normal: Color::srgb(0.1, 0.1, 0.1),
            hovered: Color::srgb(0.2, 0.2, 0.2),
            pressed: Color::srgb(0.3, 0.3, 0.3),
            disabled: Color::srgb(0.4, 0.4, 0.4),
            active: Color::srgb(0.6, 0.6, 0.6),
        };
        app.world_mut().entity_mut(button).insert((palette, GuiActive(true)));
        app.update();
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().color, Color::srgb(0.4, 0.4, 0.4));
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Pressed;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().color, Color::srgb(0.3, 0.3, 0.3));
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Hovered;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().color, Color::srgb(0.2, 0.2, 0.2));
        *app.world_mut().get_mut::<WidgetState>(button).unwrap() = WidgetState::Normal;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().color, Color::srgb(0.6, 0.6, 0.6));
        app.world_mut().get_mut::<GuiActive>(button).unwrap().0 = false;
        app.update();
        assert_eq!(app.world().get::<ImageNode>(button).unwrap().color, Color::srgb(0.1, 0.1, 0.1));
        app.world_mut().get_mut::<GuiButton>(button).unwrap().names = vec!["absent".into()];
        app.world_mut().get_mut::<GuiImage>(panel).unwrap().names = vec!["absent".into()];
        app.update();
        assert!(app.world().get::<ImageNode>(button).is_none());
        assert!(app.world().get::<ImageNode>(panel).is_none());
        assert_eq!(app.world().get::<BackgroundColor>(panel).unwrap().0, Color::srgb(0.1, 0.2, 0.3));
        assert_eq!(app.world().get::<Visibility>(label), Some(&Visibility::Inherited));
        app.world_mut().get_mut::<GuiButton>(button).unwrap().names = vec!["first".into()];
        app.world_mut().get_mut::<GuiImage>(panel).unwrap().names = vec!["panel".into()];
        app.update();
        assert!(app.world().get::<ImageNode>(button).is_some());
        app.world_mut().remove_resource::<crate::render::sprites::SpriteTables>();
        app.update();
        assert!(app.world().get::<ImageNode>(wire).is_none());
        app.world_mut().remove_resource::<Mounted>();
        app.update();
        assert!(app.world().get::<ImageNode>(button).is_none());
        assert!(app.world().get::<ImageNode>(panel).is_none());
        assert_eq!(app.world().get::<Visibility>(label), Some(&Visibility::Inherited));
        fs::remove_dir_all(root).unwrap();
    }

    /// Explicit local-asset audit. No proprietary fixture or GPU is required in CI.
    #[test]
    fn installed_button_atlases() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root.clone();
        let active = found.active_mod.clone();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), active.as_deref()).unwrap();
        let tables =
            std::env::var("STA64_TEST_GUI_TABLES").unwrap_or_else(|_| "gui_federation.spr,gui_borg.spr".into());
        let extra = std::env::var("STA64_TEST_GUI_BUTTONS").unwrap_or_default();
        let mut names = vec![
            "b_build",
            "b_move",
            "b_attack",
            "b_stop",
            "b_rally",
            "b_cancel",
            "b_back",
            "b_harvest",
        ];
        // Armada I has no formation button (read from data).
        if sta_content::Profile::detect(&vfs) != sta_content::Profile::Sta1Classic {
            names.push("b_form");
        }
        names.extend(extra.split(',').filter(|n| !n.is_empty()));
        for table in tables.split(',') {
            let mut cache = GuiSprites {
                selected: Some(read_table(&vfs, &table_path(table).unwrap())),
                global: Some(read_table(&vfs, "sprites/gui_global.spr")),
                ..default()
            };
            let mut images = Assets::<Image>::default();
            for name in &names {
                let button = GuiButton {
                    names: vec![(*name).into()],
                    keep_label: false,
                };
                let (handle, rect) = art(&button.names, 0, GuiImageSource::Gui, true, GuiImageSampling::Nearest, None,
                    &vfs, &mut cache, &mut images, CompressedImageFormats::empty())
                    .unwrap_or_else(|| panic!("{table}: {name} did not resolve to valid artwork"));
                let image = images.get(&handle).unwrap();
                assert!(image.data.as_ref().is_some_and(|d| !d.is_empty()));
                println!(
                    "{table} {name}: image={}x{} crop={rect:?}",
                    image.width(),
                    image.height()
                );
            }
            println!(
                "{table}: {} buttons resolved; {} lazy pages",
                names.len(),
                cache.pages.len()
            );
        }
    }
}

#[cfg(test)]
#[path = "gui_atlas_gpu.rs"]
mod atlas_gpu;
