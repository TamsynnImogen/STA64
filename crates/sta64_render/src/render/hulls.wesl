// Hulls: ships, stations and the like, lit as Armada II Refit lights them.
//
// Ported from Armada II Refit's render3d/mods/hulls/shaders/hulls.hlsl (`ps_hull`,
// `ps_bump`, `shade`, `shoulder`; MIT, Copyright (c) 2026 Cedric Haase, see hulls.NOTICE.md
// next to this file), itself Lighting.asi's hull look: diffuse from up to four
// directional lights (the first is the Key), a highlight scaled by the texture's
// brightness, a rim light, the team colour as the diffuse colour, self-illumination
// from the texture's alpha, and the highlight shoulder that keeps the lit colour within
// 1. A bump-mapped hull takes its normal from a map in a tangent frame worked out per
// pixel from how the position and the texture coordinate change across the screen.
//
// RND-15 adds the Key's shadow map (`map_shadow`). A unit's cloak or build fade scales the
// alpha out (`unit_fade`, hulls/fade.rs); the material is then drawn blended.
// A cloak's ripple (`shimmer`, fx/stock_cloak.rs) varies that alpha over the part.
// Not ported (see TODO.md): planet shadows, the clustered point
// lights, near/far fade, the cloaked texture, holograms,
// the build ghost and the sprite pass; the vertex stage is Bevy's own.

// The camera of the view being drawn (Bevy's view uniform), not a material value: its world position is the eye.
import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::get_tag;
import bevy_pbr::render::mesh_functions::get_local_from_world;
import bevy_pbr::render::mesh_functions::get_world_from_local;
import sta64_render::render::scars::{Burnt, is_scar, scars_on, burn, bitten, bite_wall, wall_look, lining};

struct HullParams {
    amb: vec4<f32>,   // ambient rgb; a: self-illumination (0: none; above 1 brighter than the texture)
    tint: vec4<f32>,  // the diffuse colour (team colour on team groups, else white); w: 1 on a team group
    misc: vec4<f32>,  // x: alpha out; y: specular strength; z: its exponent; w: the Key's strength
    rim: vec4<f32>,   // rim light colour; a: its exponent
    cut: vec4<f32>,   // x: 1 to cut out at texture alpha 0.5; y: the normal map's strength (0: none); z: the highlight knee; w: 1 draws a Stock model 0 material unlit
    uv: vec4<f32>,    // xy: the flipbook's UV offset; z: the factor on a team group's colour out of sight; w: a faded (positive) or wave-lit (negative) unit's slot in `fades` plus one (0: none)
    dvec: array<vec4<f32>, 16>,  // xyz: towards each directional light; first w: Stock light count
    dcol: array<vec4<f32>, 16>,  // its colour; a: 1 for the Key
    sh: array<vec4<f32>, 3>,    // the Key's shadow map (shadows.rs): world -> u, v, depth along the Key
    shp: vec4<f32>,             // x 1: there is a map (0: none); y one texel (u, v); z the depth bias; w how much of the Key a shadow takes
    // The Stock profile (RND-24, render/stock/hulls.rs): the SOD lighting material's own colours.
    mamb: vec4<f32>,  // ambient colour; a: 1 draws the group the stock way (amb.rgb is then the scene's ambient light), 0 Refit's look
    mdif: vec4<f32>,  // diffuse colour; a: 1 on a team face, whose diffuse colour is the team colour (tint)
    mspc: vec4<f32>,  // specular colour; a: its exponent
    // Specular and emissive maps (RND-38, mapped.rs; ported from the A2FOExtensions project).
    map: vec4<f32>,   // x: 1 with a specular map; y: 1 with an emissive map; z: 1 on a bitten hull's copy
    mhl: vec4<f32>,   // the highlight of a part with a specular map: colour and exponent (zero: none)
    emission_a: vec4<f32>,
    emission_b: vec4<f32>, // xy: sensors and weapons; zw: warp and impulse bloom boost
    nmod: vec4<f32>,  // x: the part's SOD lighting model (Stock), which picks how the nebula lights reach it; y: 1 the group adds its colour to the frame, 2 blends it by the texture's alpha, 3 by one half of it, 4 by three tenths of it (0: solid); z: 1 a part drawn with relief: the lights alone, no ambient, no team colour, 2 the same with the even light of a scene without a map (amb.rgb); w: the level-of-detail bias of the texture
    bmin: vec4<f32>,  // a faded unit's part (hulls/fade.rs): its bounding box's lowest corner in its own space; w: 1 when known
    bsize: vec4<f32>, // the box's size
    // The game's ghost lighting material (#2244, `light.odf`), for a copy out of sight: in place of mamb, mdif, mspc.
    gamb: vec4<f32>,  // ambient colour; w: 1 when there is one (Stock look)
    gdif: vec4<f32>,  // diffuse colour
    gspc: vec4<f32>,  // specular colour
};

