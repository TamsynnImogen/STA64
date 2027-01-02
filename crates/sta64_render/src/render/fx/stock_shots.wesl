// The Stock look's weapon shots: a textured quad, unlit, texture times vertex colour,
// added to the frame. The pipeline blends source ONE, destination ONE minus the source's
// alpha (`stock_shots.rs`); an additive drawing outputs alpha 0, so it adds exactly and the
// texture's alpha darkens nothing. A shot sprite whose material blends (flags.w 1) outputs
// its colour times its alpha with that alpha; one that cuts out (flags.w 2) drops texels
// below half alpha and covers the frame with the rest.
//
// The mesh carries the quad's own coordinates: u along a ribbon or streak (0..1, or
// 0..n repeats for a tiled sprite), v across it; a billboard 0..1 both ways. The
// sprite's texture rectangle, flipbook frame included, is one uniform per sprite, so all
// shots of a sprite show the same frame. No fog, no lighting, no tone shaping.

import bevy_pbr::render::mesh_view_bindings::view;

struct Params {
    // Texture rectangle u, v, width, height in texture space. A tiled sprite takes only u, v and the height: one
    // repeat is the whole page across, from the rectangle's left edge.
    rect: vec4<f32>,
    // x: 1 when u repeats. y: 1 for a textured cap, 2 for a smooth ripple, 3 for an original shield effect (the tint
    // multiplies the texture's stored numbers, not its light). z: ripple age (0..1).
    // w: the sprite's blend: 0 additive, 1 alpha blended, 2 cut out at half alpha.
    flags: vec4<f32>,
    // rgb multiplies the texture and the vertex colour (white for a shot; the shield cap's colour and gain).
    tint: vec4<f32>,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> k: Params;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var shot_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var shot_sampler: sampler;

struct FragIn {
    @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(5) color: vec4<f32>,
};

// The stored (display) number of a linear value, and back.
fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308));
}

fn from_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Whether the drawing goes into the frame's stored numbers (`stored_blend.rs`): it is then written as the stored number
// of its colour, so that several of them add and blend as the original engines do, and its colours multiply as stored
// numbers too (`tint` holds a stored number, the vertex colour is light).
@if(STORED_OUT)
const STORED: bool = true;
@if(!STORED_OUT)
const STORED: bool = false;

// The light the frame takes: the colour times its coverage, and the coverage (0 for an additive drawing).
fn shade(in: FragIn) -> vec4<f32> {
    if k.flags.y > 1.5 && k.flags.y < 2.5 {
        // Axial falloff is proportional to the squared chord distance from the cap's pole.
        let radial = sqrt(max(0.0, 1.0 - in.color.r));
        let phase = k.flags.z;
        let ring_radius = mix(0.10, 0.94, phase);
        let ring_width = mix(0.14, 0.09, phase);
        let width = max(ring_width, 0.5 * fwidth(radial));
        let band = (radial - ring_radius) / width;
        let ring = exp(-band * band) * (ring_width / width);
        let centre = exp(-26.0 * radial * radial) * (1.0 - smoothstep(0.03, 0.34, phase));
        let strength = max(0.48 * ring * smoothstep(0.02, 0.23, phase), 0.46 * centre);
        let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
        let facing = abs(dot(normalize(in.world_normal), to_eye));
        let rim = 1.0 - smoothstep(0.78, 1.0, radial);
        let fade = rim * smoothstep(0.0, 0.30, facing) * (1.0 - smoothstep(0.52, 1.0, phase));
        return vec4<f32>(k.tint.rgb * strength * fade, 0.0);
    }
    // The derivatives come from the unwrapped coordinate, so a repeat's seam does not pick a coarse mip.
    var span = k.rect.zw;
    if k.flags.x > 0.5 {
        span.x = 1.0;
    }
    let dx = dpdx(in.uv) * span;
    let dy = dpdy(in.uv) * span;
    var uv = k.rect.xy + in.uv * span;
    if k.flags.x > 0.5 {
        uv.x = fract(uv.x);
    }
    let texel = textureSampleGrad(shot_texture, shot_sampler, uv, dx, dy);
    if k.flags.y > 2.5 {
        // The original engines multiply colours as stored and clamp at full.
        let product = to_srgb(texel.rgb) * in.color.rgb * k.tint.rgb;
        return vec4<f32>(from_srgb(clamp(product, vec3<f32>(0.0), vec3<f32>(1.0))), 0.0);
    }
    if k.flags.y > 0.5 {
        let size = vec2<f32>(textureDimensions(shot_texture));
        let footprint = max(length(dx * size), length(dy * size));
        let softened = textureSampleLevel(shot_texture, shot_sampler, uv, 1.5).rgb;
        let light = mix(softened, texel.rgb, smoothstep(0.35, 0.9, footprint));
        let to_eye = normalize(view.world_position.xyz - in.world_position.xyz);
        let facing = abs(dot(normalize(in.world_normal), to_eye));
        let fade = smoothstep(0.0, 0.24, in.color.r) * smoothstep(0.0, 0.22, facing);
        return vec4<f32>(light * k.tint.rgb * fade, 0.0);
    }
    let emission = select(texel.rgb * in.color.rgb * k.tint.rgb, from_srgb(to_srgb(texel.rgb) * to_srgb(in.color.rgb) * k.tint.rgb), STORED);
    if k.flags.w > 1.5 {
        if texel.a < 0.5 {
            discard;
        }
        return vec4<f32>(emission, 1.0);
    }
    if k.flags.w > 0.5 {
        return vec4<f32>(emission * texel.a, texel.a);
    }
    return vec4<f32>(emission, 0.0);
}

@fragment
fn fragment(in: FragIn) -> @location(0) vec4<f32> {
    let c = shade(in);
    if !STORED {
        return c;
    }
    return vec4<f32>(select(to_srgb(c.rgb), to_srgb(c.rgb / max(c.a, 1.0e-6)) * c.a, c.a > 0.0), c.a);
}
