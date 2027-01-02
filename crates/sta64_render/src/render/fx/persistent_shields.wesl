// A quiet, constant shield shell: only its camera-facing silhouette is lit.
// Independent of hit shaders and native game assets.
struct Params { eye: vec4<f32>, };
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> k: Params;

struct FragIn {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
};

// Whether the shell goes into the frame's stored numbers (`stored_blend.rs`): it is then written as the stored number of its
// light.
@if(STORED_OUT)
const STORED: bool = true;
@if(!STORED_OUT)
const STORED: bool = false;

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308));
}

@fragment
fn fragment(in: FragIn) -> @location(0) vec4<f32> {
    let sight = normalize(k.eye.xyz - in.world_position.xyz);
    let facing = abs(dot(normalize(in.world_normal), sight));
    let rim = smoothstep(0.3, 0.85, 1.0 - facing);
    let light = vec3<f32>(0.36, 0.69, 1.0) * rim * rim * 0.24;
    return vec4<f32>(select(light, to_srgb(light), STORED), 0.0);
}