// The Stock look's point lights, nebulae, shots and objects (render/stock/nebula_light.rs): one buffer every hull
// material binds. The lengths are nebula_light.rs's MAX_LIGHTS and GRID_CELLS (a side) squared. The grid lies over the map
// plane: each cell holds one bit per light whose reach covers any of it, so a point walks only the lights near it.
struct NebulaLights {
    head: vec4<f32>,             // x: how many lights; y: how many words of a cell's bits are in use
    grid: vec4<f32>,             // xy: the grid's lowest corner (world x and z); zw: cells per world unit
    pos: array<vec4<f32>, 512>,  // each light's world position; w its falloff start
    col: array<vec4<f32>, 512>,  // its colour (the light's own numbers); w its falloff range
    cells: array<array<vec4<u32>, 4>, 1024>,
};
const LIGHT_GRID: i32 = 32;
// Words of bits in a cell, and the most lights a pixel walks (nebula_light.rs's CELL_WORDS and MAX_CELL_LIGHTS, which
// names no more in a cell): the walk is bounded whatever the buffer holds.
const LIGHT_CELL_WORDS: u32 = 16u;
const LIGHT_CELL_MAX: i32 = 32;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> k: HullParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var tex_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var nmap: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var nmap_sampler: sampler;
// The Key's shadow map: r + g / 2048 the depth of the nearest hull along the Key, 1 where none.
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var smap: texture_2d<f32>;
// The specular map (RGB masks the highlight) and the emissive map (added after lighting); both at the diffuse UVs.
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var spec_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var map_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var emit_map: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var emit_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var<storage, read> nebula: NebulaLights;
// The units' fades and wave lights (hulls/fade.rs): one buffer every hull material binds, so a fade rewrites no
// material. Each slot is `SLOT_VEC4S` lanes: [opacity, wave count, wave clock, 0], then per wave its colour with its
// angular speed, and its direction (engine axes) times the wave number, then the cloak ripple's lane: the cloak's and
// the construction's opacity, the ripple's phase and its rule (0 none, 1 the engine's, 2 Roots').
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var<storage, read> fades: array<vec4<f32>>;
const SLOT_VEC4S: u32 = 12u;
const MAX_WAVES: i32 = 5;

// The first lane of the unit's slot (`uv.w`, its sign says blended or opaque), if it has one.
fn unit_slot() -> u32 {
    let slots = arrayLength(&fades) / SLOT_VEC4S;
    return min(u32(max(abs(k.uv.w), 1.0)) - 1u, slots - 1u) * SLOT_VEC4S;
}

// The opacity of the unit the part belongs to: its slot in `fades` (`uv.w`), 1 when it has none.
fn unit_fade() -> f32 {
    return select(1.0, fades[unit_slot()].x, abs(k.uv.w) > 0.5);
}

// The unit's wave lights at a point of the part's own mesh space (render/stock/wave_lights.rs): each adds
// 0.5 x sin(p . d + w t) x its colour to the lit colour, whatever the normal (the original's per-wave light object; read from the
// executable, static). `p` is in the mesh's axes with z mirrored back to the engine's.
fn unit_waves(local: vec3<f32>) -> vec3<f32> {
    if abs(k.uv.w) < 0.5 {
        return vec3<f32>(0.0);
    }
    let base = unit_slot();
    let head = fades[base];
    let p = vec3<f32>(local.x, local.y, -local.z);
    var sum = vec3<f32>(0.0);
    for (var w = 0; w < min(i32(head.y), MAX_WAVES); w++) {
        let a = fades[base + 1u + 2u * u32(w)];
        let d = fades[base + 2u + 2u * u32(w)];
        sum += 0.5 * sin(dot(p, d.xyz) + a.w * head.z) * a.rgb;
    }
    return sum;
}

