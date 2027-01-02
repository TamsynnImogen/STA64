//! The Stock profile's hulls (RND-24): ships and stations lit the way the original
//! engine lights them, from the SOD's own lighting material.
//!
//! Rule, every game: a face group's lit colour is its texture times
//! `scene ambient + material ambient + sum over the lights of material diffuse x light colour x N.L`, that sum cut to
//! [0, 1] per channel (measured on Armada I, Armada II, Fleet Operations 4 and Roots; Fleet Operations 3.x read from the
//! executable, static). The lights are the map's and the point lights (`stock/nebula_light.rs`).
//!
//! Rule, every game: a team group (a `team*` material) with team colours on uses none of its material's colours. It
//! starts from the scene's ambient light alone and its diffuse colour is the team colour, so the team colour lies on the
//! light and not on the ambient (same grades). With team colours off it is an ordinary group (`HullPart::without_team`).
//! The Borg glow family ([`is_borg_glow`]) is left out: interim, see there.
//!
//! Rule: the Stock look draws no specular term on a SOD material, in any install (stated by the repo owner,
//! grade: stated, not measured). Read from the executable, static: a highlight needs a lighting material of
//! model 2, so a material of model 0 or 1 draws none whatever its data carries. Whether a model 2 material
//! draws a highlight in the original is not established (open question, TODO). The values are still read,
//! for a later specular port. The Refit look (`hulls.rs`, `hulls.wesl`'s other
//! branch) keeps its own constants and is drawn under [`RenderProfile::Refit`].
//!
//! Rule, every game: a group of lighting model 0 is flat in its diffuse colour, with no ambient and no N.L term; a team
//! group of model 0 is flat in the team colour (same grades).
//!
//! These rules hold for solid, additive and blended groups alike. The exception is a bump-mapped mesh, which every game but
//! Armada I draws with relief: its colour is the texture times the material's diffuse colour times the sum of
//! light colour x N.L, with no ambient of either kind, no team colour, and model 0 lit like the others (measured on Armada
//! II, Fleet Operations 4 and Roots; Fleet Operations 3.x read from the executable, static). See [`apply_material`].
//!
//! Data keys read: per SOD lighting material `ambient`, `diffuse`, `specular`, `power`,
//! `self_illuminating`; the mesh's glow flag (value 4) and bump flag with its bump texture; the map's ambient colour (`GlobalAmbientLight`) and its `dlight`
//! colours (the scene's directional lights).

use bevy::prelude::*;

use crate::render::profile::{Effect, ProfileEffects};

/// A SOD lighting material as the Stock hull look takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StockLight {
    pub ambient: [f32; 3],
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub power: f32,
    pub model: u8,
}

impl StockLight {
    /// The material's own colours. A team group does not draw them while team colours are on ([`apply_material`]).
    pub fn from_material(m: &sta_assets::model::LightingMaterial) -> StockLight {
        StockLight { ambient: m.ambient, diffuse: m.diffuse, specular: m.specular, power: m.power, model: m.model }
    }
}

/// The Borg glow material family (`team_Bglow`, `team_Bglow_1`): STA64 keeps its materials' own ambient and diffuse
/// colours under the team colour. The original has no such exception (read from the executables, static); how these
/// glows look under a player's colour has not been compared with it (interim, #2218).
pub(crate) fn is_borg_glow(name: &str) -> bool {
    name.get(..10).is_some_and(|p| p.eq_ignore_ascii_case("team_bglow"))
}

/// Registers the stock hull look: `Effect::Hulls` has a stock implementation, which
/// `HullView` reads to write each hull material in the stock way.
pub struct StockHullsPlugin;

impl Plugin for StockHullsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileEffects>();
        let mut effects = app.world_mut().resource_mut::<ProfileEffects>();
        effects.register_stock(Effect::Hulls);
        // The original draws with no tonemapper: Stock's `post::apply` leaves it off.
        effects.register_stock(Effect::Post);
    }
}

/// The level-of-detail bias the game reads its hull textures with. The Fleet Operations and Roots hooks sharpen them
/// (measured on Fleet Operations 4 and Roots; Fleet Operations 3.x read from the executable, static), Armada I and II do
/// not. The hooks set it with the first bump-mapped mesh in view, and it then reaches every texture; STA64 always applies it,
/// to hulls only, so that a hull does not change with what else is in view.
pub(crate) fn texture_bias(profile: sta_content::Profile) -> f32 {
    use sta_content::Profile::*;
    match profile {
        Fo3 | FleetOps4 | Fo4 => -1.1,
        Native | Sta1Classic | Sta2Classic => 0.0,
    }
}

