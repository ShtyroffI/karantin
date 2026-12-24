#include <metal_stdlib>
using namespace metal;

// Must match `Vertex` in mesh.rs.
struct Vertex {
    packed_float3 position;
    packed_float3 normal;
    packed_float3 color;
};

// Must match `Scene` in renderer.rs.
struct Scene {
    float4x4 view_projection;
    float4 to_sun;
};

struct Fragment {
    float4 position [[position]];
    float3 color;
};

constant float SKY_LIGHT = 0.45;
constant float SUN_LIGHT = 0.75;
constant float4 SHADOW = float4(0.0, 0.0, 0.0, 0.42);

vertex Fragment city_vertex(uint index [[vertex_id]],
                            constant Vertex *vertices [[buffer(0)]],
                            constant Scene &scene [[buffer(1)]]) {
    Vertex corner = vertices[index];
    float sun = max(dot(float3(corner.normal), scene.to_sun.xyz), 0.0);
    Fragment out;
    out.position = scene.view_projection * float4(float3(corner.position), 1.0);
    out.color = float3(corner.color) * (SKY_LIGHT + SUN_LIGHT * sun);
    return out;
}

fragment float4 city_fragment(Fragment in [[stage_in]]) {
    return float4(in.color, 1.0);
}

// Flattens the city onto the ground along the sun rays.
vertex float4 shadow_vertex(uint index [[vertex_id]],
                            constant Vertex *vertices [[buffer(0)]],
                            constant Scene &scene [[buffer(1)]]) {
    float3 position = vertices[index].position;
    float2 ground = position.xy - scene.to_sun.xy / scene.to_sun.z * position.z;
    return scene.view_projection * float4(ground, 0.0, 1.0);
}

fragment float4 shadow_fragment() {
    return SHADOW;
}
