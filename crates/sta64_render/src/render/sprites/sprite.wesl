// Sprite nodes' fragment shader (ADR 0009, S3).
//
// Source: `bevy_pbr` 0.20.1, `src/render/pbr.wesl`, lines 1 to 114 (the whole file; its
// `fragment` is the forward path). Bevy's licence is MIT OR Apache-2.0; the MIT notice is in
// `sprite.NOTICE.md` next to this file. The `PREPASS_PIPELINE` (deferred) branches are carried
// verbatim and never compiled here: `SpriteTint` replaces only the forward fragment shader, and
// the prepass of cut-out looks keeps Bevy's own prepass shader.
//
// Changes against the source:
// - `package::` in the imports reads `bevy_pbr::` (this file is outside that crate);
// - declarations marked `// STA64`: the `get_tag` import, and the colour buffer in two branches
//   (`SpriteTint`, `render/sprites/material.rs`; ADR 0009 S2 and S3 as amended 2026-11-23):
//   `BINDLESS`: an index table at binding 100 (one entry) and the buffer as a storage binding
//   array at binding 101, read through the material slot Bevy keeps per instance;
//   otherwise (the fallback): the buffer as a plain storage binding at binding 50;
//   `sprite_colour(instance_index)` reads the node's slot, by its mesh tag, in either form;
// - the one added line, after `pbr_input_from_standard_material`, also marked `// STA64`:
//     pbr_input.material.base_color = pbr_input.material.base_color * sprite_colour(in.instance_index);
//   The look's material colour is exactly 1, so this multiplies the same two values as Bevy's
//   per-node material path does, in the other order (S3).
//
// Byte equality with the per-node path also rests on what sprite looks never use (see
// `look_material` in `material.rs`): no vertex colours (Bevy multiplies them into the base colour
// before the added line), unlit looks (lighting would round the product differently), no
// alpha-to-coverage, and cut-out looks whose slots hold alpha exactly 1 (Bevy's own prepass,
// which cut-out looks keep, discards on the look's alpha without the slot).
//
// Re-diff against Bevy's `pbr.wesl` on every Bevy upgrade (docs/ARCHITECTURE.md, "Bevy upgrade
// checklist"); the GPU byte-equality test in `render/sprites/gpu_tests.rs` is the proof on an
// adapter. The binding and the buffer layout are internal, not a mod interface (ADR 0009).

import bevy_pbr::{
    render::{
        pbr_types,
        pbr_functions::alpha_discard,
        pbr_fragment::pbr_input_from_standard_material,
    },
    decal::clustered::apply_decals,
};
// STA64: the mesh tag holds the node's slot in the colour buffer.
import bevy_pbr::render::mesh_functions::get_tag;

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@if(MESHLET_MESH_MATERIAL_PASS)
import bevy_pbr::meshlet::visibility_buffer_resolve::resolve_vertex_output;

@if(MATERIAL_OIT_ENABLED)
import bevy_core_pipeline::oit::draw::oit_draw;

@if(FORWARD_DECAL)
import bevy_pbr::decal::forward::get_forward_decal_info;

// STA64: one linear colour per sprite node, indexed by its mesh tag (`SpriteSlots`); bindless where
// the device supports it, else the plain fallback binding.
@if(BINDLESS && !PLAIN_COLOUR) {
struct SpriteTintIndices {
    colours: u32,   // 50
}
struct SpriteColours {
    c: array<vec4<f32>>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> sprite_tint_indices: array<SpriteTintIndices>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> sprite_colours: binding_array<SpriteColours>;
}
@if(!BINDLESS && !PLAIN_COLOUR)
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<storage, read> sprite_colours: array<vec4<f32>>;

@if(BINDLESS && !PLAIN_COLOUR)
fn sprite_colour(instance_index: u32) -> vec4<f32> {
    let slot = bevy_pbr::render::mesh_bindings::mesh[instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    return sprite_colours[sprite_tint_indices[slot].colours].c[get_tag(instance_index)];
}
@if(!BINDLESS && !PLAIN_COLOUR)
fn sprite_colour(instance_index: u32) -> vec4<f32> {
    return sprite_colours[get_tag(instance_index)];
}

// The stored (display) number of a linear value.
@if(STORED_OUT)
fn stored_number(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * c, c <= vec3<f32>(0.0031308));
}

@fragment
fn fragment(
@if(MESHLET_MESH_MATERIAL_PASS)
    @builtin(position) frag_coord: vec4<f32>,
@if(!MESHLET_MESH_MATERIAL_PASS)
    vertex_output: VertexOutput,
@if(!MESHLET_MESH_MATERIAL_PASS)
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
@if(MESHLET_MESH_MATERIAL_PASS)
    let vertex_output = resolve_vertex_output(frag_coord);
@if(MESHLET_MESH_MATERIAL_PASS)
    let is_front = true;

    var in = vertex_output;

    // If we're in the crossfade section of a visibility range, conditionally
    // discard the fragment according to the visibility pattern.
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

@if(FORWARD_DECAL)
    let forward_decal_info = get_forward_decal_info(in);
@if(FORWARD_DECAL)
    in.world_position = forward_decal_info.world_position;
@if(FORWARD_DECAL)
    in.uv = forward_decal_info.uv;

    // generate a PbrInput struct from the StandardMaterial bindings
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    // STA64: the node's colour (ADR 0009, S3). `PLAIN_COLOUR`: a drawing without a slot (`facing.rs`).
@if(!PLAIN_COLOUR)
    pbr_input.material.base_color = pbr_input.material.base_color * sprite_colour(in.instance_index);

    // alpha discard
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // clustered decals
    apply_decals(&pbr_input);

    // write the gbuffer, lighting pass id, and optionally normal and motion_vector textures
@if(PREPASS_PIPELINE)
    let out = deferred_output(in, pbr_input);
    // in forward mode, we calculate the lit color immediately, and then apply some post-lighting effects here.
    // in deferred mode the lit color and these effects will be calculated in the deferred lighting shader
@if(!PREPASS_PIPELINE)
    var out: FragmentOutput;
@if(!PREPASS_PIPELINE)
    if (pbr_input.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }

    // apply in-shader post processing (fog, alpha-premultiply, and also tonemapping, debanding if the camera is non-hdr)
    // note this does not include fullscreen postprocessing effects like bloom.
@if(!PREPASS_PIPELINE && !STORED_OUT)
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    // STA64: in the stored blending (`stored_blend.rs`) the stored number of the colour goes out instead, for the blend
    // the pipeline has: an added colour times its alpha, covering nothing.
@if(!PREPASS_PIPELINE && STORED_OUT) {
    let stored = stored_number(out.color.rgb);
    let mode = pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ADD {
        out.color = vec4<f32>(stored * out.color.a, 0.0);
    } else {
        out.color = vec4<f32>(stored, out.color.a);
    }
}

@if(MATERIAL_OIT_ENABLED) {
    let alpha_mode = pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
    if alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND {
        // The fragments will only be drawn during the oit resolve pass.
        oit_draw(in.position, vec4(out.color.rgb * out.color.a, out.color.a));
        discard;
    }
    // Both `Premultiplied` and `Add` colors are premultiplied in `premultiply_alpha()`
    if alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_PREMULTIPLIED
        || alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ADD {
        // The fragments will only be drawn during the oit resolve pass.
        oit_draw(in.position, out.color);
        discard;
    }
}

@if(FORWARD_DECAL)
        out.color.a = min(forward_decal_info.alpha, out.color.a);

        return out;
}
