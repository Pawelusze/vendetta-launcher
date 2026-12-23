#include <metal_stdlib>
using namespace metal;

constant int MAX_PANELS = 12;
constant float HORIZON = 0.64;

struct GlassUniforms {
    float2 res;
    float2 inv_res;
    float ratio;
    float blend;
    float veil;
    int count;
    float4 fit0; // xyz = fit0, w = exposure0
    float4 fit1; // xyz = fit1, w = exposure1
    float2 light;
    float2 _pad;
    float4 rects[MAX_PANELS];
    float4 params[MAX_PANELS]; // x = glow, y = radius, z = shade, w = unused
    float4 spots[MAX_PANELS];  // xyz = spot, w = unused
};

struct VertexOut {
    float4 position [[position]];
};

vertex VertexOut glass_vertex(uint vid [[vertex_id]]) {
    constexpr float2 corners[3] = {
        float2(-1.0, -1.0),
        float2(3.0, -1.0),
        float2(-1.0, 3.0)
    };
    VertexOut out;
    out.position = float4(corners[vid], 0.0, 1.0);
    return out;
}

static inline float2 place(float2 px, float2 inv_res, float3 fit) {
    float2 uv = px * inv_res - 0.5;
    return float2(uv.x * fit.x + 0.5, uv.y * fit.y + 0.5 - fit.z);
}

static inline float luma(float3 c) {
    return dot(c, float3(0.3, 0.59, 0.11));
}

static inline float3 sample_backdrop(
    float2 px,
    float frost,
    constant GlassUniforms &u,
    texture2d<float> art0,
    texture2d<float> soft0,
    texture2d<float> art1,
    texture2d<float> soft1,
    sampler linear_clamp
) {
    float2 b = place(px, u.inv_res, u.fit1.xyz);
    float3 second = mix(
        art1.sample(linear_clamp, b).rgb,
        soft1.sample(linear_clamp, b).rgb,
        frost
    ) * u.fit1.w;
    if (u.blend >= 0.999) {
        return second;
    }
    float2 a = place(px, u.inv_res, u.fit0.xyz);
    float3 first = mix(
        art0.sample(linear_clamp, a).rgb,
        soft0.sample(linear_clamp, a).rgb,
        frost
    ) * u.fit0.w;
    return mix(first, second, u.blend);
}

static inline float3 sample_sky(
    float2 px,
    float frost,
    float y,
    constant GlassUniforms &u,
    texture2d<float> art0,
    texture2d<float> soft0,
    texture2d<float> art1,
    texture2d<float> soft1,
    sampler linear_clamp
) {
    float2 q = (px - u.res * float2(0.5, 0.36)) * u.inv_res.y * float2(0.68, 1.0);
    float falloff = smoothstep(0.76, 0.1, length(q));
    float3 color = sample_backdrop(px, frost, u, art0, soft0, art1, soft1, linear_clamp);
    return mix(float3(luma(color)), color, 1.12)
        * falloff
        * falloff
        * 0.7
        * smoothstep(0.02, 0.16, y);
}

static inline float3 sample_stage(
    float2 px,
    float frost,
    constant GlassUniforms &u,
    texture2d<float> art0,
    texture2d<float> soft0,
    texture2d<float> art1,
    texture2d<float> soft1,
    sampler linear_clamp
) {
    float y = px.y * u.inv_res.y;
    if (y < HORIZON - 0.015) {
        return sample_sky(px, frost, y, u, art0, soft0, art1, soft1, linear_clamp);
    }
    float below = max(y - HORIZON, 0.0);
    float2 mirrored = float2(
        px.x + sin(px.y * 0.42) * below * 12.0,
        (HORIZON - below * 1.5) * u.res.y
    );
    float reach = 1.0 - smoothstep(0.0, 0.3, below);
    float span = smoothstep(0.7, 0.05, abs(px.x * u.inv_res.x - 0.5));
    float3 wet = sample_backdrop(
        mirrored,
        mix(0.25, 1.0, smoothstep(0.0, 0.15, below)),
        u,
        art0,
        soft0,
        art1,
        soft1,
        linear_clamp
    ) * span * reach * 0.36;
    if (y > HORIZON + 0.05) {
        return wet;
    }
    return mix(
        sample_sky(px, frost, y, u, art0, soft0, art1, soft1, linear_clamp),
        wet,
        smoothstep(HORIZON - 0.015, HORIZON + 0.05, y)
    );
}

