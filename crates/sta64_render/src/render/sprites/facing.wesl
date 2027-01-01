// The vertex stage of everything that faces the camera (`render/sprites/facing.rs`): each view turns the
// quad to itself, so a second view (the action window, a preview) sees it face on as the map view
// does.
//
// Source: `bevy_pbr` 0.20.1, `src/render/mesh.wesl`, the `vertex` function (its morph and skin
// branches left out: nothing drawn through this stage is skinned or morphed). Bevy's licence is
// MIT OR Apache-2.0; the MIT notice is in `sprite.NOTICE.md` next to this file. A mesh without tangents goes
// through Bevy's own statements and nothing else, so its picture is the default stage's.
//
// A mesh that faces the camera says so in its tangent's w (`facing.rs`, `Kind`); the CPU has
// already laid it out for the map camera, and this stage keeps those positions wherever the view
// it draws for agrees with them (so the map view's picture is the CPU's, to the bit) and lays the
// quad out again from its own view where it does not:
//
// 1: an instance that is one board (the unit quad, turned on the CPU by `sprites::face_camera`):
//    screen-aligned, its local x along the view's right and its local y along the view's up, at
//    the lengths of the instance's own axes.
// 2: a board in a batch mesh: the tangent's xyz is its centre, uv_b its corner's offset along the
//    view's right and up.
// 3: a ribbon's corner in a batch mesh: the tangent's xyz is the end it belongs to, the normal the
//    ribbon's direction, uv_b.x the signed half width; it lies across the line from the eye to that
//    end.
//
// Re-diff against Bevy's `mesh.wesl` on every Bevy upgrade (docs/ARCHITECTURE.md, "Bevy upgrade
// checklist").

import bevy_pbr::render::{
    mesh_functions,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    view_transformations::position_world_to_clip,
    mesh_view_bindings::view,
};

// How far the CPU's layout may be from this view's and still be kept: the cosine between an
// instance's axis and the view's (a quarter of a degree), and for a batch corner the share of its
// offset's length, with a floor in world units.
const SAME_AXIS: f32 = 0.99999;
const SAME_CORNER: f32 = 0.002;
const SAME_CORNER_FLOOR: f32 = 0.0005;

@if(VERTEX_TANGENTS && VERTEX_NORMALS && VERTEX_UVS_B)
fn facing_position(vertex_position: vec3<f32>, normal: vec3<f32>, tangent: vec4<f32>, uv_b: vec2<f32>, world_from_local: mat4x4<f32>, laid_out: vec4<f32>) -> vec4<f32> {
    let right = view.world_from_view[0].xyz;
    let up = view.world_from_view[1].xyz;
    if tangent.w == 1.0 {
        let x = world_from_local[0].xyz;
        let y = world_from_local[1].xyz;
        let sx = length(x);
        let sy = length(y);
        if abs(dot(x, right)) >= sx * SAME_AXIS && abs(dot(y, up)) >= sy * SAME_AXIS {
            return laid_out;
        }
        // A mirrored instance stays mirrored (taken as mirrored along its x).
        let mirrored = dot(cross(x, y), world_from_local[2].xyz) < 0.0;
        let along = select(sx, -sx, mirrored);
        let forward = view.world_from_view[2].xyz;
        let sz = length(world_from_local[2].xyz);
        let p = world_from_local[3].xyz + right * (vertex_position.x * along) + up * (vertex_position.y * sy) + forward * (vertex_position.z * sz);
        return vec4<f32>(p, 1.0);
    }
    if tangent.w == 2.0 || tangent.w == 3.0 {
        let anchor = (world_from_local * vec4<f32>(tangent.xyz, 1.0)).xyz;
        let cpu = (world_from_local * vec4<f32>(vertex_position - tangent.xyz, 0.0)).xyz;
        var mine: vec3<f32>;
        if tangent.w == 2.0 {
            mine = right * uv_b.x + up * uv_b.y;
        } else {
            let axis = (world_from_local * vec4<f32>(normal, 0.0)).xyz;
            let across = cross(anchor - view.world_position, axis);
            let n = length(across);
            if n <= 1.0e-12 {
                return laid_out;
            }
            mine = across * (uv_b.x / n);
        }
        if distance(cpu, mine) <= SAME_CORNER * length(mine) + SAME_CORNER_FLOOR {
            return laid_out;
        }
        return vec4<f32>(anchor + mine, 1.0);
    }
    return laid_out;
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);

    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);

@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex_in.instance_index);

@if(VERTEX_POSITIONS)
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
// FACING_CPU: a quad that writes depth in a view with a depth prepass stays where the prepass, which has
// Bevy's own vertex stage, drew it (`facing.rs`, `keep_cpu_under_a_prepass`).
@if(VERTEX_POSITIONS && VERTEX_TANGENTS && VERTEX_NORMALS && VERTEX_UVS_B && !FACING_CPU)
    out.world_position = facing_position(vertex.position, vertex.normal, vertex.tangent, vertex.uv_b, world_from_local, out.world_position);
@if(VERTEX_POSITIONS)
    out.position = position_world_to_clip(out.world_position.xyz);

@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;

// A facing mesh's tangent is its layout, not a surface tangent; nothing drawn through this stage reads one.
@if(VERTEX_TANGENTS)
    out.world_tangent = vec4<f32>(view.world_from_view[0].xyz, 1.0);

@if(VERTEX_COLORS)
    out.color = vertex.color;

@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;

@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(vertex_in.instance_index, world_from_local[3]);

    return out;
}
