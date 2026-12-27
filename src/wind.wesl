import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput},
    mesh_functions,
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: vec4<f32>;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let world_from_local = mesh_functions::get_world_from_local(vertex.instance_index);
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    // Gusts roll across the meadow; only the free ends of the blades move.
    let t = globals.time;
    let gust = 0.6 + 0.4 * sin(t * 0.23 + world.x * 0.15 + world.z * 0.1);
    let wave = sin(t * 1.6 + world.x * 1.9 + world.z * 1.3) + 0.4 * sin(t * 3.1 + world.z * 3.7);
    let bend = vertex.color.a * wind.x * gust * wave;
    world.x += bend;
    world.z += bend * 0.5;
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, vertex.instance_index);
    out.color = vertex.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex.instance_index;
    return out;
}