// This fragment's wave light sum, set by the colour pass before it shades (0 elsewhere).
var<private> wave_sum: vec3<f32> = vec3<f32>(0.0);

// The cloak's ripple (fx/stock_cloak.rs `shimmer_alpha`, read from the executables, static): the opacity `a` at the
// point `n` (0..1 in the part's bounding box, on the engine's axes) of a box of `size`, at the wave's `phase`.
fn shimmer(rule: f32, a: f32, phase: f32, n: vec3<f32>, size: vec3<f32>) -> f32 {
    let len = length(size);
    if rule < 0.5 || len <= 0.0 {
        return a;
    }
    let pi = 3.14159265;
    let gx = n.x * 0.8 * pi + phase * 1.1 + 1.0;
    let gy = n.y * 0.4 * pi + phase * 0.5 + 1.0;
    let gz = n.z * 2.0 * pi + phase * 0.3 + 1.0;
    // Roots' engine uses the three terms without their sines (the final sine of the distance stays).
    let roots = rule > 1.5;
    let sx = select(sin(gx), gx, roots);
    let sy = select(sin(gy), gy, roots);
    let sz = select(sin(gz), gz, roots);
    let v = size * vec3<f32>(0.4 * sx + n.x, 0.5 * sy + n.y, 0.8 * sz + n.z);
    let w = length(v) / len * 2.0 * pi + phase * 0.7;
    return a + sin(w) * (0.5 - abs(a - 0.5));
}

// The length of the bump map's vector at this fragment, set by the colour pass before it shades (1 without relief). The
// Stock look's N.L takes the vector as stored, as the original's per-pixel dot product does: a texel that holds no
// direction (mid grey) is unlit.
var<private> relief: f32 = 1.0;

// What a scar leaves of the highlight at this fragment.
var<private> gloss_here: f32 = 1.0;

// The unit's opacity at mesh-space point `local` of this part: with a ripple running, the cloak's (rippled) times the
// construction's; otherwise the slot's opacity.
fn unit_fade_at(local: vec3<f32>) -> f32 {
    if abs(k.uv.w) < 0.5 {
        return 1.0;
    }
    let base = unit_slot();
    let r = fades[base + SLOT_VEC4S - 1u];
    if r.w < 0.5 || k.bmin.w < 0.5 {
        return fades[base].x;
    }
    let size = max(k.bsize.xyz, vec3<f32>(1e-6));
    var n = clamp((local - k.bmin.xyz) / size, vec3<f32>(0.0), vec3<f32>(1.0));
    // STA64 mirrors the models' z (model_scene.rs): the engine's axis runs the other way.
    n.z = 1.0 - n.z;
    return clamp(shimmer(r.w, r.x, r.z, n, k.bsize.xyz), 0.0, 1.0) * r.y;
}

// This fragment's unit opacity, set by the colour pass before it shades (the slot's elsewhere).
var<private> fade_here: f32 = 1.0;

struct FragIn {
    @builtin(position) position: vec4<f32>,
    @builtin(front_facing) front: bool,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
};

// The colour pass's input: the same, with the instance (the emissive mask pass has no instance output).
struct FragInInstance {
    @builtin(position) position: vec4<f32>,
    @builtin(front_facing) front: bool,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(6) @interpolate(flat) instance_index: u32,
};

// Whether the part being drawn is a copy out of sight lit by the game's ghost lighting material (#2244): its mesh tag
// is negative and the material has one. Set by the colour pass before it shades.
var<private> ghost_mat: bool = false;

// A model out of sight carries the factor on its light as its mesh tag (the bits of the f32; 0: none, #1146); a
// negative tag asks for the ghost lighting material, its size is the factor where there is none.
fn ghost_light(instance_index: u32) -> f32 {
    let tag = get_tag(instance_index);
    return select(1.0, abs(bitcast<f32>(tag)), tag > 65535u && !ghost_mat);
}