fragment float4 glass_fragment(
    VertexOut in [[stage_in]],
    constant GlassUniforms &u [[buffer(0)]],
    texture2d<float> art0 [[texture(0)]],
    texture2d<float> soft0 [[texture(1)]],
    texture2d<float> art1 [[texture(2)]],
    texture2d<float> soft1 [[texture(3)]]
) {
    constexpr sampler linear_clamp(
        mag_filter::linear,
        min_filter::linear,
        address::clamp_to_edge
    );

    float2 px = in.position.xy / u.ratio;
    float3 color = sample_stage(px, 0.4, u, art0, soft0, art1, soft1, linear_clamp) * u.veil;
    float2 lit = u.light;

    for (int i = 0; i < MAX_PANELS; i++) {
        if (i >= u.count) {
            break;
        }
        float presence = u.params[i].x;
        if (presence <= 0.003) {
            continue;
        }
        float2 p = px - u.rects[i].xy;
        float2 h = u.rects[i].zw;
        float3 spot = u.spots[i].xyz;
        float margin = spot.z > 0.003 ? 14.0 : 1.0;
        float2 ap = abs(p);
        float2 over = ap - h;
        if (over.x > margin || over.y > margin) {
            continue;
        }

        float rad = u.params[i].y;
        bool capped = rad <= 0.0;
        float r = capped ? min(h.x, h.y) : min(rad, min(h.x, h.y));
        float2 q = over + r;
        float2 m = max(q, 0.0);
        float corner = capped
            ? length(m)
            : pow(m.x * m.x * m.x + m.y * m.y * m.y, 1.0 / 3.0);
        float d = min(max(q.x, q.y), 0.0) + corner - r;
        if (d > margin) {
            continue;
        }

        float2 s = float2(p.x < 0.0 ? -1.0 : 1.0, p.y < 0.0 ? -1.0 : 1.0);
        float2 grad;
        if (m.x > 0.0 || m.y > 0.0) {
            grad = s * (capped ? m : m * m);
        } else {
            float t = smoothstep(-0.6, 0.6, q.x - q.y);
            grad = s * float2(t, 1.0 - t);
        }
        float2 n = normalize(grad + 0.0001);
        float toward = dot(n, lit);
        float upper = pow(max(toward, 0.0), 5.0);
        float lower = pow(max(-toward, 0.0), 5.0);

        float shade = u.params[i].z;
        float3 glass;
        if (shade < 1.0) {
            float bezel = min(16.0, r * 0.9);
            float rise = 1.0 - clamp(-d / bezel, 0.0, 1.0);
            float quartic = rise * rise * rise * rise;
            float height = pow(max(1.0 - quartic, 0.0), 0.25);
            float slope = rise * rise * rise / pow(max(1.0 - quartic, 0.004), 0.75);
            float3 surface = normalize(float3(n * slope, 1.0));
            float3 ray = refract(float3(0.0, 0.0, -1.0), surface, 1.0 / 1.5);
            float2 shift = ray.xy / max(-ray.z, 0.12) * (bezel * height + 8.0);
            float travel = length(shift);
            if (travel > bezel * 2.2) {
                shift *= bezel * 2.2 / travel;
            }

            glass = float3(
                sample_stage(px + shift * 0.97, 0.94, u, art0, soft0, art1, soft1, linear_clamp).r,
                sample_stage(px + shift, 0.94, u, art0, soft0, art1, soft1, linear_clamp).g,
                sample_stage(px + shift * 1.03, 0.94, u, art0, soft0, art1, soft1, linear_clamp).b
            ) * u.veil * 1.3 * shade;
            glass = mix(float3(luma(glass)), glass, 0.3) * 0.7 + float3(0.018);

            float sheen = smoothstep(h.y * 0.05, h.y * 0.95, -p.y);
            float core = smoothstep(1.2, 0.2, abs(d + 0.75));
            glass += (float3(0.054) + sheen * 0.05) * 0.25;
            glass += core * (0.07 + 0.3 * upper + 0.12 * lower);
        } else {
            float inside = clamp(-d / max(min(h.x, h.y), 1.0), 0.0, 1.0);
            float3 depth = sample_stage(
                px - n * 4.0,
                0.94,
                u,
                art0,
                soft0,
                art1,
                soft1,
                linear_clamp
            ) * u.veil * 0.12;
            float wall = 1.0 - smoothstep(0.0, 0.5, inside);
            depth *= 1.0 - wall * (0.5 + 0.45 * upper);
            float lip = smoothstep(2.2, 0.0, abs(d + 0.8));
            if (spot.z <= 0.003) {
                glass = depth
                    + float3(0.7, 0.72, 0.78) * lip * (0.07 + 0.62 * lower)
                    + float3(0.6, 0.62, 0.68) * lip * upper * 0.06;
            } else {
                glass = depth + float3(0.7, 0.72, 0.78) * lip * 0.07;
                float2 qn = p / h;
                float2 a = spot.xy / h;
                float reach = clamp(length(a), 0.0, 1.0);
                float facing = max(dot(normalize(qn + 0.0001), normalize(a + 0.0001)), 0.0);
                float glint = pow(facing, mix(10.0, 3.0, reach)) * spot.z * (0.55 + 0.45 * reach);
                float band = smoothstep(3.5, 0.0, abs(d + 1.4));
                float bloom = exp(-dot(p - spot.xy, p - spot.xy) / (2.0 * 34.0 * 34.0)) * spot.z;
                glass += float3(1.0, 0.98, 0.96) * band * glint * 0.8
                    + float3(0.88, 0.9, 0.95) * bloom * 0.07;
            }
        }

        color = mix(color, glass, smoothstep(0.7, -0.7, d) * presence);
        if (spot.z > 0.003 && d > -0.7) {
            float2 qn = p / h;
            float facing = max(
                dot(normalize(qn + 0.0001), normalize(spot.xy / h + 0.0001)),
                0.0
            );
            float halo = exp(-max(d, 0.0) / 2.5) * smoothstep(-0.7, 0.7, d);
            color += float3(0.85, 0.88, 0.95) * halo * pow(facing, 6.0) * spot.z * presence * 0.22;
        }
    }

    float2 frag_gl = float2(in.position.x, u.res.y * u.ratio - in.position.y);
    float noise = fract(52.9829189 * fract(dot(frag_gl, float2(0.06711056, 0.00583715))));
    return float4(saturate(color + (noise - 0.5) / 255.0), 1.0);
}

