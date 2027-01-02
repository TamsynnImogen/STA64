// Hull damage: marks where shots struck, drawn by the hull shader from a list of marks per hull part.
//
// The list is one storage buffer (hull_damage/mod.rs). Lane 0 is [clock, 0, 0, 0]; then per slot two head lanes
// ([mark count, the ship's up axis in the part's space] and [the spacing of frames, seconds to cool, 1 on a living
// hull, 0]) and PART_MARKS x 3 lanes, the newest mark first:
//   a: xyz the struck point in the part's own space, w the mark's radius
//   b: xyz the surface's outward normal there, w when it was struck
//   c: x seed, y how much of it is left (repair), z its heat when struck, w how far the hull is open (0..1)
// A part names its slot (from 1) as its mesh tag; a tag above SLOTS is a light factor (hulls.wesl).

@group(constants::MATERIAL_BIND_GROUP) @binding(12) var<storage, read> damage: array<vec4<f32>>;
const SLOTS: u32 = 4096u;
const HEAD: u32 = 1u;
const PART_MARKS: u32 = 10u;
const SLOT: u32 = 32u;

// A mark is gone when a pixel is as wide as this share of its radius, and begins to fade at the smaller one.
const GONE_AT: f32 = 0.62;
const FADES_AT: f32 = 0.3;

fn is_damaged(tag: u32) -> bool {
    return tag > 0u && tag <= SLOTS;
}

// Whether the tag holds a light factor.
fn is_light(tag: u32) -> bool {
    return tag > SLOTS;
}

fn hash(p: vec3<i32>) -> f32 {
    var v = bitcast<vec3<u32>>(p) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    return f32(v.x) * 2.3283064e-10;
}

// Value noise 0..1 in x, its gradient in yzw.
fn noised(p: vec3<f32>) -> vec4<f32> {
    let f0 = floor(p);
    let i = vec3<i32>(f0);
    let w = p - f0;
    let u = w * w * w * (w * (w * 6.0 - 15.0) + 10.0);
    let du = 30.0 * w * w * (w * (w - 2.0) + 1.0);
    let a = hash(i);
    let b = hash(i + vec3<i32>(1, 0, 0));
    let c = hash(i + vec3<i32>(0, 1, 0));
    let d = hash(i + vec3<i32>(1, 1, 0));
    let e = hash(i + vec3<i32>(0, 0, 1));
    let f = hash(i + vec3<i32>(1, 0, 1));
    let g = hash(i + vec3<i32>(0, 1, 1));
    let h = hash(i + vec3<i32>(1, 1, 1));
    let k1 = b - a;
    let k2 = c - a;
    let k3 = e - a;
    let k4 = a - b - c + d;
    let k5 = a - c - e + g;
    let k6 = a - b - e + f;
    let k7 = -a + b + c - d + e - f - g + h;
    return vec4<f32>(
        a + k1 * u.x + k2 * u.y + k3 * u.z + k4 * u.x * u.y + k5 * u.y * u.z + k6 * u.z * u.x + k7 * u.x * u.y * u.z,
        du * vec3<f32>(k1 + k4 * u.y + k6 * u.z + k7 * u.y * u.z, k2 + k5 * u.z + k4 * u.x + k7 * u.z * u.x, k3 + k6 * u.x + k5 * u.y + k7 * u.x * u.y));
}

fn noise(p: vec3<f32>) -> f32 {
    return noised(p).x;
}

// What glowing metal looks like at `x` (0 cold, 1 white hot), linear light.
fn hot(x: f32) -> vec3<f32> {
    let t = clamp(x, 0.0, 1.3);
    return vec3<f32>(smoothstep(0.05, 0.6, t), 0.40 * pow(smoothstep(0.22, 1.15, t), 1.7), 0.2 * pow(smoothstep(0.7, 1.3, t), 2.0)) * (0.22 + 1.3 * t);
}

struct Burnt {
    albedo: vec3<f32>,
    night: f32,         // what is left of the windows' and lights' glow
    gloss: f32,         // what is left of the highlight
    glow: vec3<f32>,    // added light
    normal: vec3<f32>,  // in the part's space
};

