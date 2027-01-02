// Hulls, depth prepass of a cut-out part: the colour pass's alpha test, so a texel it rejects writes no
// depth and what lies behind it (a moon's glow shell, the sky) is not hidden by it. Bevy runs this only for
// a mask material (`HullMaterial::alpha_mode`); an opaque part keeps the depth-only pipeline, as long as no
// camera has a normal, motion-vector or deferred prepass and no unclipped-depth emulation runs (else this
// output-less shader is used for every hull part and breaks every hull's prepass pipeline). Bevy's shadow
// depth pass would use it too if a light enabled shadow maps (none does; the ship shadows are separate).
// The uniform struct is the front of `HullParams` (the buffer is larger), down to the texture bias.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::mesh_functions::get_tag;
import bevy_pbr::render::mesh_functions::get_local_from_world;
import bevy_pbr::render::mesh_functions::get_world_from_local;
import sta64_render::render::scars::{is_scar, bitten, bite_wall};

struct HullParams {
    amb: vec4<f32>,
    tint: vec4<f32>,
    misc: vec4<f32>,
    rim: vec4<f32>,
    cut: vec4<f32>,   // x: 1 to cut out at texture alpha 0.5
    uv: vec4<f32>,    // xy: the flipbook's UV offset
    dvec: array<vec4<f32>, 16>,
    dcol: array<vec4<f32>, 16>,
    sh: array<vec4<f32>, 3>,
    shp: vec4<f32>,
    mamb: vec4<f32>,
    mdif: vec4<f32>,
    mspc: vec4<f32>,
    map: vec4<f32>,
    mhl: vec4<f32>,
    emission_a: vec4<f32>,
    emission_b: vec4<f32>,
    nmod: vec4<f32>,  // w: the level-of-detail bias, as the colour pass reads the texture
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> k: HullParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var tex: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var tex_sampler: sampler;

struct FragIn {
    @builtin(position) position: vec4<f32>,
    @builtin(front_facing) front: bool,
    @location(0) uv: vec2<f32>,
    @location(4) world_position: vec4<f32>,
    @location(7) @interpolate(flat) instance_index: u32,
};

fn cut_out(i: FragIn) {
    let t = textureSampleBias(tex, tex_sampler, i.uv + k.uv.xy, k.nmod.w);
    if k.cut.x > 0.5 && t.a < 0.5 {
        discard;
    }
}

@if(!SCAR_BITE)
@fragment
fn fragment(i: FragIn) {
    cut_out(i);
}

// A bitten hull: the colour pass's cut and its crater wall's depth, a hair farther so the colour pass is not behind it.
@if(SCAR_BITE)
@fragment
fn fragment(i: FragIn) -> @builtin(frag_depth) f32 {
    cut_out(i);
    let tag = get_tag(i.instance_index);
    var depth = i.position.z;
    if is_scar(tag) {
        let to_local = get_local_from_world(i.instance_index);
        let local = (to_local * i.world_position).xyz;
        if bitten(tag, local) {
            discard;
        }
        if !i.front {
            let wall = bite_wall(tag, local, (to_local * vec4<f32>(view.world_position, 1.0)).xyz);
            if wall.spot == -1 {
                discard;
            }
            let clip = view.clip_from_world * get_world_from_local(i.instance_index) * vec4<f32>(wall.at, 1.0);
            depth = clip.z / clip.w;
        }
    }
    return depth * 0.99999;
}