// Exact inverse of GPUI's BT.601 full-range surface_fragment YCbCr->RGB matrix
kernel void bgra_to_nv12(
    texture2d<float, access::read> src [[texture(0)]],
    texture2d<float, access::write> y_plane [[texture(1)]],
    texture2d<float, access::write> cbcr_plane [[texture(2)]],
    uint2 gid [[thread_position_in_grid]]
) {
    uint2 dst_cbcr_size = uint2(cbcr_plane.get_width(), cbcr_plane.get_height());
    if (gid.x >= dst_cbcr_size.x || gid.y >= dst_cbcr_size.y) {
        return;
    }

    uint2 src_size = uint2(src.get_width(), src.get_height());
    uint2 p00 = uint2(min(gid.x * 2, src_size.x - 1), min(gid.y * 2, src_size.y - 1));
    uint2 p10 = uint2(min(gid.x * 2 + 1, src_size.x - 1), min(gid.y * 2, src_size.y - 1));
    uint2 p01 = uint2(min(gid.x * 2, src_size.x - 1), min(gid.y * 2 + 1, src_size.y - 1));
    uint2 p11 = uint2(min(gid.x * 2 + 1, src_size.x - 1), min(gid.y * 2 + 1, src_size.y - 1));

    float3 c00 = src.read(p00).rgb;
    float3 c10 = src.read(p10).rgb;
    float3 c01 = src.read(p01).rgb;
    float3 c11 = src.read(p11).rgb;

    const float3 luma_w = float3(0.299000, 0.587000, 0.114000);
    y_plane.write(float4(saturate(dot(c00, luma_w)), 0.0, 0.0, 1.0), p00);
    if (gid.x * 2 + 1 < src_size.x) {
        y_plane.write(float4(saturate(dot(c10, luma_w)), 0.0, 0.0, 1.0), p10);
    }
    if (gid.y * 2 + 1 < src_size.y) {
        y_plane.write(float4(saturate(dot(c01, luma_w)), 0.0, 0.0, 1.0), p01);
    }
    if (gid.x * 2 + 1 < src_size.x && gid.y * 2 + 1 < src_size.y) {
        y_plane.write(float4(saturate(dot(c11, luma_w)), 0.0, 0.0, 1.0), p11);
    }

    float3 avg = 0.25 * (c00 + c10 + c01 + c11);
    float cb = saturate(-0.168736 * avg.r - 0.331264 * avg.g + 0.500000 * avg.b + 0.5);
    float cr = saturate( 0.500000 * avg.r - 0.418688 * avg.g - 0.081312 * avg.b + 0.5);
    cbcr_plane.write(float4(cb, cr, 0.0, 1.0), gid);
}
