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
    float4 arena;
    float4 picture;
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
    float2 world;
};

constant float SKY_LIGHT = 0.45;
constant float SUN_LIGHT = 0.75;
constant float4 SHADOW = float4(0.0, 0.0, 0.0, 0.42);
// Metres over which the city turns grey at the edge of the arena.
constant float ARENA_EDGE = 7.0;
constant float3 LIGHTNESS = float3(0.299, 0.587, 0.114);

// Square curves as in color.rs: close to what the screen does.
static float3 to_screen(float3 color) {
    return sqrt(color);
}

static float3 to_light(float3 color) {
    return color * color;
}

// Makes everything outside the arena grey and dark.
static float3 arena_shade(float3 color, float2 world, constant Scene &scene) {
    float radius = scene.arena.z;
    if (radius < 0.0) {
        return color;
    }
    float past_edge = distance(world, scene.arena.xy) - radius;
    float outside = smoothstep(-ARENA_EDGE / 2.0, ARENA_EDGE / 2.0, past_edge);
    float grey = dot(to_screen(color), LIGHTNESS) * scene.arena.w;
    return mix(color, to_light(float3(grey)), outside);
}

vertex Fragment city_vertex(uint index [[vertex_id]],
                            constant Vertex *vertices [[buffer(0)]],
                            constant Scene &scene [[buffer(1)]]) {
    Vertex corner = vertices[index];
    float sun = max(dot(float3(corner.normal), scene.to_sun.xyz), 0.0);
    Fragment out;
    out.position = scene.view_projection * float4(float3(corner.position), 1.0);
    out.color = float3(corner.color) * (SKY_LIGHT + SUN_LIGHT * sun);
    out.world = float3(corner.position).xy;
    return out;
}

fragment float4 city_fragment(Fragment in [[stage_in]],
                              constant Scene &scene [[buffer(1)]]) {
    return float4(arena_shade(in.color, in.world, scene), 1.0);
}

// Must match `MarkStyle` in ground_marks.rs.
struct MarkStyle {
    float2 south_west;
    float2 extent;
    float4 zone_gain;
    float4 zone_base;
    float4 catchment_gain;
    float4 catchment_base;
};

// How much the place is in the zone and in the catchment. Four samples around it hide the
// stairs of the cells.
static float2 marks_at(float2 world, texture2d<float> marks, constant MarkStyle &style) {
    constexpr sampler smooth(filter::linear, address::clamp_to_zero);
    float2 place = (world - style.south_west) / style.extent;
    float2 half_cell = 0.5 / float2(marks.get_width(), marks.get_height());
    float2 sum = marks.sample(smooth, place + half_cell).rg
        + marks.sample(smooth, place - half_cell).rg
        + marks.sample(smooth, place + half_cell * float2(1.0, -1.0)).rg
        + marks.sample(smooth, place + half_cell * float2(-1.0, 1.0)).rg;
    return sum / 4.0;
}

// The last number of the gain is how strong the tint is.
static float3 tint(float3 color, float lightness, float4 gain, float4 base, float amount) {
    float3 tinted = saturate(gain.rgb * lightness + base.rgb);
    return mix(color, tinted, gain.a * amount);
}

