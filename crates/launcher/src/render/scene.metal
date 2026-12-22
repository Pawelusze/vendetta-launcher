#include <metal_stdlib>
using namespace metal;

struct SceneVertex {
    packed_float3 position;
    packed_float2 uv;
    float shade;
};

struct SceneUniforms {
    float4x4 matrix;
    float4 ramp_bevel;   // xyz = ramp, w = bevel
    float4 flags;        // x = dim, y = shadow, z = reflection, w = ghost
    float4 mirror_crack; // xy = mirrorRange, z = crack, w = unused
};

struct SceneVertOut {
    float4 position [[position]];
    float2 uv;
    float shade;
    float height;
};

vertex SceneVertOut scene_vertex(
    uint vid [[vertex_id]],
    const device SceneVertex *vertices [[buffer(0)]],
    constant SceneUniforms &u [[buffer(1)]]
) {
    SceneVertex v = vertices[vid];
    SceneVertOut out;
    out.uv = float2(v.uv);
    out.shade = v.shade;
    out.height = v.position.y;
    out.position = u.matrix * float4(float3(v.position), 1.0);
    return out;
}

fragment float4 scene_fragment(
    SceneVertOut in [[stage_in]],
    constant SceneUniforms &u [[buffer(1)]],
    texture2d<float> image [[texture(0)]]
) {
    constexpr sampler nearest_clamp(
        mag_filter::nearest,
        min_filter::nearest,
        address::clamp_to_edge
    );

    float dim = u.flags.x;
    float is_shadow = u.flags.y;
    float reflection = u.flags.z;
    float ghost = u.flags.w;

    if (is_shadow > 0.5) {
        float fade = 1.0 - smoothstep(0.12, 0.5, length(in.uv - 0.5));
        return float4(0.0, 0.0, 0.0, 0.13 * fade * dim);
    }

    if (ghost > 0.0) {
        float edge = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
        float line = 1.0 - smoothstep(0.012, 0.03, edge);
        float2 middle = abs(in.uv - 0.5);
        float bar = max(
            (1.0 - smoothstep(0.016, 0.03, middle.x)) * (1.0 - smoothstep(0.16, 0.175, middle.y)),
            (1.0 - smoothstep(0.016, 0.03, middle.y)) * (1.0 - smoothstep(0.16, 0.175, middle.x))
        );
        float front = 1.0 - step(0.01, abs(in.shade - 0.8));
        float strength = (0.035 + line * 0.42 + bar * front * 0.7) * in.shade * ghost * dim;
        if (reflection > 0.0) {
            strength *= reflection * pow(clamp(0.5 - in.height, 0.0, 1.0), 1.5);
        }
        strength = min(strength, 1.0);
        return float4(float3(0.96) * strength, strength);
    }

    float4 color = image.sample(nearest_clamp, in.uv);
    float crack = u.mirror_crack.z;
    if (crack > 0.0) {
        if (color.a < 0.1) {
            discard_fragment();
        }
        return float4(0.0, 0.0, 0.0, 0.64 * dim);
    }

    if (color.a < 0.5) {
        discard_fragment();
    }

    if (reflection > 0.0) {
        float2 mr = u.mirror_crack.xy;
        float near = clamp(mr.x - in.height * mr.y, 0.0, 1.0);
        return float4(color.rgb * in.shade * dim, max(near, 0.004));
    }

    float3 ramp = u.ramp_bevel.xyz;
    float bevel = u.ramp_bevel.w;
    float lift = mix(ramp.z, 1.0, smoothstep(0.0, 1.0, (in.height - ramp.x) / ramp.y));
    float rim = min(min(in.uv.x, 1.0 - in.uv.x), min(in.uv.y, 1.0 - in.uv.y));
    float polish = 1.0 + bevel * (1.0 - smoothstep(0.0, 0.045, rim));
    return float4(color.rgb * in.shade * lift * polish * dim, 1.0);
}

struct FullscreenOut {
    float4 position [[position]];
    float2 uv;
};

vertex FullscreenOut mirror_vertex(uint vid [[vertex_id]]) {
    constexpr float2 corners[3] = {
        float2(-1.0, -1.0),
        float2(3.0, -1.0),
        float2(-1.0, 3.0)
    };
    float2 c = corners[vid];
    FullscreenOut out;
    out.uv = float2(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
    out.position = float4(c, 0.0, 1.0);
    return out;
}

struct MirrorUniforms {
    float2 texel;
    float spread;
    float opacity;
};

static inline float4 tap_at(
    texture2d<float> mirror,
    sampler s,
    float2 uv,
    float2 o,
    float2 scale
) {
    float4 t = mirror.sample(s, uv + o * scale);
    float w = pow(t.a, 1.1);
    return float4(t.rgb * w, w);
}

fragment float4 mirror_blur_fragment(
    FullscreenOut in [[stage_in]],
    constant MirrorUniforms &u [[buffer(0)]],
    texture2d<float> mirror [[texture(0)]]
) {
    constexpr sampler linear_clamp(
        mag_filter::linear,
        min_filter::linear,
        address::clamp_to_edge
    );

    float near = mirror.sample(linear_clamp, in.uv).a;
    float radius = mix(u.spread, 0.5, smoothstep(0.0, 0.9, near));
    float2 scale = float2(radius, radius * 1.5) * u.texel;
    float4 acc = float4(0.0);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.2041,  0.0000), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2(-0.2607,  0.2388), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.0398, -0.4547), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.3545,  0.4074), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2(-0.6104, -0.0493), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.4557, -0.5008), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.0972,  0.7295), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2(-0.6317, -0.4754), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.8404, -0.0468), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2(-0.5621,  0.6927), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2(-0.0890, -0.9310), scale);
    acc += tap_at(mirror, linear_clamp, in.uv, float2( 0.7798,  0.5913), scale);
    return acc / 12.0 * 0.27;
}

fragment float4 blit_fragment(
    FullscreenOut in [[stage_in]],
    constant MirrorUniforms &u [[buffer(0)]],
    texture2d<float> src [[texture(0)]]
) {
    constexpr sampler linear_clamp(
        mag_filter::linear,
        min_filter::linear,
        address::clamp_to_edge
    );
    return src.sample(linear_clamp, in.uv) * u.opacity;
}
