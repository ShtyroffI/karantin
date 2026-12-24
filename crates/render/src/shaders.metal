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

// Must match `Dot` in dots.rs.
struct Dot {
    packed_float3 start;
    packed_float3 end;
    uint look;
};

// Must match `DotStyle` in dots.rs.
struct DotStyle {
    float4 eye;
    float4 colors[3];
    float4 cloud;
    float progress;
    float pixels_per_metre;
    float person_width;
    float near_pixels;
    float far_pixels;
    float shrink_distance;
    float depth_margin;
    float glow_width;
    float glow_strength;
};

struct DotPoint {
    float4 position [[position]];
    float size [[point_size]];
    float diameter [[flat]];
    float3 color [[flat]];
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

static DotPoint dot_point(Dot dot, constant Scene &scene, constant DotStyle &style) {
    float3 place = mix(float3(dot.start), float3(dot.end), style.progress);
    DotPoint out;
    out.position = scene.view_projection * float4(place, 1.0);

    // `w` is the distance along the view direction in metres.
    float distance = out.position.w;
    float real = style.person_width * style.pixels_per_metre / distance;
    float smallest = clamp(style.near_pixels * style.shrink_distance / distance,
                           style.far_pixels, style.near_pixels);
    out.diameter = max(real, smallest);
    // One more pixel leaves room for the soft edge.
    out.size = out.diameter + 1.0;
    out.color = style.colors[dot.look].rgb;

    // A far dot is wider than a street. Its depth is taken closer to the camera,
    // so that the houses beside the street do not cut it.
    float half_width = out.diameter * 0.5 * distance / style.pixels_per_metre;
    float3 closer = place + normalize(style.eye.xyz - place) * (half_width + style.depth_margin);
    float4 moved = scene.view_projection * float4(closer, 1.0);
    out.position.z = max(moved.z, 0.0) / max(moved.w, 0.001) * out.position.w;
    return out;
}

vertex DotPoint dot_vertex(uint index [[vertex_id]],
                           constant Dot *dots [[buffer(0)]],
                           constant Scene &scene [[buffer(1)]],
                           constant DotStyle &style [[buffer(2)]]) {
    return dot_point(dots[index], scene, style);
}

fragment float4 dot_fragment(DotPoint in [[stage_in]], float2 corner [[point_coord]]) {
    float from_center = length(corner - 0.5) * (in.diameter + 1.0);
    float opacity = saturate(in.diameter * 0.5 + 0.5 - from_center);
    return float4(in.color, opacity);
}

// The glow is hidden exactly like its dot, only the point is wider.
vertex DotPoint glow_vertex(uint index [[vertex_id]],
                            constant Dot *dots [[buffer(0)]],
                            constant Scene &scene [[buffer(1)]],
                            constant DotStyle &style [[buffer(2)]]) {
    DotPoint out = dot_point(dots[index], scene, style);
    out.size = out.diameter * style.glow_width;
    return out;
}

// Brightens what is below towards the cloud colour and never darkens it, so that however many
// glows overlap, houses that are brighter than the cloud stay as they were.
fragment float4 glow_fragment(float2 corner [[point_coord]],
                              float4 below [[color(0)]],
                              constant DotStyle &style [[buffer(2)]]) {
    // 0 in the middle of the point, 1 at its edge.
    float from_center = length(corner - 0.5) * 2.0;
    float fade = saturate(1.0 - from_center * from_center);
    float3 lit = max(below.rgb, style.cloud.rgb);
    return float4(mix(below.rgb, lit, style.glow_strength * fade * fade), below.a);
}
