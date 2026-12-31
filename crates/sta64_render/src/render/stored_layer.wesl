// The stored layer's composite (`stored_layer.rs`): the scene's picture under the layer of see-through drawings,
// in the frame's stored (display) numbers, as the original engines blend them.
//
// `scene` is the scene camera's finished picture, read as light. `layer` holds, as written, the summed stored
// numbers S of what was drawn into it and its coverage A (every drawing blends "source + destination x (1 - A)").
// The pixel is stored(scene) x (1 - A) + S, clipped at full per channel, and goes out as light again for a target
// that stores it encoded.

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var layer: texture_2d<f32>;

struct ScreenIn {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308));
}

fn from_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn composite(i: ScreenIn) -> @location(0) vec4<f32> {
    let p = vec2<i32>(i.position.xy);
    let behind = textureLoad(scene, p, 0);
    let over = textureLoad(layer, p, 0);
    let stored = min(to_srgb(behind.rgb) * (1.0 - over.a) + over.rgb, vec3<f32>(1.0));
    return vec4<f32>(from_srgb(stored), max(behind.a, over.a));
}
