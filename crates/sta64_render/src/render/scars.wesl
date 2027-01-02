// Hull scars (trial): marks where shots struck, drawn by the hull shader from a list of spots per hull part.
//
// The list is one storage buffer (scars.rs). Lane 0 is [clock, variant, cooling seconds, 0]; then per slot two head lanes
// ([spot count, the ship's up axis in the part's space] and [deck spacing, 0, 0, 0]) and SPOTS x 4 lanes:
//   a: xyz the struck point in the part's own space, w the soot's radius
//   b: xyz the surface's outward normal there, w when it was struck
//   c: x seed, y how much of it is left (repair), z its heat when struck, w 1 on the part that was struck
//   d: x the bite's radius (0 none), y the hull's thickness there, z how far the plating is open (0..1)
// A part names its slot (from 1) as its mesh tag; a tag above 65535 is a ghost's light factor (hulls.wesl).

@group(constants::MATERIAL_BIND_GROUP) @binding(12) var<storage, read> scars: array<vec4<f32>>;
const HEAD: u32 = 1u;
const SPOTS: u32 = 10u;
const SLOT: u32 = 42u;

fn is_scar(tag: u32) -> bool {
    return tag > 0u && tag < 65536u;
}

fn scars_on() -> bool {
    return scars[0].y > 0.5;
}