// Ribs and decks under the plating where the view ray goes in at `p` along `v`: their colour.
fn structure(p: vec3<f32>, v: vec3<f32>, n: vec3<f32>, up: vec3<f32>, s: f32, c: vec3<f32>, open: f32, seed: f32, px: f32) -> vec3<f32> {
    // Two directions along the surface, one along the decks where the surface allows it.
    var u = cross(up, n);
    if dot(u, u) < 0.15 { u = cross(vec3<f32>(up.y, up.z, up.x), n); }
    u = normalize(u);
    let w = cross(n, u);
    let cosine = max(-dot(v, n), 0.2);
    var out = vec3<f32>(0.006, 0.006, 0.007);
    for (var l = 2; l >= 0; l--) {
        let fl = f32(l);
        let x = p + v * (open * (0.13 + 0.3 * fl) / cosine);
        let rel = x - c;
        // Bent by the blast, more the nearer the skin.
        let bend = (noise(rel / open * 1.1 + seed + fl * 5.0) - 0.5) * s * (1.5 - 0.4 * fl);
        let g = vec2<f32>(dot(x, u) + bend, dot(x, w) + bend * 0.5);
        // Frames side by side, a few stringers across, each layer set off from the one over it.
        let pitch = s * vec2<f32>(1.25 + 0.35 * fl, 2.6 - 0.5 * fl);
        let cell = g / pitch + fl * 0.37;
        let near = (fract(cell) - 0.5) * pitch;
        let half = s * vec2<f32>(0.17, 0.09);
        let aa = max(px, s * 0.025);
        let piece = vec3<i32>(vec3<f32>(floor(cell.x), floor(cell.y * 0.6 + hash(vec3<i32>(i32(floor(cell.x)), l, 9))), fl + floor(seed)));
        let piece2 = vec3<i32>(vec3<f32>(floor(cell), fl * 3.0 + floor(seed)));
        let there = vec2<f32>(step(0.22, hash(piece)), step(0.5, hash(piece2 + vec3<i32>(7, 3, 1))));
        let beam = (vec2<f32>(1.0) - smoothstep(half - aa, half + aa, abs(near))) * there;
        let m = max(beam.x, beam.y);
        // A frame is a flange lit on one side, its web in shade on the other.
        let side = select(near.y / half.y, near.x / half.x, beam.x >= beam.y);
        let lit = mix(0.35, 1.25, smoothstep(-0.5, 0.6, side)) * exp(-0.95 * fl);
        let rough = 0.45 + 1.1 * noise(x / s * 3.3 + fl);
        out = mix(out * 0.85, vec3<f32>(0.17, 0.15, 0.13) * lit * rough, m);
    }
    return out;
}