// The lighting material's colours: the part's own, or on a copy out of sight the ghost material in their place (the
// engine swaps it in for every mesh's own in the copies' pass; read from the executables, static).
fn mat_amb() -> vec3<f32> {
    return select(k.mamb.rgb, k.gamb.rgb, ghost_mat);
}
fn mat_dif() -> vec3<f32> {
    return select(k.mdif.rgb, k.gdif.rgb, ghost_mat);
}
fn mat_spc() -> vec3<f32> {
    return select(k.mspc.rgb, k.gspc.rgb, ghost_mat);
}

// The factor on the team colour of the part being drawn: `uv.z` on a team group of a model out of sight (the
// Armada II family's `ghostTeamColorFactor`, #1790), else 1. Set by the colour pass before it shades.
var<private> team_scale: f32 = 1.0;

// The diffuse colour, a team group's scaled by `team_scale` in its stored (gamma-space) numbers, as the engine
// scales the team colour it draws a copy with.
fn tint() -> vec3<f32> {
    if team_scale == 1.0 {
        return k.tint.rgb;
    }
    return from_srgb(to_srgb(k.tint.rgb) * team_scale);
}

fn glint(n: vec3<f32>, l: vec3<f32>, v: vec3<f32>) -> f32 {
    let h = normalize(l + v);
    if dot(n, l) > 0.0 {
        return pow(max(0.0, dot(n, h)), k.misc.z);
    }
    return 0.0;
}

// Lighting.asi's highlight shoulder: the colour as it is up to the knee, then rolling
// off towards 1 with the same slope at the knee, per channel (knee >= 1: a plain clip;
// above 1.5: none).
fn shoulder(x: vec3<f32>, knee: f32) -> vec3<f32> {
    let r = max(1.0 - knee, 1e-4);
    let y = vec3<f32>(knee) + r * (vec3<f32>(1.0) - exp(-(x - vec3<f32>(knee)) / r));
    if knee > 1.5 {
        return max(x, vec3<f32>(0.0));
    }
    if knee >= 1.0 {
        return clamp(x, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return mix(max(x, vec3<f32>(0.0)), y, step(vec3<f32>(knee), x));
}

fn map_depth(px: vec2<i32>) -> f32 {
    let dim = vec2<i32>(textureDimensions(smap));
    let t = textureLoad(smap, clamp(px, vec2<i32>(0), dim - vec2<i32>(1)), 0);
    return t.r + t.g / 2048.0;
}

// How much of the Key reaches a point: 3x3 texels weighted by where it falls (16 taps),
// the point pushed off the surface along its normal (a texel, more at a grazing angle)
// so a hull does not shadow itself.
fn map_shadow(wp: vec3<f32>, n: vec3<f32>) -> f32 {
    if k.shp.x <= 0.0 {
        return 1.0;
    }
    let to_key = -normalize(vec3<f32>(k.sh[2].x, k.sh[2].y, k.sh[2].z));
    let ndl = dot(n, to_key);
    let texel_w = k.shp.y / max(length(vec3<f32>(k.sh[0].x, k.sh[0].y, k.sh[0].z)), 1e-9);
    let off = texel_w * (0.5 + 1.5 * sqrt(saturate(1.0 - ndl * ndl)));
    let q = vec4<f32>(wp + n * off, 1.0);
    let sc = vec3<f32>(dot(q, k.sh[0]), dot(q, k.sh[1]), dot(q, k.sh[2]));
    if sc.x <= 0.0 || sc.x >= 1.0 || sc.y <= 0.0 || sc.y >= 1.0 {
        return 1.0;
    }
    let size = vec2<f32>(textureDimensions(smap));
    let tt = sc.xy * size - 0.5;
    let f = fract(tt);
    let b = vec2<i32>(floor(tt));
    let d = sc.z - k.shp.z;
    var lit = 0.0;
    for (var y = -1; y <= 2; y++) {
        let wy = select(select(1.0, f.y, y == 2), 1.0 - f.y, y == -1);
        for (var x = -1; x <= 2; x++) {
            let wx = select(select(1.0, f.x, x == 2), 1.0 - f.x, x == -1);
            let z = map_depth(b + vec2<i32>(x, y));
            lit += select(0.0, 1.0, d <= z) * wx * wy;
        }
    }
    return lit / 9.0;
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), 12.92 * x, x <= vec3<f32>(0.0031308));
}