fn slot_base(tag: u32) -> u32 {
    return HEAD + (tag - 1u) * SLOT;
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

// How hot a spot still is (1 when struck).
fn heat_of(b: vec4<f32>, c: vec4<f32>) -> f32 {
    return c.z * c.y * exp(-max(scars[0].x - b.w, 0.0) / max(scars[0].z, 0.01));
}

struct Burnt {
    albedo: vec3<f32>,
    night: f32,         // what is left of the windows' and lights' glow
    gloss: f32,         // what is left of the highlight
    glow: vec3<f32>,    // added light
    normal: vec3<f32>,  // in the part's space
};

// Ribs and decks under the plating where the view ray goes in at `p` along `v`: colour in rgb, how open in w.
fn structure(p: vec3<f32>, v: vec3<f32>, n: vec3<f32>, up: vec3<f32>, s: f32, c: vec3<f32>, open: f32, seed: f32, px: f32) -> vec4<f32> {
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
    return vec4<f32>(out, 1.0);
}

// The distance from `x` to the edge of the bite (negative inside): a sphere pushed about by its direction, its radius
// stepped from deck to deck so the wall breaks off in ledges.
fn bite_edge(x: vec3<f32>, a: vec4<f32>, c: vec4<f32>, d: vec4<f32>, up: vec3<f32>, s: f32) -> f32 {
    let rel = x - a.xyz;
    let l = length(rel);
    let dir = rel / max(l, 1e-6);
    let wob = noise(dir * 1.9 + c.x) * 0.68 + noise(dir * 4.7 + c.x * 1.7) * 0.25 + noise(dir * 13.0 + c.x * 0.6) * 0.07;
    let deck = floor(dot(x, up) / s);
    let ledge = hash(vec3<i32>(i32(deck), i32(c.x * 7.0), 5)) - 0.5;
    return l - d.x * c.y * (0.5 + 0.72 * wob + 0.2 * ledge);
}

// Whether `x` is bitten away.
fn bitten(tag: u32, x: vec3<f32>) -> bool {
    if !is_scar(tag) || scars[0].y < 3.5 {
        return false;
    }
    let base = slot_base(tag);
    let up = scars[base].yzw;
    let s = scars[base + 1u].x;
    for (var i = 0u; i < min(u32(scars[base].x), SPOTS); i++) {
        let at = base + 2u + i * 4u;
        let d = scars[at + 3u];
        if d.x <= 0.0 { continue; }
        let a = scars[at];
        let rel = x - a.xyz;
        if dot(rel, rel) > d.x * d.x * 2.56 { continue; }
        if bite_edge(x, a, scars[at + 2u], d, up, s) < 0.0 {
            return true;
        }
    }
    return false;
}

struct Wall {
    at: vec3<f32>,
    spot: i32,   // -1: the ray looks through no bite; -2: through one, but at no wall
};

// The crater wall a ray from `eye` to the inner side of the hull at `back` sees: where it leaves a bite into the hull.
fn bite_wall(tag: u32, back: vec3<f32>, eye: vec3<f32>) -> Wall {
    var out = Wall(back, -1);
    let base = slot_base(tag);
    let up = scars[base].yzw;
    let s = scars[base + 1u].x;
    let v = normalize(back - eye);
    let far = length(back - eye);
    var best = -1.0;
    for (var i = 0u; i < min(u32(scars[base].x), SPOTS); i++) {
        let at = base + 2u + i * 4u;
        let d = scars[at + 3u];
        if d.x <= 0.0 { continue; }
        let a = scars[at];
        let c = scars[at + 2u];
        let n = scars[at + 1u].xyz;
        let oc = eye - a.xyz;
        let b = dot(oc, v);
        let r = d.x * 1.6;
        let disc = b * b - dot(oc, oc) + r * r;
        if disc <= 0.0 { continue; }
        let t0 = max(-b - sqrt(disc), 0.0);
        let t1 = min(-b + sqrt(disc), far);
        if t1 <= t0 { continue; }
        // From the far side back to the eye until inside the bite, then the edge by halving.
        let step_ = (t1 - t0) / 22.0;
        var t = t1;
        var hit = false;
        for (var j = 0; j < 22; j++) {
            if bite_edge(eye + v * t, a, c, d, up, s) < 0.0 { hit = true; break; }
            t -= step_;
        }
        if !hit { continue; }
        if out.spot == -1 { out.spot = -2; }
        var lo = t;
        var hi = min(t + step_, far);
        for (var j = 0; j < 5; j++) {
            let mid = 0.5 * (lo + hi);
            if bite_edge(eye + v * mid, a, c, d, up, s) < 0.0 { lo = mid; } else { hi = mid; }
        }
        let x = eye + v * lo;
        let deep = dot(x - a.xyz, n);
        // Only inside the hull: under the skin, over its far side, and on the part that was struck.
        if c.w < 0.5 || deep > d.x * 0.16 || deep < -d.y * 1.02 || far - lo > max(d.y, d.x) * 7.0 { continue; }
        if lo > best {
            best = lo;
            out = Wall(x, i32(i));
        }
    }
    return out;
}

// The wall's look at `x`: broken decks with dark rooms between them, hot near the skin.
fn wall_look(tag: u32, spot: i32, x: vec3<f32>, px: f32) -> Burnt {
    let base = slot_base(tag);
    let up = scars[base].yzw;
    let s = scars[base + 1u].x;
    let at = base + 2u + u32(spot) * 4u;
    let a = scars[at];
    let b = scars[at + 1u];
    let c = scars[at + 2u];
    let d = scars[at + 3u];
    let rel = x - a.xyz;
    let toward = -normalize(rel + b.xyz * d.x * 0.2);
    let e = noised(x / s * 2.1 + c.x);
    let storey = dot(x, up) / s;
    let f = fract(storey);
    let aa = clamp(px / s, 0.02, 0.5);
    // The deck plates' broken edges, and what is between them: bulkheads, some rooms open and black.
    let slab = smoothstep(0.0, aa, f) * (1.0 - smoothstep(0.2, 0.2 + aa, f));
    var u = cross(up, b.xyz);
    if dot(u, u) < 0.1 { u = cross(up, vec3<f32>(up.y, up.z, up.x)); }
    u = normalize(u);
    let w = normalize(cross(up, u));
    let level = floor(storey);
    let along = vec2<f32>(dot(x, u), dot(x, w)) / (s * 1.1) + hash(vec3<i32>(i32(level), 3, i32(c.x)));
    let room = vec3<i32>(vec3<f32>(floor(along), level));
    let post = max(1.0 - smoothstep(0.08, 0.08 + aa, abs(fract(along.x) - 0.5)), 1.0 - smoothstep(0.08, 0.08 + aa, abs(fract(along.y) - 0.5)));
    let open = hash(room);
    var col = mix(vec3<f32>(0.012, 0.011, 0.011), vec3<f32>(0.05, 0.045, 0.04), open * open);
    col = mix(col, vec3<f32>(0.085, 0.078, 0.07), post * 0.8);
    col = mix(col, vec3<f32>(0.2, 0.185, 0.165), slab);
    col *= 0.45 + 1.0 * e.x;
    let deep = clamp(-dot(rel, b.xyz) / max(d.x, 1e-6), 0.0, 1.5);
    // Little light gets down there, and none of it to the rooms.
    col *= mix(0.62, 0.07, smoothstep(0.0, 0.5, deep + (e.x - 0.5) * 0.2));
    let heat = heat_of(b, c);
    let grain = noise(x / s * 4.3 - c.x);
    let rim = 1.0 - smoothstep(0.02, 0.24, deep + (e.x - 0.5) * 0.25);
    var glow = vec3<f32>(0.0);
    if scars[0].y > 1.5 {
        glow = hot(heat * (0.10 * (1.0 - 0.6 * smoothstep(0.2, 0.9, deep)) + 0.55 * rim * (0.35 + grain) + 0.3 * slab * grain * (1.0 - smoothstep(0.2, 0.8, deep))));
        // A few rooms burn on after the metal has cooled.
        glow += vec3<f32>(0.5, 0.13, 0.02) * step(0.9, open) * (1.0 - slab) * (1.0 - post) * grain * grain * sqrt(heat);
    }
    let normal = normalize(toward + up * slab * 0.5 - (e.yzw - toward * dot(e.yzw, toward)) * 0.35);
    return Burnt(col, 0.0, 0.25, glow, normal);
}

// The hull at `p` (the part's space, outward normal `n`) seen from `eye`, with its spots on it. `px` is a pixel's size.
fn burn(tag: u32, p: vec3<f32>, n: vec3<f32>, side: vec3<f32>, eye: vec3<f32>, px: f32, albedo: vec3<f32>) -> Burnt {
    var o = Burnt(albedo, 1.0, 1.0, vec3<f32>(0.0), n);
    var tilt = vec3<f32>(0.0);
    let base = slot_base(tag);
    let variant = scars[0].y;
    let up = scars[base].yzw;
    let s = scars[base + 1u].x;
    let v = normalize(p - eye);
    for (var i = 0u; i < min(u32(scars[base].x), SPOTS); i++) {
        let at = base + 2u + i * 4u;
        let a = scars[at];
        let rel = p - a.xyz;
        let r = a.w;
        let q = rel / r;
        if dot(q, q) > 3.2 { continue; }
        let b = scars[at + 1u];
        let c = scars[at + 2u];
        let d4 = scars[at + 3u];
        // The far side of a thin wing stays clean.
        let facing = smoothstep(-0.3, 0.3, dot(side, b.xyz));
        if facing <= 0.0 || c.y <= 0.0 { continue; }
        let h = dot(q, b.xyz);
        let flat_ = q - b.xyz * h;
        let tl = length(flat_);
        let dir = flat_ / max(tl, 1e-4);
        // Octaves finer than a pixel go to their mean.
        let pr = px / r;
        let f3 = 1.0 - smoothstep(0.25, 0.9, pr * 9.0);
        let f4 = 1.0 - smoothstep(0.25, 0.9, pr * 24.0);
        let n1 = noised(q * 1.7 + c.x);
        let n2 = noised(q * 4.1 + c.x * 1.7);
        let n3 = mix(vec4<f32>(0.5, 0.0, 0.0, 0.0), noised(q * 9.7 - c.x), f3);
        let n4 = mix(vec4<f32>(0.5, 0.0, 0.0, 0.0), noised(q * 25.0 + c.x), f4);
        // Streaks thrown outward: the reach differs by direction, and along a streak the soot thins in strands.
        let ray = noise(dir * 2.3 + c.x * 2.1);
        let ray2 = noise(dir * 7.5 + c.x * 0.7);
        let reach = 0.42 + 0.95 * ray * ray + 0.38 * ray2 * ray2;
        let dist = sqrt(tl * tl + 0.5 * h * h) + (n1.x - 0.5) * 0.42 + (n2.x - 0.5) * 0.22;
        let left = facing * smoothstep(0.0, 0.7, c.y);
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

        let heat = heat_of(b, c);
        if variant > 1.5 && heat > 0.01 {
            // Hottest in cracks that stay lit longest, and embers in the soot round it.
            let crack3 = pow(1.0 - abs(2.0 * n3.x - 1.0), 6.0) * f3 * (0.5 + n4.x);
            let middle = 1.0 - smoothstep(0.0, 0.34, dist);
            let ember = smoothstep(0.7, 0.9, n4.x) * smoothstep(0.45, 0.7, n3.x) * f4;
            let hotness = core * (0.16 + 0.62 * mix(0.35, crack3, f3) + 0.38 * middle * heat) + soot * soot * (1.0 - core) * (0.6 * ember + 0.14 * heat);
            o.glow += hot(heat * hotness * 1.25) * facing;
        }

        var bite = 0.0;
        if variant > 3.5 { bite = d4.x; }
        if variant > 2.5 && d4.z > 0.0 && bite <= 0.0 {
            // The plating torn open, its edge ragged; behind it the ribs.
            let size = 0.41 * d4.z * smoothstep(0.1, 0.9, c.y);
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
                o.albedo = mix(o.albedo, inner.rgb * mix(1.0, 0.35, under * under), open);
                o.night *= 1.0 - open;
                o.gloss *= 1.0 - open;
                tilt *= 1.0 - open;
                let deep_heat = sqrt(clamp(heat, 0.0, 1.0));
                o.glow = mix(o.glow, hot(deep_heat * heat * (0.08 + 0.34 * n2.x * n2.x) + heat * 0.62 * under * under * under * (0.15 + 1.1 * n3.x * (0.4 + n4.x))), open);
            }
        }
        if bite > 0.0 {
            // Round a bite: blackened, the edge torn and glowing.
            let edge = bite_edge(p, a, c, d4, up, s) / bite;
            let near = 1.0 - smoothstep(0.0, 0.55, edge + (n2.x - 0.5) * 0.35);
            o.albedo = mix(o.albedo, vec3<f32>(0.02, 0.018, 0.016) * (0.5 + n4.x + n3.x), near * 0.85 * left);
            o.night *= 1.0 - near;
            let lip = (1.0 - smoothstep(0.03, 0.10, edge)) * f3;
            o.albedo = mix(o.albedo, vec3<f32>(0.2, 0.18, 0.16) * (0.3 + n4.x), lip * 0.6);
            tilt -= dir * lip * 0.8;
            o.glow += hot(heat * (1.0 - smoothstep(0.0, 0.13, edge + (n3.x - 0.5) * 0.12)) * (0.55 + 0.6 * n3.x)) * facing;
        }
    }
    o.normal = normalize(n - (tilt - n * dot(tilt, n)));
    return o;
}

// The inner side of the hull's far skin, seen through a bite: frames on dark plating.
fn lining(tag: u32, x: vec3<f32>, n: vec3<f32>, px: f32) -> Burnt {
    let base = slot_base(tag);
    let up = scars[base].yzw;
    let s = scars[base + 1u].x;
    var u = cross(up, n);
    if dot(u, u) < 0.15 { u = cross(vec3<f32>(up.y, up.z, up.x), n); }
    u = normalize(u);
    let g = vec2<f32>(dot(x, u), dot(x, cross(n, u))) / (s * vec2<f32>(1.3, 2.1));
    let aa = clamp(px / s, 0.03, 0.4);
    let line = vec2<f32>(1.0) - smoothstep(vec2<f32>(0.1), vec2<f32>(0.1 + aa), abs(fract(g) - 0.5));
    let rough = 0.4 + 1.2 * noise(x / s * 2.3);
    return Burnt(mix(vec3<f32>(0.007), vec3<f32>(0.035, 0.031, 0.027), max(line.x, line.y * 0.7)) * rough, 0.0, 0.0, vec3<f32>(0.0), n);
}