// The hull at `p` (the part's space, outward normal `n`; `side` the normal of the side seen) from `eye`, with its marks
// on it. `px` is a pixel's size.
fn burn(tag: u32, p: vec3<f32>, n: vec3<f32>, side: vec3<f32>, eye: vec3<f32>, px: f32, albedo: vec3<f32>) -> Burnt {
    var o = Burnt(albedo, 1.0, 1.0, vec3<f32>(0.0), n);
    var tilt = vec3<f32>(0.0);
    let base = HEAD + (tag - 1u) * SLOT;
    let up = damage[base].yzw;
    let look = damage[base + 1u];
    let living = look.z > 0.5;
    let s = look.x;
    let v = normalize(p - eye);
    for (var i = 0u; i < min(u32(damage[base].x), PART_MARKS); i++) {
        let at = base + 2u + i * 3u;
        let a = damage[at];
        let rel = p - a.xyz;
        let r = a.w;
        let q = rel / r;
        let pr = px / r;
        if dot(q, q) > 3.2 || pr >= GONE_AT { continue; }
        let b = damage[at + 1u];
        let c = damage[at + 2u];
        // The far side of a thin wing stays clean.
        let facing = smoothstep(-0.3, 0.3, dot(side, b.xyz)) * (1.0 - smoothstep(FADES_AT, GONE_AT, pr));
        if facing <= 0.0 { continue; }
        let h = dot(q, b.xyz);
        let flat_ = q - b.xyz * h;
        let tl = length(flat_);
        let dir = flat_ / max(tl, 1e-4);
        // Octaves finer than a pixel go to their mean.
        let f3 = 1.0 - smoothstep(0.25, 0.9, pr * 9.0);
        let f4 = 1.0 - smoothstep(0.25, 0.9, pr * 24.0);
        let n1 = noised(q * 1.7 + c.x);
        let n2 = noised(q * 4.1 + c.x * 1.7);
        var n3 = vec4<f32>(0.5, 0.0, 0.0, 0.0);
        var n4 = n3;
        if f3 > 0.0 { n3 = mix(n3, noised(q * 9.7 - c.x), f3); }
        if f4 > 0.0 { n4 = mix(n4, noised(q * 25.0 + c.x), f4); }
        let left = facing * smoothstep(0.0, 0.7, c.y);
        // How hot the mark still is (1 when struck).
        let heat = c.z * c.y * exp(-max(damage[0].x - b.w, 0.0) / max(look.y, 0.01));
        let dist = sqrt(tl * tl + 0.5 * h * h) + (n1.x - 0.5) * 0.42 + (n2.x - 0.5) * 0.22;

        if living {
            // A bruise that runs out softly, in its middle the open flesh: dark, wet, uneven, its rim swollen.
            let size = 0.24 + 0.24 * c.w * smoothstep(0.1, 0.9, c.y);
            let bruise = (1.0 - smoothstep(size * 0.8, size + 0.55, dist)) * left;
            let wound = (1.0 - smoothstep(size - 0.16, size + 0.10, dist + (n3.x - 0.5) * 0.1)) * left;
            let paint = dot(albedo, vec3<f32>(0.3, 0.6, 0.1));
            o.albedo = mix(o.albedo, o.albedo * vec3<f32>(0.50, 0.30, 0.34) + vec3<f32>(0.010, 0.002, 0.004), bruise * (0.55 + 0.45 * n2.x));
            let flesh = vec3<f32>(0.050, 0.010, 0.014) * (0.25 + 1.3 * n2.x * n3.x + 0.5 * n4.x) * (0.6 + 0.8 * paint);
            o.albedo = mix(o.albedo, flesh, wound);
            o.night *= 1.0 - max(wound, bruise * 0.6);
            let rim = wound * (1.0 - wound);
            let bumps = (n2.yzw * 0.16 + n3.yzw * 0.12) * wound;
            tilt += bumps - dir * rim * 1.6;
            // Wet: a glint where the uneven surface faces the eye.
            let wet = normalize(side - (bumps - side * dot(bumps, side)) * 2.0);
            let glint = pow(max(-dot(v, wet), 0.0), 20.0) * wound * (1.0 - 0.6 * wound * n1.x);
            o.albedo += vec3<f32>(0.10, 0.075, 0.08) * glint * (0.3 + 0.7 * paint);
            o.glow += hot(heat * wound * (0.20 + 0.45 * n3.x * n2.x)) * facing;
            continue;
        }

        // Streaks thrown outward: the reach differs by direction, and along a streak the soot thins in strands.
        let ray = noise(dir * 2.3 + c.x * 2.1);
        let ray2 = noise(dir * 7.5 + c.x * 0.7);
        let reach = 0.42 + 0.95 * ray * ray + 0.38 * ray2 * ray2;
        let veil = (1.0 - smoothstep(reach * 0.25, reach * 1.15, dist)) * left;
        let strands = mix(0.35 + 0.95 * n3.x * (0.5 + ray2), 1.0, smoothstep(0.45, 0.95, veil));
        let soot = clamp(veil * strands, 0.0, 1.0);
        let core = (1.0 - smoothstep(0.2, 0.36, dist + (n3.x - 0.5) * 0.2 + (n4.x - 0.5) * 0.08)) * left;

        // Paint browns first, then blackens; in the middle the plating is burnt bare, pitted, with bright flecks.
        o.albedo *= mix(vec3<f32>(1.0), vec3<f32>(0.42, 0.37, 0.33), clamp(soot * 1.5, 0.0, 1.0));
        o.albedo = mix(o.albedo, vec3<f32>(0.014, 0.0125, 0.0115) * (0.5 + n4.x + n3.x * 0.6), clamp(soot * 1.15, 0.0, 1.0) * soot);
        // The flecks are no brighter than the paint was: a dark hull burns dark.
        let paint = clamp(dot(albedo, vec3<f32>(0.3, 0.6, 0.1)) * 2.2, 0.25, 1.0);
        let bare = vec3<f32>(0.03, 0.028, 0.0265) * (0.2 + 2.2 * n3.x * n4.x) + vec3<f32>(0.10, 0.093, 0.086) * paint * smoothstep(0.62, 0.95, n4.x * 0.65 + n2.x * 0.45) * f4;
        o.albedo = mix(o.albedo, bare, core * 0.92);
        // Heat colours round the middle: straw, then a little blue.
        let band = smoothstep(0.26, 0.38, dist) * (1.0 - smoothstep(0.4, 0.58, dist)) * left * (0.3 + n2.x);
        o.albedo *= vec3<f32>(1.0) + vec3<f32>(0.5, 0.25, 0.05) * band * f3;
        o.night *= 1.0 - clamp(soot * 1.3, 0.0, 1.0);
        o.gloss *= 1.0 - 0.85 * soot;
        tilt += (n2.yzw * 0.10 + n3.yzw * 0.13 + n4.yzw * 0.08) * (soot * 0.6 + core) ;
        tilt -= dir * core * (1.0 - core) * 2.2;

        if heat > 0.01 {
            // Hottest in cracks that stay lit longest, and embers in the soot round it.
            let crack3 = pow(1.0 - abs(2.0 * n3.x - 1.0), 6.0) * f3 * (0.5 + n4.x);
            let middle = 1.0 - smoothstep(0.0, 0.34, dist);
            let ember = smoothstep(0.7, 0.9, n4.x) * smoothstep(0.45, 0.7, n3.x) * f4;
            let hotness = core * (0.16 + 0.62 * mix(0.35, crack3, f3) + 0.38 * middle * heat) + soot * soot * (1.0 - core) * (0.6 * ember + 0.14 * heat);
            o.glow += hot(heat * hotness * 1.25) * facing;
        }

        if c.w > 0.0 {
            // The plating torn open, its edge ragged; behind it the ribs.
            let size = 0.41 * c.w * smoothstep(0.1, 0.9, c.y);
            // Torn along plates: the edge moves in straight runs.
            let plate = hash(vec3<i32>(floor((rel + b.xyz * 0.01) / (s * 0.8)))) - 0.5;
            let edge = tl + (n1.x - 0.5) * 0.34 + (n2.x - 0.5) * 0.26 + plate * 0.13 + (n3.x - 0.5) * 0.08 - size;
            let aa = max(pr, 0.012);
            let open = (1.0 - smoothstep(-aa, aa, edge)) * smoothstep(0.1, 0.4, dot(side, b.xyz));
            if edge < 0.16 {
                // The torn edge itself: bent up, scraped bright on the lit side.
                let lip = (1.0 - smoothstep(0.02, 0.10, edge)) * (1.0 - open) * f3;
                o.albedo = mix(o.albedo, vec3<f32>(0.21, 0.19, 0.17) * (0.35 + n4.x), lip * 0.55 * left);
                tilt -= dir * lip * 0.9;
            }
            if open > 0.0 {
                let inner = structure(p, v, b.xyz, up, s, a.xyz, r * size * 2.0, c.x, px);
                // Darker close under the edge on the side the ray comes from.
                let under = smoothstep(-size * 0.9, 0.0, edge);
                o.albedo = mix(o.albedo, inner * mix(1.0, 0.35, under * under), open);
                o.night *= 1.0 - open;
                o.gloss *= 1.0 - open;
                tilt *= 1.0 - open;
                let deep_heat = sqrt(clamp(heat, 0.0, 1.0));
                o.glow = mix(o.glow, hot(deep_heat * heat * (0.08 + 0.34 * n2.x * n2.x) + heat * 0.62 * under * under * under * (0.15 + 1.1 * n3.x * (0.4 + n4.x))), open);
            }
        }
    }
    o.normal = normalize(n - (tilt - n * dot(tilt, n)));
    return o;
}