fn from_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// A specular map's highlight (A2FOExtensions): per light, its colour times (N.H)^power, front
// facing, times the highlight colour and the
// map's RGB. The lights are the look's own (`dvec`, `dcol`).
fn mapped_highlight(n: vec3<f32>, wp: vec3<f32>, mask: vec3<f32>) -> vec3<f32> {
    let v = normalize(view.world_position - wp);
    // The mapped defaults, or the authored Phong values when enabled.
    let col = k.mhl.rgb;
    let pw = k.mhl.w;
    if pw <= 0.0 || max(col.x, max(col.y, col.z)) <= 0.0 {
        return vec3<f32>(0.0);
    }
    var spec = vec3<f32>(0.0);
    for (var j = 0; j < 4; j++) {
        let l = k.dvec[j].xyz;
        if dot(n, l) > 0.0 {
            spec += k.dcol[j].rgb * pow(max(0.0, dot(n, normalize(l + v))), pw);
        }
    }
    return spec * col * mask;
}

// The emissive map added to a finished colour, in display values, clipped at 1 (self-lit).
fn add_emissive(c: vec3<f32>, em: vec3<f32>) -> vec3<f32> {
    if k.map.y < 0.5 || all(em == vec3<f32>(0.0)) {
        return c;
    }
    return from_srgb(clamp(to_srgb(c) + to_srgb(em), vec3<f32>(0.0), vec3<f32>(1.0)));
}

// One point light (a nebula's, a shot's, an object's) on a Stock surface (render/stock/nebula_light.rs, `reaches`): N.L, full up to
// the falloff start, then linear to nothing over the falloff range; lighting model 1 divides it by the
// distance once more (the engine's routine for that model, bug-compatible); model 0 takes none.
fn nebula_light(n: vec3<f32>, wp: vec3<f32>, j: i32) -> vec3<f32> {
    let model = k.nmod.x;
    let to = nebula.pos[j].xyz - wp;
    let d = length(to);
    let start = nebula.pos[j].w;
    let range = nebula.col[j].w;
    if model < 0.5 || d <= 0.0 || d >= start + range {
        return vec3<f32>(0.0);
    }
    var f = dot(n, to / d);
    if f <= 0.0 {
        return vec3<f32>(0.0);
    }
    if d >= start { f = f * (1.0 - (d - start) / range); }
    if model < 1.5 { f = f / d; }
    return mat_dif() * nebula.col[j].rgb * f;
}

// Every point light that reaches `wp` (render/stock/nebula_light.rs): the lights of the point's grid cell, in their order,
// at most LIGHT_CELL_MAX of them.
fn point_lights(n: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let at = vec2<i32>(floor((wp.xz - nebula.grid.xy) * nebula.grid.zw));
    if nebula.head.x < 0.5 || any(at < vec2<i32>(0)) || any(at >= vec2<i32>(LIGHT_GRID)) {
        return sum;
    }
    let cell = u32(at.y * LIGHT_GRID + at.x);
    var left = LIGHT_CELL_MAX;
    for (var w = 0u; w < min(u32(nebula.head.y), LIGHT_CELL_WORDS); w++) {
        var bits = nebula.cells[cell][w / 4u][w % 4u];
        while bits != 0u && left > 0 {
            sum += nebula_light(n, wp, i32(w * 32u + firstTrailingBit(bits)));
            bits &= bits - 1u;
            left -= 1;
        }
    }
    return sum;
}