/// A mesh that carries the bump flag is never cut out by its texture's alpha, with relief drawn or not. Under the Fleet
/// Operations and Roots hooks that is so (measured on Roots with the bump option on and off; Fleet Operations 3.x and 4
/// share the hook's bump drawing, not measured). Armada II's own engine draws such a mesh as an ordinary one while
/// relief is off, cut-out included (read from the executable, static); Armada I has no bump path.
pub(crate) fn bump_mesh_is_never_cut(profile: sta_content::Profile) -> bool {
    use sta_content::Profile::*;
    match profile {
        Fo3 | FleetOps4 | Fo4 => true,
        Native | Sta1Classic | Sta2Classic => false,
    }
}

/// Writes the stock look into a hull material's parameters (a part with no lighting
/// material, e.g. a glTF, takes the engine's default white one; an M3D's material carries
/// no ambient colour); that default is of lighting model 1, the plain lit one (read from the executables, static). A bump strength left in `p.cut.y` is a part drawn with relief: `hull_material` clears it on every
/// other part and gives such a part its own material in place of the team's.
pub fn apply_material(p: &mut crate::render::hulls::HullParams, part: &crate::render::hulls::HullPart) {
    let l = part.stock.unwrap_or(StockLight { ambient: [0.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 1 });
    let relief = p.cut.y > 0.0;
    p.nmod.z = f32::from(u8::from(relief));
    p.mamb = Vec3::from(l.ambient).extend(1.0);
    p.mdif = Vec3::from(l.diffuse).extend(0.0);
    if part.team_face {
        // No colour of the material: the ambient is the scene's alone, the diffuse colour is the team colour, which the
        // shader lays on the lights (`mdif.w` 1).
        p.mamb = Vec3::ZERO.extend(1.0);
        p.mdif = Vec4::ONE;
    }
    // The glow is the texture at 1.0x (read from the Armada II 1.1 executable, static); Refit's brighter
    // factor stays out of the Stock look.
    if p.amb.w > 0.0 {
        p.amb.w = 1.0;
    }
    // No highlight in the Stock look, any install: the colour is zeroed (the data is still read); the shader's
    // specular term is untouched.
    p.mspc = Vec3::ZERO.extend(l.power.max(1.0));
    p.misc = Vec4::new(1.0, 1.0, l.power.max(1.0), 1.0);
    p.rim = Vec4::ZERO;
    p.cut.z = 1.0;
    // Lighting model 0 is drawn flat in its diffuse colour, except with relief: there every model takes the map's lights
    // and the point lights as model 2 does (read from the executables, static).
    let model = if relief { 2 } else { l.model };
    p.cut.w = if model == 0 { 1.0 } else { 0.0 };
    // The lighting model also picks how a nebula's light reaches the group (`stock/nebula_light.rs`).
    p.nmod.x = f32::from(model);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::hulls::{hull_material, HullBlend, HullPart, HullView};

    fn lit() -> StockLight {
        StockLight { ambient: [0.5; 3], diffuse: [0.9, 0.8, 0.7], specular: [0.2; 3], power: 40.0, model: 1 }
    }

    /// Stock draws the alpha lightmap at the texture's own strength; Refit keeps its brighter factor.
    #[test]
    fn the_glow_factor_is_one_in_stock_and_refits_own_otherwise() {
        let part = HullPart { mesh_glow: true, ..default() };
        let std = StandardMaterial::default();
        let refit = hull_material(&std, &part, &HullView::default());
        assert_eq!(refit.params.amb.w, 1.8);
        let mut view = HullView::default();
        view.set_stock(true);
        assert_eq!(hull_material(&std, &part, &view).params.amb.w, 1.0);
        assert_eq!(hull_material(&std, &HullPart::default(), &view).params.amb.w, 0.0, "no glow, no factor");
        view.set_armada_one(true);
        assert_eq!(hull_material(&std, &HullPart::default(), &view).params.amb.w, 0.0);
    }

    #[test]
    fn stock_writes_the_sod_material_and_refit_does_not() {
        let part = HullPart { stock: Some(lit()), ..default() };
        let std = StandardMaterial::default();
        let refit = hull_material(&std, &part, &HullView::default());
        assert_eq!(refit.params.mamb.w, 0.0, "Refit's look is untouched");
        let mut view = HullView::default();
        view.set_stock(true);
        let stock = hull_material(&std, &part, &view);
        assert_eq!(stock.params.mamb, Vec4::new(0.5, 0.5, 0.5, 1.0));
        assert_eq!(stock.params.mdif, Vec4::new(0.9, 0.8, 0.7, 0.0));
        assert_eq!(stock.params.mspc, Vec4::new(0.0, 0.0, 0.0, 40.0), "no highlight in the Stock look");
        assert_eq!(stock.params.rim, Vec4::ZERO, "no rim light in the original");
    }

    /// A group that names no lighting material of its model takes the engine's default: no ambient colour, a white
    /// diffuse colour and lighting model 1, which also says how a nebula's light reaches it.
    #[test]
    fn a_group_without_a_lighting_material_takes_the_plain_lit_default() {
        let p = hull_material(&StandardMaterial::default(), &HullPart::default(), &view(false)).params;
        assert_eq!((p.mamb.truncate(), p.mdif.truncate(), p.cut.w, p.nmod.x), (Vec3::ZERO, Vec3::ONE, 0.0, 1.0));
    }

    /// The Stock look draws no highlight on any install and for any lighting model.
    #[test]
    fn stock_draws_no_highlight() {
        let std = StandardMaterial::default();
        for armada_one in [false, true] {
            let mut view = HullView::default();
            view.set_stock(true);
            view.set_armada_one(armada_one);
            for model in 0u8..=2 {
                let part = HullPart { stock: Some(StockLight { model, specular: [0.2; 3], ..lit() }), ..default() };
                assert_eq!(hull_material(&std, &part, &view).params.mspc, Vec4::new(0.0, 0.0, 0.0, 40.0), "model {model}");
            }
        }
    }

    fn view(armada_one: bool) -> HullView {
        let mut view = HullView::default();
        view.set_stock(true);
        view.set_armada_one(armada_one);
        view
    }

    /// The solid, additive and blended materials with the part's blend.
    fn blends() -> [(HullBlend, StandardMaterial); 3] {
        [(HullBlend::Solid, AlphaMode::Opaque), (HullBlend::Add, AlphaMode::Add), (HullBlend::Alpha, AlphaMode::Blend)]
            .map(|(blend, alpha_mode)| (blend, StandardMaterial { alpha_mode, ..default() }))
    }

    /// A lighting model 0 material is flat in every game's Stock look, whatever its blend; models 1 and 2 are lit, and
    /// the Refit look keeps lighting them all.
    #[test]
    fn model_zero_is_flat_in_the_stock_look_of_every_game() {
        for (blend, std) in blends() {
            for model in 0u8..=2 {
                let part = HullPart { stock: Some(StockLight { model, ..lit() }), blend, ..default() };
                for armada_one in [false, true] {
                    let p = hull_material(&std, &part, &view(armada_one)).params;
                    assert_eq!(p.cut.w, if model == 0 { 1.0 } else { 0.0 }, "{blend:?} model {model}, Armada I {armada_one}");
                }
                assert_eq!(hull_material(&std, &part, &HullView::default()).params.cut.w, 0.0, "the Refit look is untouched");
            }
        }
    }

    /// Every game, every blend: an ordinary group takes its material's ambient and diffuse colours; a team face takes
    /// neither, its diffuse colour is the team colour.
    #[test]
    fn an_ordinary_group_draws_its_materials_colours_and_a_team_face_none_of_them() {
        for (blend, std) in blends() {
            for armada_one in [false, true] {
                let part = HullPart { stock: Some(lit()), blend, ..default() };
                let p = hull_material(&std, &part, &view(armada_one)).params;
                assert_eq!((p.mamb, p.mdif), (Vec4::new(0.5, 0.5, 0.5, 1.0), Vec4::new(0.9, 0.8, 0.7, 0.0)), "{blend:?}");
                let team = HullPart { team_face: true, team: true, ..part };
                let p = hull_material(&std, &team, &view(armada_one)).params;
                assert_eq!((p.mamb, p.mdif), (Vec4::new(0.0, 0.0, 0.0, 1.0), Vec4::ONE), "{blend:?}");
                // Team colours off: an ordinary group in its own material.
                let mut off = view(armada_one);
                off.team_hidden = true;
                let p = hull_material(&std, &team, &off).params;
                assert_eq!((p.mamb, p.mdif), (Vec4::new(0.5, 0.5, 0.5, 1.0), Vec4::new(0.9, 0.8, 0.7, 0.0)), "{blend:?}");
            }
        }
    }

    /// The shader starts every group from the two ambient colours added, and a marked part from nothing.
    #[test]
    fn the_shader_adds_the_scenes_and_the_materials_ambient() {
        let shader = include_str!("../hulls.wesl").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shader.contains("var base = mat_amb() + scene_amb();"));
        assert!(shader.contains("if k.nmod.z > 0.5 { base = select(vec3<f32>(0.0), k.amb.rgb, k.nmod.z > 1.5); }"));
        assert!(shader.contains("if k.cut.w > 0.5 { base = vec3<f32>(0.0); dif = mat_dif(); }"));
        assert!(shader.contains("if k.mdif.a > 0.5 { dif *= colour; over = vec3<f32>(1.0); }"), "the team colour lies on the light alone");
    }

    /// A bump-mapped part of the Armada II family takes the lights in its own diffuse colour: no ambient, no team
    /// colour, and model 0 lit as well. Armada I has no relief, so the part is an ordinary hull there.
    #[test]
    fn a_part_with_relief_takes_the_lights_alone_in_the_armada_two_family() {
        let bumped = StandardMaterial { normal_map_texture: Some(Handle::default()), ..default() };
        for (team_face, model) in [(false, 0), (false, 1), (true, 0), (true, 2)] {
            let part = HullPart { stock: Some(StockLight { model, ..lit() }), mapped_bump: true, team: team_face, team_face, ..default() };
            let relief = hull_material(&bumped, &part, &view(false)).params;
            assert_eq!((relief.cut.y > 0.0, relief.nmod.z, relief.cut.w), (true, 1.0, 0.0), "model {model}");
            assert_eq!((relief.mdif, relief.tint.w), (Vec4::new(0.9, 0.8, 0.7, 0.0), 0.0), "its own diffuse colour, no team group");
            assert_eq!(relief.nmod.x, 2.0, "the point lights reach every model alike");
            let one = hull_material(&bumped, &part, &view(true)).params;
            assert_eq!((one.cut.y, one.nmod.z, one.cut.w > 0.0, one.mdif.w > 0.0), (0.0, 0.0, model == 0, team_face), "Armada I");
            assert_eq!(hull_material(&bumped, &part, &HullView::default()).params.tint.w > 0.0, team_face, "the Refit look keeps the team colour");
            let undeclared = hull_material(&bumped, &HullPart { mapped_bump: false, ..part }, &view(false)).params;
            assert_eq!((undeclared.cut.y, undeclared.nmod.z), (0.0, 0.0), "no relief, an ordinary hull");
            assert_eq!(hull_material(&StandardMaterial::default(), &part, &view(false)).params.nmod.z, 0.0, "no usable map");
        }
    }

    /// An additive or blended group of a bump-mapped mesh is an ordinary hull: ambient light, team colour, model 0 flat.
    /// A glowing mesh's group is drawn solid whatever blend it names, and keeps the relief.
    #[test]
    fn an_additive_or_blended_part_of_a_bump_mapped_mesh_is_an_ordinary_hull() {
        for (alpha_mode, blend) in [(AlphaMode::Add, HullBlend::Add), (AlphaMode::Blend, HullBlend::Alpha)] {
            let bumped = StandardMaterial { normal_map_texture: Some(Handle::default()), alpha_mode, ..default() };
            for model in [0, 1] {
                let part = HullPart { stock: Some(StockLight { model, ..lit() }), mapped_bump: true, blend, ..default() };
                let p = hull_material(&bumped, &part, &view(false)).params;
                assert_eq!((p.cut.y, p.nmod.z, p.cut.w > 0.0, p.nmod.x), (0.0, 0.0, model == 0, f32::from(model)), "{blend:?} model {model}");
                assert_eq!(p.mamb, Vec4::new(0.5, 0.5, 0.5, 1.0), "{blend:?}: its own ambient colour");
                let team = hull_material(&bumped, &HullPart { team: true, team_face: true, ..part }, &view(false)).params;
                assert!(team.mdif.w > 0.0 && team.tint.w > 0.0, "{blend:?}: the team colour");
            }
            let solid = StandardMaterial { alpha_mode: AlphaMode::Opaque, ..bumped };
            let part = HullPart { stock: Some(lit()), mapped_bump: true, blend, ..default() };
            assert_eq!(hull_material(&solid, &part, &view(false)).params.nmod.z, 1.0, "{blend:?} drawn solid");
        }
    }

    /// The Fleet Operations and Roots games read hull textures sharper, in the Stock look alone.
    #[test]
    fn the_stock_look_carries_the_games_texture_bias() {
        use sta_content::Profile;
        for profile in Profile::ALL {
            let want = if [Profile::Fo3, Profile::FleetOps4, Profile::Fo4].contains(&profile) { -1.1 } else { 0.0 };
            assert_eq!(texture_bias(profile), want, "{profile:?}");
        }
        let (std, part) = (StandardMaterial::default(), HullPart::default());
        let mut view = view(false);
        view.texture_bias = -1.1;
        assert_eq!(hull_material(&std, &part, &view).params.nmod.w, -1.1);
        view.set_stock(false);
        assert_eq!(hull_material(&std, &part, &view).params.nmod.w, 0.0);
    }

    /// Every install's Stock look clamps the summed light to [0, 1] before the texture, not only Armada I's.
    #[test]
    fn the_summed_light_is_clamped_before_the_texture_in_every_install() {
        let shader = include_str!("../hulls.wesl").split_whitespace().collect::<Vec<_>>().join(" ");
        let stock = &shader[shader.find("fn shade_stock(").unwrap()..];
        let clamp = stock.find("let sum = clamp(base + dif, vec3<f32>(0.0), vec3<f32>(1.0));").expect("the clamp");
        assert!(clamp < stock.find("ts * over * sum").unwrap(), "before the texture");
    }

    fn material(name: &str, diffuse: [f32; 3]) -> sta_assets::model::LightingMaterial {
        sta_assets::model::LightingMaterial {
            name: name.into(),
            ambient: [0.5; 3],
            diffuse,
            specular: [1.0, 0.5, 1.0],
            power: 50.0,
            model: 2,
            self_illuminating: false,
        }
    }

    /// The Borg glow family keeps its own colours in the model (interim); every other `team*` name is a team face.
    #[test]
    fn only_the_borg_glow_family_is_left_out_of_the_team_faces() {
        for name in ["team_Bglow", "TEAM_BGLOW_1", "team_bglow"] {
            assert!(is_borg_glow(name), "{name}");
        }
        for name in ["team_fed", "team", "team_glow", "é"] {
            assert!(!is_borg_glow(name), "{name}");
        }
    }

    /// A team group's owner colour reaches the shader as the tint, its material's own colours stay in the part for the
    /// time team colours are off.
    #[test]
    fn a_team_group_is_drawn_in_the_team_colour() {
        let stock = StockLight::from_material(&material("team_fed", [1.0, 0.0, 0.0]));
        assert_eq!((stock.diffuse, stock.ambient), ([1.0, 0.0, 0.0], [0.5; 3]));
        let part = HullPart { stock: Some(stock), team: true, team_face: true, ..default() };
        let std = StandardMaterial { base_color: Color::srgb(0.2, 0.4, 0.9), ..default() };
        let p = hull_material(&std, &part, &view(false)).params;
        let tint = Color::srgb(0.2, 0.4, 0.9).to_linear();
        assert_eq!((p.mdif, p.tint), (Vec4::ONE, Vec4::new(tint.red, tint.green, tint.blue, 1.0)));
    }

    #[test]
    fn a_part_without_a_material_gets_the_engine_default() {
        let mut p = crate::render::hulls::HullParams::default();
        apply_material(&mut p, &HullPart::default());
        assert_eq!(p.mdif, Vec4::new(1.0, 1.0, 1.0, 0.0));
        assert_eq!(p.mamb.w, 1.0);
    }

    #[test]
    fn the_plugin_registers_hulls_and_post_as_stock() {
        let mut app = App::new();
        app.add_plugins(StockHullsPlugin);
        let e = app.world().resource::<ProfileEffects>();
        assert!(e.has_stock(Effect::Hulls) && e.has_stock(Effect::Post));
    }
}
