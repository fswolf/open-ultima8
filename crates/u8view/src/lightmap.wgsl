// Enhanced lighting's light map (see gpu/lightmap.rs): each light painted once, adding its
// light into a picture the world frame's size; the presenter then multiplies the world by it.
// Each light is a soft round pool on the screen, as the first enhanced lighting drew it; but each
// pixel knows the box of the thing drawn there (`ids`, `boxes`), so the world point it shows is
// worked out (as u8render's light::on_box) and the pool lights it only if it's near the light
// in the world and faces it: a roof's top isn't lit by a lamp under its eaves, nor a walkway's
// floor by a lamp below it, nor ground far behind a lamp that shows just over it.
struct U { size: vec2<f32>, cam: vec2<f32>, scale: f32, pad0: f32, pad1: vec2<f32> };
// 1 + an index into `boxes` (0: nothing drawn there); the top bit: it glows by itself.
@group(0) @binding(0) var ids: texture_2d<u32>;
@group(0) @binding(1) var<uniform> u: U;
// Two texels a box: low x, y, z, then high x, y, z (world units), row by row.
@group(0) @binding(2) var boxes: texture_2d<f32>;

// a: where the light is in the world, its pool's radius (game pixels); b: its colour times strength;
// c: the face of a wall it's against (nx, ny, d: it lights only where nx x + ny y >= d).
struct V {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) a: vec4<f32>,
    @location(1) @interpolate(flat) b: vec4<f32>,
    @location(2) @interpolate(flat) c: vec4<f32>,
};

// The game-screen point of world point `p`.
fn screen(p: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(p.x / 4.0 - p.y / 4.0, p.x / 8.0 + p.y / 8.0 - p.z);
}

@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32>) -> V {
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let mid = (screen(a.xyz) - u.cam) * u.scale;
    let p = mid + corner[i] * (a.w * u.scale + 1.0);
    var o: V;
    o.pos = vec4<f32>(p.x / u.size.x * 2.0 - 1.0, 1.0 - p.y / u.size.y * 2.0, 0.0, 1.0);
    o.a = a;
    o.b = b;
    o.c = c;
    return o;
}

@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let id = textureLoad(ids, vec2<i32>(v.pos.xy), 0).r;
    // (Nothing there, or something glowing by itself, which the presenter leaves as drawn.)
    if (id == 0u || id >= 0x80000000u) {
        discard;
    }
    let k = i32(id - 1u) * 2;
    let w = i32(textureDimensions(boxes).x);
    let lo = textureLoad(boxes, vec2<i32>(k % w, k / w), 0).xyz;
    let hi = textureLoad(boxes, vec2<i32>((k + 1) % w, (k + 1) / w), 0).xyz;
    // The point of the box this pixel shows: along the view's line (4, 4, 1) through it, the
    // nearest the viewer inside the box (else the box's nearest point), and the face it's on.
    let g = v.pos.xy / u.scale + u.cam;
    let base = vec2<f32>(2.0 * g.x + 4.0 * g.y, -2.0 * g.x + 4.0 * g.y);
    let ex = vec3<f32>((hi.xy - base) / 4.0, hi.z);
    let enter = max(max((lo.x - base.x) / 4.0, (lo.y - base.y) / 4.0), lo.z);
    let exit = min(min(ex.x, ex.y), ex.z);
    let hit = enter <= exit;
    let t = select((enter + exit) / 2.0, exit, hit);
    let p = clamp(vec3<f32>(base + 4.0 * t, t), lo, hi);
    let l = v.a.xyz;
    // Facing it: a front face only from in front (a little leeway for what hangs against it), a
    // top only from over it, fully from u8render's light::OVER over (eaves by a wall lamp just
    // under them aren't lit); a sprite past its box (a cloak, leaves) from anywhere.
    var facing = 1.0;
    if (hit) {
        if (exit == ex.z) {
            facing = clamp((l.z - hi.z) / 12.0, 0.0, 1.0);
        } else if (exit == ex.x) {
            facing = select(0.0, 1.0, l.x >= hi.x - 4.0);
        } else {
            facing = select(0.0, 1.0, l.y >= hi.y - 4.0);
        }
    }
    // (Not through the wall it's against: a lamp outside lights the street, not the room.)
    if (dot(v.c.xy, p.xy) < v.c.z - 4.0) {
        discard;
    }
    // The pool round the light on the screen; nothing further off in the world than u8render's
    // light::WORLD_PER_PIXEL world units a pixel of its radius.
    let r = max(v.a.w * u.scale, 1.0);
    let s = v.pos.xy - (screen(l) - u.cam) * u.scale;
    let f = 1.0 - dot(s, s) / (r * r);
    let d = l - p;
    let far = dot(d, d) > (v.a.w * 4.0) * (v.a.w * 4.0);
    if (f <= 0.0 || facing <= 0.0 || far) {
        discard;
    }
    return vec4<f32>(v.b.rgb * f * f * facing, 0.0);
}