// Stock: the original engine's fixed-function lighting from the SOD material, per light
// diffuse colour times N.L, specular added after the texture, the lit colour clipped at 1.
fn shade_stock(n: vec3<f32>, wp: vec3<f32>, t: vec4<f32>, sm: vec3<f32>, em: vec3<f32>) -> vec4<f32> {
    let v = normalize(view.world_position - wp);
    // What the surface has without a light: the scene's ambient colour plus the material's (a team face's is black).
    var base = mat_amb() + k.amb.rgb;
    // A bump-mapped part of the Armada II family takes no ambient light, the scene's or the material's (measured on
    // Armada II, Fleet Operations 4 and Roots; Fleet Operations 3.x read from the executable, static).
    // The even light of STA64's own scenes without a map reaches it all the same.
    if k.nmod.z > 0.5 {
        base = select(vec3<f32>(0.0), k.amb.rgb, k.nmod.z > 1.5);
    }
    // The lights' part, times the diffuse colour.
    var dif = vec3<f32>(0.0);
    var spec = vec3<f32>(0.0);
    let count = i32(k.dvec[0].w);
    for (var j = 0; j < count; j++) {
        let l = k.dvec[j].xyz;
        let c = k.dcol[j].rgb;
        dif += mat_dif() * c * max(0.0, dot(n, l)) * relief;
        let h = normalize(l + v);
        if dot(n, l) > 0.0 {
            spec += c * pow(max(0.0, dot(n, h)), k.mspc.a);
        }
    }
    // The point lights (nebulae, shots, objects), added to the same sum as the directional ones.
    dif += point_lights(n, wp) * relief;
    // The unit's wave lights, added before the clamp (a negative half darkens) in their own colour, whatever the
    // diffuse colour; model 0 takes none (below).
    base += wave_sum;
    // Lighting model 0 (`cut.w` 1): drawn unlit, the colour is the material's diffuse, no ambient and no N.L
    // (render/stock/hulls.rs).
    if k.cut.w > 0.5 {
        base = vec3<f32>(0.0);
        dif = mat_dif();
    }
    // The engine multiplies the colours as stored (gamma-space numbers, no linear light):
    // the texture and the team colour are taken as such, the result goes out as such.
    let ts = to_srgb(t.rgb);
    let colour = to_srgb(tint());
    // A team face's diffuse colour is the team colour: it colours the light and not the ambient. Elsewhere the part's
    // own colour (white on a SOD's ordinary group) lies over the whole.
    var over = colour;
    if k.mdif.a > 0.5 {
        dif *= colour;
        over = vec3<f32>(1.0);
    }
    // A part drawn with relief has no team colour at all (same grades as its ambient above).
    if k.nmod.z > 0.5 {
        over = vec3<f32>(1.0);
    }
    // Every install: the engine clamps the summed vertex light to [0, 1] before the texture (read from the
    // executable, static: Armada I's vertex lighting, and Armada II's software vertex lighting for every model;
    // the fixed-function path clamps its lit vertex colour too). Map lights and nebula lights above 1 saturate.
    let sum = clamp(base + dif, vec3<f32>(0.0), vec3<f32>(1.0));
    var highlight = spec * mat_spc() * k.misc.y * gloss_here;
    // A copy's highlight is the ghost material's, not a specular map's.
    if k.map.x > 0.5 && !ghost_mat {
        highlight = mapped_highlight(n, wp, sm);
    }
    let lit = ts * over * sum + highlight;
    let c = clamp(mix(lit, ts * max(k.amb.a, 1.0), saturate(t.a * min(k.amb.a, 1.0))), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(add_emissive(from_srgb(c), em), k.misc.x * fade_here);
}

// Everything after the normal: the lights, the texture, the night lights.
fn shade(n: vec3<f32>, wp: vec3<f32>, t: vec4<f32>, sm: vec3<f32>, em: vec3<f32>) -> vec4<f32> {
    if k.mamb.a > 0.5 {
        return shade_stock(n, wp, t, sm, em);
    }
    let v = normalize(view.world_position - wp);
    var sum = k.amb.rgb;
    var spec = vec3<f32>(0.0);
    let key = mix(1.0, map_shadow(wp, n), k.shp.w);
    for (var j = 0; j < 4; j++) {
        let l = k.dvec[j].xyz;
        let c = k.dcol[j].rgb * mix(1.0, k.misc.w * key, k.dcol[j].a);
        sum += c * max(0.0, dot(n, l));
        spec += c * glint(n, l, v);
    }
    sum += k.rim.rgb * pow(1.0 - saturate(dot(n, v)), k.rim.a);
    let gloss = dot(t.rgb, vec3<f32>(0.299, 0.587, 0.114));
    var highlight = spec * k.misc.y * gloss * gloss_here;
    if k.map.x > 0.5 {
        highlight = mapped_highlight(n, wp, sm);
    }
    let lit = t.rgb * tint() * max(sum, vec3<f32>(0.0)) + highlight;
    let glow = t.rgb * max(k.amb.a, 1.0);
    let c = shoulder(mix(lit, glow, saturate(t.a * min(k.amb.a, 1.0))), k.cut.z);
    return vec4<f32>(add_emissive(c, em), k.misc.x * fade_here);
}

// A2FO's channels use the brightest component, with intensity applied to display bytes.
fn mapped_emission(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, bloom: bool) -> vec3<f32> {
    let gains = array<f32,6>(k.emission_a.x, k.emission_a.y, k.emission_a.z, k.emission_a.w, k.emission_b.x, k.emission_b.y);
    var emission = vec3<f32>(0.0);
    var engine_halo = vec3<f32>(0.0);
    for (var layer = 0; layer < 6; layer++) {
        if gains[layer] > 0.0 {
            let texel = textureSampleGrad(emit_map, emit_sampler, uv, layer, dx, dy).rgb;
            let display = to_srgb(texel) * gains[layer];
            emission = max(emission, display);
            if bloom && layer < 2 && k.emission_b[layer + 2] > 0.0 {
                // Keep the extra energy after display clipping, even for a saturated texel.
                let engine = from_srgb(min(display, vec3<f32>(1.0)));
                engine_halo = max(engine_halo, engine * (1.0 + k.emission_b[layer + 2]));
            }
        }
    }
    return max(from_srgb(min(emission, vec3<f32>(1.0))), engine_halo);
}

// The camera's private bloom source. Share UVs, alpha coverage and live
// subsystem weights with the visible hull so both passes agree.
@if(EMISSIVE_MASK)
@fragment
fn emissive_mask(i: FragIn) -> @location(0) vec4<f32> {
    let uv = i.uv + k.uv.xy;
    let alpha = textureSampleBias(tex, tex_sampler, uv, k.nmod.w).a;
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    if k.cut.x > 0.5 && alpha < 0.5 {
        discard;
    }
    // Encode 0..3 linear light for the 10-bit mask. The downsample pass decodes it.
    // A faded unit's glow fades with its hull.
    return vec4<f32>(mapped_emission(uv, dx, dy, true) / 3.0 * unit_fade(), 1.0);
}

// The depth a bitten hull's fragment is at: the crater wall's where it shows one.
var<private> depth_here: f32 = 0.0;

struct BittenOut {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@if(SCAR_BITE)
@fragment
fn fragment(i: FragInInstance) -> BittenOut {
    let c = hull_colour(i);
    return BittenOut(c, depth_here);
}

@if(!SCAR_BITE)
@fragment
fn fragment(i: FragInInstance) -> @location(0) vec4<f32> {
    return hull_colour(i);
}

fn hull_colour(i: FragInInstance) -> vec4<f32> {
    let uv = i.uv + k.uv.xy;
    let wp = i.world_position.xyz;
    var nn = normalize(i.world_normal);
    if !i.front {
        nn = -nn;
    }
    // All lookups and derivatives up front (uniform control flow).
    var t = textureSampleBias(tex, tex_sampler, uv, k.nmod.w);
    let m0 = textureSample(nmap, nmap_sampler, uv).rgb * 2.0 - vec3<f32>(1.0);
    var sm = textureSample(spec_map, map_sampler, uv).rgb;
    let dp1 = dpdx(wp);
    let dp2 = dpdy(wp);
    let du1 = dpdx(uv);
    let du2 = dpdy(uv);
    var em = vec3<f32>(0.0);
    if k.map.y > 0.5 {
        em = mapped_emission(uv, du1, du2, false);
    }
    if k.cut.x > 0.5 && t.a < 0.5 {
        discard;
    }
    var n = nn;
    if k.cut.y > 0.0 {
        // The tangent frame from the screen-space derivatives (no tangents stored): the directions in which u and v
        // grow on the surface, each of length 1 whatever the texture's stretch. The determinant's sign keeps them
        // right on mirrored UVs, on back faces and on a mirrored model.
        let d = sign(du1.x * du2.y - du1.y * du2.x);
        let pu = (dp1 * du2.y - dp2 * du1.y) * d;
        let pv = (dp2 * du1.x - dp1 * du2.x) * d;
        let tu = pu - nn * dot(nn, pu);
        let tv = pv - nn * dot(nn, pv);
        var m = m0;
        m.x *= k.cut.y;
        m.y *= k.cut.y;
        // The uploaded map's y runs up the image (against v), as Bevy's normal maps do.
        let nb = tu / max(length(tu), 1e-20) * m.x - tv / max(length(tv), 1e-20) * m.y + nn * m.z;
        let l = length(nb);
        relief = l;
        // A texel that holds no direction (mid grey) keeps the surface's own normal: its few hundredths of length
        // are rounding, not a slope. Only the Refit look shows it, Stock multiplies by the length.
        if l > 0.05 {
            n = nb / l;
        }
    }
    let tag = get_tag(i.instance_index);
    team_scale = select(1.0, k.uv.z, tag > 65535u && k.tint.w > 0.5);
    ghost_mat = tag > 65535u && bitcast<f32>(tag) < 0.0 && k.gamb.w > 0.5 && k.mamb.a > 0.5;
    if abs(k.uv.w) > 0.5 {
        let local = (get_local_from_world(i.instance_index) * vec4<f32>(wp, 1.0)).xyz;
        // A copy runs nothing: no wave lights on it.
        if k.mamb.a > 0.5 && !ghost_mat {
            wave_sum = unit_waves(local);
        }
        fade_here = unit_fade_at(local);
    }
    var glow = vec3<f32>(0.0);
    var at = wp;
    depth_here = i.position.z;
    if is_scar(tag) && scars_on() && k.nmod.y < 0.5 {
        let to_local = get_local_from_world(i.instance_index);
        let to_world = get_world_from_local(i.instance_index);
        let scale = length(to_local[0].xyz);
        let local = (to_local * vec4<f32>(wp, 1.0)).xyz;
        let eye = (to_local * vec4<f32>(view.world_position, 1.0)).xyz;
        let px = max(length(dp1), length(dp2)) * scale;
        let turn = mat3x3<f32>(to_world[0].xyz, to_world[1].xyz, to_world[2].xyz);
        var b: Burnt;
        if k.map.z > 0.5 && bitten(tag, local) {
            discard;
        }
        if k.map.z > 0.5 && !i.front {
            // The hull's inner side: seen only through a bite, whose wall stands before it.
            let wall = bite_wall(tag, local, eye);
            if wall.spot == -1 {
                discard;
            }
            if wall.spot >= 0 {
                b = wall_look(tag, wall.spot, wall.at, px);
                at = (to_world * vec4<f32>(wall.at, 1.0)).xyz;
                let clip = view.clip_from_world * vec4<f32>(at, 1.0);
                depth_here = clip.z / clip.w;
            } else {
                b = lining(tag, local, normalize(n * turn), px);
            }
            t = vec4<f32>(b.albedo, 0.0);
            relief = 1.0;
        } else {
            // The side seen, also where a model's normals point away from the faces it draws.
            let skin = normalize(n * turn);
            let face = cross(dp1, dp2) * turn;
            let toward = sign(dot(face, eye - local)) * sign(dot(face, skin));
            b = burn(tag, local, skin, skin * toward, eye, px, t.rgb);
            t = vec4<f32>(b.albedo, t.a * b.night);
        }
        n = normalize(turn * b.normal);
        sm *= b.gloss;
        em *= b.night;
        glow = b.glow;
        gloss_here = b.gloss;
    }
    var c = shade(n, at, t, sm, em);
    c = vec4<f32>(c.rgb + glow, c.a);
    let out = vec4<f32>(c.rgb * ghost_light(i.instance_index), c.a);
    // An additive group adds its lit colour whatever the texture's alpha holds (zero alpha: the premultiplied blend
    // then only adds); a blended one covers by the texture's alpha, a `translucent` one by one half of it and a
    // `fog` one by three tenths of it.
    if k.nmod.y > 2.5 {
        return vec4<f32>(out.rgb, out.a * t.a * select(0.5, 0.3, k.nmod.y > 3.5));
    }
    if k.nmod.y > 1.5 {
        return vec4<f32>(out.rgb, out.a * t.a);
    }
    if k.nmod.y > 0.5 {
        return vec4<f32>(out.rgb * out.a, 0.0);
    }
    return out;
}