fragment float4 ground_fragment(Fragment in [[stage_in]],
                                constant Scene &scene [[buffer(1)]],
                                constant MarkStyle &style [[buffer(2)]],
                                texture2d<float> marks [[texture(0)]]) {
    float2 amount = marks_at(in.world, marks, style);
    float3 screen = to_screen(in.color);
    float lightness = dot(screen, LIGHTNESS);
    screen = tint(screen, lightness, style.catchment_gain, style.catchment_base, amount.y);
    screen = tint(screen, lightness, style.zone_gain, style.zone_base, amount.x);
    return float4(arena_shade(to_light(screen), in.world, scene), 1.0);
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

// Must match `BarrierVertex` in barriers.rs.
struct BarrierVertex {
    packed_float3 position;
    float half_width;
    packed_float2 offset;
    packed_float2 glow;
    packed_float3 color;
    float smallest_half_points;
    float opacity;
};

struct BarrierPoint {
    float4 position [[position]];
    float3 color;
    float2 glow;
    float opacity;
};

vertex BarrierPoint barrier_vertex(uint index [[vertex_id]],
                                   constant BarrierVertex *vertices [[buffer(0)]],
                                   constant Scene &scene [[buffer(1)]]) {
    BarrierVertex corner = vertices[index];
    float3 place = float3(corner.position);
    float distance = max((scene.view_projection * float4(place, 1.0)).w, 0.0);
    float smallest = corner.smallest_half_points * scene.picture.z * distance / scene.picture.w;
    place.xy += float2(corner.offset) * max(corner.half_width, smallest);
    BarrierPoint out;
    out.position = scene.view_projection * float4(place, 1.0);
    out.color = float3(corner.color);
    out.glow = float2(corner.glow);
    out.opacity = corner.opacity;
    return out;
}

fragment float4 barrier_fragment(BarrierPoint in [[stage_in]]) {
    return float4(in.color, 1.0);
}

// Like the glow of a zombie: overlapping glows never get brighter than their colour.
fragment float4 barrier_glow_fragment(BarrierPoint in [[stage_in]],
                                      float4 below [[color(0)]]) {
    float fade = saturate(1.0 - length(in.glow));
    float3 lit = max(below.rgb, in.color);
    return float4(mix(below.rgb, lit, in.opacity * fade * fade), below.a);
}

// Must match `Stroke` in lines.rs.
struct Stroke {
    packed_float3 start;
    float width_points;
    packed_float3 end;
    float start_opacity;
    packed_float4 color;
};

struct StrokePoint {
    float4 position [[position]];
    float4 color;
};

// Metres along the view below which a stroke is cut, so that it never goes behind the camera.
constant float STROKE_NEAREST = 1.0;

// Two triangles. `x` goes from the start to the end, `y` from one side to the other.
constant float2 QUAD[6] = {
    float2(0.0, -1.0), float2(1.0, -1.0), float2(1.0, 1.0),
    float2(0.0, -1.0), float2(1.0, 1.0), float2(0.0, 1.0),
};

// A quad with the same width on the screen at any distance.
vertex StrokePoint stroke_vertex(uint index [[vertex_id]],
                                 constant Stroke *strokes [[buffer(0)]],
                                 constant Scene &scene [[buffer(1)]]) {
    Stroke stroke = strokes[index / 6];
    float2 corner = QUAD[index % 6];
    float4 start = scene.view_projection * float4(float3(stroke.start), 1.0);
    float4 end = scene.view_projection * float4(float3(stroke.end), 1.0);
    StrokePoint out = {};
    if (start.w < STROKE_NEAREST && end.w < STROKE_NEAREST) {
        return out;
    }
    if (start.w < STROKE_NEAREST) {
        start = mix(start, end, (STROKE_NEAREST - start.w) / (end.w - start.w));
    }
    if (end.w < STROKE_NEAREST) {
        end = mix(end, start, (STROKE_NEAREST - end.w) / (start.w - end.w));
    }

    float2 half_picture = scene.picture.xy / 2.0;
    float2 path = (end.xy / end.w - start.xy / start.w) * half_picture;
    float2 along = length(path) > 0.001 ? normalize(path) : float2(1.0, 0.0);
    float2 side = float2(-along.y, along.x);
    float half_width = stroke.width_points * scene.picture.z / 2.0;
    // The ends reach a little further, so that pieces of a path join at turns.
    float2 shift = (side * corner.y + along * (corner.x * 2.0 - 1.0) * 0.5) * half_width;

    float4 place = corner.x < 0.5 ? start : end;
    place.xy += shift / half_picture * place.w;
    out.position = place;
    out.color = float4(stroke.color);
    out.color.a *= mix(stroke.start_opacity, 1.0, corner.x);
    return out;
}

fragment float4 stroke_fragment(StrokePoint in [[stage_in]]) {
    return in.color;
}

// Must match `Blast` in effects.rs.
struct Blast {
    packed_float2 center;
    float radius;
    float age;
};

// Must match `BlastStyle` in renderer.rs.
struct BlastStyle {
    float4 core;
    float4 flash;
    float4 ring;
};

struct BlastPoint {
    float4 position [[position]];
    // 0 in the middle of the blast, 1 at its radius.
    float2 offset;
    float age [[flat]];
};

// Metres above the ground, so that the blast lies over roads.
constant float BLAST_HEIGHT = 0.5;
// Part of the life of a blast that is the flash.
constant float FLASH_END = 0.35;

vertex BlastPoint blast_vertex(uint index [[vertex_id]],
                               constant Blast *blasts [[buffer(0)]],
                               constant Scene &scene [[buffer(1)]]) {
    Blast blast = blasts[index / 6];
    float2 corner = QUAD[index % 6];
    BlastPoint out;
    out.offset = float2(corner.x * 2.0 - 1.0, corner.y);
    float2 place = float2(blast.center) + out.offset * blast.radius;
    out.position = scene.view_projection * float4(place, BLAST_HEIGHT, 1.0);
    out.age = blast.age;
    return out;
}

// A quick flash that grows to the radius, then a ring that fades.
fragment float4 blast_fragment(BlastPoint in [[stage_in]],
                               constant BlastStyle &style [[buffer(2)]]) {
    float from_center = length(in.offset);
    if (in.age < FLASH_END) {
        float grown = mix(0.45, 1.0, in.age / FLASH_END);
        float inside = from_center / grown;
        float opacity = 0.95 * (1.0 - smoothstep(0.7, 1.0, inside));
        return float4(mix(style.core.rgb, style.flash.rgb, smoothstep(0.0, 0.6, inside)), opacity);
    }
    float left = 1.0 - (in.age - FLASH_END) / (1.0 - FLASH_END);
    float ring = 1.0 - smoothstep(0.05, 0.14, abs(from_center - 0.88));
    return float4(style.ring.rgb, 0.85 * left * ring);
}

// Must match `RangeStyle` in ranges.rs.
struct RangeStyle {
    float2 south_west;
    float2 extent;
    float4 colors[5];
    float fill_opacity;
    float outline_points;
};

struct RangePoint {
    float4 position [[position]];
    float2 world;
    // 0 at the south-west corner of the grid, 1 at the north-east one.
    float2 place;
};

// Metres kept on both sides of a border. Must match `DEPTH` in ranges.rs.
constant float RANGE_DEPTH = 16.0;
constant int RANGE_KINDS = 5;

// Lies on the ground over the whole grid.
vertex RangePoint range_vertex(uint index [[vertex_id]],
                               constant Scene &scene [[buffer(1)]],
                               constant RangeStyle &style [[buffer(2)]]) {
    float2 corner = QUAD[index];
    RangePoint out;
    out.place = float2(corner.x, corner.y * 0.5 + 0.5);
    out.world = style.south_west + out.place * style.extent;
    out.position = scene.view_projection * float4(out.world, 0.0, 1.0);
    return out;
}

// How many metres inside the range of each kind, and by how much that changes over a pixel.
struct RangeSample {
    float metres[5];
    float per_pixel[5];
};

static RangeSample range_sample(float2 place, texture2d<float> first, texture2d<float> last) {
    constexpr sampler smooth(filter::linear, address::clamp_to_edge);
    float4 four = first.sample(smooth, place) * (2.0 * RANGE_DEPTH) - RANGE_DEPTH;
    float fifth = last.sample(smooth, place).r * (2.0 * RANGE_DEPTH) - RANGE_DEPTH;
    float4 four_step = sqrt(dfdx(four) * dfdx(four) + dfdy(four) * dfdy(four));
    float fifth_step = length(float2(dfdx(fifth), dfdy(fifth)));
    RangeSample out;
    for (int kind = 0; kind < RANGE_KINDS; kind++) {
        out.metres[kind] = kind < 4 ? four[kind] : fifth;
        // Far from borders nothing changes, and nothing may be divided by zero.
        out.per_pixel[kind] = max(kind < 4 ? four_step[kind] : fifth_step, 0.001);
    }
    return out;
}

// Lays one colour over those already gathered. `sum` holds colour times opacity.
static void lay_over(thread float4 &sum, float3 color, float opacity) {
    sum = float4(color, 1.0) * opacity + sum * (1.0 - opacity);
}

// Grey outside the arena like the ground below, so that the tint does not widen the arena.
static float4 range_color(float4 sum, float2 world, constant Scene &scene) {
    if (sum.a <= 0.0) {
        discard_fragment();
    }
    return float4(arena_shade(sum.rgb / sum.a, world, scene), sum.a);
}

fragment float4 range_fill_fragment(RangePoint in [[stage_in]],
                                    constant Scene &scene [[buffer(1)]],
                                    constant RangeStyle &style [[buffer(2)]],
                                    texture2d<float> first [[texture(0)]],
                                    texture2d<float> last [[texture(1)]]) {
    RangeSample range = range_sample(in.place, first, last);
    float4 sum = float4(0.0);
    for (int kind = 0; kind < RANGE_KINDS; kind++) {
        float covered = saturate(range.metres[kind] / range.per_pixel[kind] + 0.5);
        lay_over(sum, style.colors[kind].rgb, covered * style.fill_opacity);
    }
    return range_color(sum, in.world, scene);
}

fragment float4 range_outline_fragment(RangePoint in [[stage_in]],
                                       constant Scene &scene [[buffer(1)]],
                                       constant RangeStyle &style [[buffer(2)]],
                                       texture2d<float> first [[texture(0)]],
                                       texture2d<float> last [[texture(1)]]) {
    RangeSample range = range_sample(in.place, first, last);
    float half_width = style.outline_points * scene.picture.z / 2.0;
    float4 sum = float4(0.0);
    for (int kind = 0; kind < RANGE_KINDS; kind++) {
        float pixels = abs(range.metres[kind]) / range.per_pixel[kind];
        // Where the field is cut off, its change over a pixel says nothing about a border.
        bool is_cut = abs(range.metres[kind]) > RANGE_DEPTH - 0.5;
        float covered = is_cut ? 0.0 : saturate(half_width + 0.5 - pixels);
        lay_over(sum, style.colors[kind].rgb, covered * style.colors[kind].a);
    }
    return range_color(sum, in.world, scene);
}
