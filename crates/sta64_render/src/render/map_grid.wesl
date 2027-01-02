// The map grid's lines (#1033): one constant colour, added to what is behind. Alpha 0: AlphaMode::Add is
// Bevy's premultiplied blend (src + dst * (1 - alpha)), so the colour is added and nothing is replaced.

struct GridParams {
    colour: vec4<f32>, // rgb, linear
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> k: GridParams;

// Under `STORED_OUT` the line is written as stored numbers, for a view that blends them (`stored_blend.rs`).
@if(STORED_OUT)
const STORED: bool = true;
@if(!STORED_OUT)
const STORED: bool = false;

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), 12.92 * x, x <= vec3<f32>(0.0031308));
}

@fragment
fn fragment() -> @location(0) vec4<f32> {
    return vec4<f32>(select(k.colour.rgb, to_srgb(k.colour.rgb), STORED), 0.0);
}
