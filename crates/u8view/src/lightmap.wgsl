// Enhanced lighting's light map (see gpu/lightmap.rs): each light painted once, as a soft pool,
// added into a picture the world frame's size; the presenter then multiplies the world by it.
// A pool lights only what's drawn at about the light's height (each pixel's tag: the height of
// what's there, halved, and 128 if it glows by itself).
struct U { size: vec2<f32>, pad: vec2<f32> };
@group(0) @binding(0) var tags: texture_2d<u32>;
@group(0) @binding(1) var<uniform> u: U;

// a: middle (world-frame pixels), reach, bottom height; b: colour times strength, top height.
struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) a: vec4<f32>,
    @location(1) @interpolate(flat) b: vec4<f32>,
};

@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>) -> V {
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let p = a.xy + corner[i] * a.z;
    var o: V;
    o.pos = vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
    o.a = a;
    o.b = b;
    return o;
}

@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let d = v.pos.xy - v.a.xy;
    let f = 1.0 - dot(d, d) / max(v.a.z * v.a.z, 1.0);
    let z = f32(textureLoad(tags, vec2<i32>(v.pos.xy), 0).r & 127u) * 2.0;
    if (f <= 0.0 || z < v.a.w - 16.0 || z >= v.b.w + 40.0) {
        discard;
    }
    return vec4<f32>(v.b.rgb * f * f, 0.0);
}
