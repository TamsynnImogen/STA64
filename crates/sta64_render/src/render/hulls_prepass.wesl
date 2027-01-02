// Hulls, depth prepass of a cut-out part: the colour pass's alpha test, so a texel it rejects writes no
// depth and what lies behind it (a moon's glow shell, the sky) is not hidden by it. Bevy runs this only for
// a mask material (`HullMaterial::alpha_mode`); an opaque part keeps the depth-only pipeline, as long as no
// camera has a normal, motion-vector or deferred prepass and no unclipped-depth emulation runs (else this
// output-less shader is used for every hull part and breaks every hull's prepass pipeline). Bevy's shadow
// depth pass would use it too if a light enabled shadow maps (none does; the ship shadows are separate).
// The uniform struct is the front of `HullParams` (the buffer is larger), down to the texture bias.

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
    @location(0) uv: vec2<f32>,
};

@fragment
fn fragment(i: FragIn) {
    let t = textureSampleBias(tex, tex_sampler, i.uv + k.uv.xy, k.nmod.w);
    if k.cut.x > 0.5 && t.a < 0.5 {
        discard;
    }
}
