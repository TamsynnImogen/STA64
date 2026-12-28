//! Generate the sky and miniature planets once, then let egui cache them.
use eframe::egui::*;

pub struct Space {
    sky: TextureHandle,
    blurred_sky: TextureHandle,
    header: Rect,
    halo: TextureHandle,
    vignette: TextureHandle,
    stars: Vec<(Pos2, f32, u8)>,
    elapsed: f64,
    warp: f32,
    planets: Vec<TextureHandle>,
}

fn noise(x: f32, y: f32) -> f32 {
    let sample = |i: i32, j: i32| {
        let n = (i as u32).wrapping_mul(123456791) ^ (j as u32).wrapping_mul(2246822519);
        let k = (n ^ (n >> 15)).wrapping_mul(3266489917);
        k as f32 / u32::MAX as f32 - 0.5
    };
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let i = x.floor() as i32;
    let j = y.floor() as i32;
    let u = smooth(x - i as f32);
    let v = smooth(y - j as f32);
    lerp(
        lerp(sample(i, j)..=sample(i + 1, j), u)..=lerp(sample(i, j + 1)..=sample(i + 1, j + 1), u),
        v,
    )
}

fn clouds(x: f32, y: f32) -> f32 {
    let mut total = 0.;
    let mut scale = 1.;
    let mut weight = 1.;
    for _ in 0..7 {
        total += noise(x * scale, y * scale) * weight;
        scale *= 2.;
        weight *= 0.69;
    }
    total
}

fn pixels(size: [usize; 2], pixel: impl Fn(f32, f32) -> Color32) -> ColorImage {
    let [w, h] = size;
    let mut image = ColorImage::filled(size, Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            image[(x, y)] = pixel(x as f32, y as f32);
        }
    }
    image
}

// Downsample once, then soften the horizon with a five-tap binomial
// filter in each direction. The result is reused across panels and frames.
fn blur_sky(source: &ColorImage) -> ColorImage {
    const BLOCK: usize = 4;
    let [w, h] = source.size;
    let mut image = pixels([w.div_ceil(BLOCK), h.div_ceil(BLOCK)], |x, y| {
        let mut sum = [0u32; 3];
        for j in 0..BLOCK {
            for i in 0..BLOCK {
                let c = source[(
                    (x as usize * BLOCK + i).min(w - 1),
                    (y as usize * BLOCK + j).min(h - 1),
                )];
                sum[0] += u32::from(c.r());
                sum[1] += u32::from(c.g());
                sum[2] += u32::from(c.b());
            }
        }
        let [r, g, b] = sum.map(|v| (v / (BLOCK * BLOCK) as u32) as u8);
        Color32::from_rgb(r, g, b)
    });
    let [width, height] = image.size;
    for (dx, dy) in [(1, 0), (0, 1)] {
        image = pixels(image.size, |x, y| {
            let mut sum = [0u32; 3];
            for (i, weight) in [1, 4, 6, 4, 1].into_iter().enumerate() {
                let offset = i as isize - 2;
                let col = (x as usize)
                    .saturating_add_signed(dx * offset)
                    .min(width - 1);
                let row = (y as usize)
                    .saturating_add_signed(dy * offset)
                    .min(height - 1);
                let c = image[(col, row)];
                for (total, value) in sum.iter_mut().zip([c.r(), c.g(), c.b()]) {
                    *total += weight * u32::from(value);
                }
            }
            let [r, g, b] = sum.map(|v| ((v + 8) / 16) as u8);
            Color32::from_rgb(r, g, b)
        });
    }
    image
}

fn horizon(x: f32, y: f32) -> f32 {
    (x - 1050.).hypot(y - 940.) - 850.
}

fn sky(x: f32, y: f32) -> Color32 {
    let d = horizon(x, y);
    let fade = ((400. - y) / 220.).clamp(0., 1.);
    let sun = (-((x - 760.) / 200.).powi(2)).exp();
    let glow = (-d.abs() / 46.).exp() * (0.4 + sun);
    let mist = if d > 0. {
        (clouds(x / 160., (y + x * 0.39) / 80.) + 0.29).max(0.)
            * (-((y + x * 0.28 - 230.) / 120.).powi(2)).exp()
    } else {
        0.
    };
    let land = if d < 0. {
        let n = clouds(x / 130., (-d).sqrt() * 0.72 + x * 0.003);
        (0.28 + n).max(0.) * (0.58 + sun) * (d / 76.).exp()
    } else {
        0.
    };
    let rim = (-d.abs() / 3.).exp() * (1. + sun) + (-d.abs() / 0.85).exp();
    let stars = if d > 0. && noise(x, y) > 0.498 {
        (noise(y, x) + 0.58) * 188.
    } else {
        0.
    };
    // Keep the nebula close to the planet while preserving its thin sunlit rim.
    let upper_glow = (1. - ((y - 60.) / 240.).clamp(0., 1.)).powi(2);
    let channel = |base: f32, m: f32, l: f32, g: f32, r: f32| {
        (base + (mist * m + land * l + glow * g * upper_glow + rim * r + stars) * fade)
            .clamp(0., 255.) as u8
    };
    Color32::from_rgb(
        channel(1., 17., 43., 27., 64. + 80. * sun),
        channel(1., 10., 25., 14., 39. + 86. * sun),
        channel(1., 18., 34., 19., 56. + 60. * sun),
    )
}

fn planet(x: f32, y: f32, index: usize, tint: [f32; 3]) -> Color32 {
    let ring = index % 3 == 2;
    let radius = if ring { 45. } else { 58. };
    let (u, v) = ((x - 80.) / radius, (y - 80.) / radius);
    let h = 0.36 * u + 0.93 * v;
    let band = (0.93 * u - 0.36 * v).hypot(h * 3.9);
    let r = u.hypot(v);
    if ring && (1.3..1.84).contains(&band) && (r > 1. || h > 0.) {
        return Color32::from_rgba_unmultiplied(
            224,
            195,
            255,
            (135. + 80. * (band * 42.).cos()) as u8,
        );
    }
    if r > 1. {
        return Color32::from_rgba_unmultiplied(
            tint[0] as u8,
            tint[1] as u8,
            tint[2] as u8,
            (72. * ((1. - r) * 13.).exp()) as u8,
        );
    }
    let z = (1. - r * r).sqrt();
    let light = (0.29 * z - 0.45 * u - 0.79 * v).max(0.);
    let n = clouds(
        u * 2. + index as f32 * 51.,
        (h + 0.15 * z) * 10. + noise(u * 3., v * 3.),
    );
    let k = light * (0.74 + n * 0.6) + 0.28 * (1. - z).powi(5);
    let rgb =
        tint.map(|c| (8. + k * c + light.powi(3) * 95. + (n - 0.3).max(0.) * light * 120.) as u8);
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

// Shared by the bar texture and the rail where it meets the bars.
pub fn side_shade(u: f32) -> f32 {
    95. * (2. * u - 1.).abs().powi(10)
}

// Bake the diffuse light and stationary grain once at roughly one texel
// per point. Fade both into the existing shade at the rail joints.
fn panel_light(x: f32, y: f32) -> Color32 {
    let u = x / 895.;
    let v = y / 67.;
    let mut light = 0.;
    for (cx, cy, intensity) in [
        (0.12, 0.62, 1.),
        (0.33, 0.43, 0.82),
        (0.56, 0.58, 1.),
        (0.76, 0.47, 0.87),
        (0.92, 0.59, 1.),
    ] {
        let d = ((u - cx) / 0.112).powi(2) + ((v - cy) / 0.76).powi(2);
        light += intensity * (-d).exp();
    }
    let mask = (u * 20.).min(1.);
    let grain = noise(x, y) * 12.;
    let shade = side_shade(u) + 55. * (1. - v).powi(3);
    let alpha = shade + mask * (42. - 31. * light + grain);
    let warmth = mask * 23. * light;
    Color32::from_rgba_premultiplied(
        warmth as u8,
        (warmth * 0.79) as u8,
        (warmth * 0.48) as u8,
        alpha as u8,
    )
}

impl Space {
    pub fn new(ctx: &Context) -> Self {
        let palette = [
            [73., 202., 245.],
            [251., 149., 79.],
            [175., 135., 255.],
            [86., 226., 194.],
            [232., 106., 108.],
            [107., 149., 252.],
            [245., 193., 113.],
        ];
        let load = |name, image| ctx.load_texture(name, image, TextureOptions::LINEAR);
        let background = pixels([1200, 400], sky);
        Self {
            header: Rect::NOTHING,
            stars: Vec::with_capacity(650),
            vignette: load("LCARS matte glass", pixels([896, 68], panel_light)),
            halo: load(
                "star halo",
                pixels([16, 16], |x, y| {
                    let d = (x - 7.5).hypot(y - 7.5);
                    Color32::from_white_alpha((255. * (-d * d / 12.).exp()) as u8)
                }),
            ),
            blurred_sky: load("blurred sky", blur_sky(&background)),
            elapsed: 0.,
            warp: 0.,
            sky: load("sky", background),
            planets: palette
                .into_iter()
                .enumerate()
                .map(|(i, c)| load("planet", pixels([160, 160], |x, y| planet(x, y, i, c))))
                .collect(),
        }
    }
    pub fn planet(&self, p: &Painter, c: Pos2, index: usize, size: f32) {
        p.image(
            self.planets[index % self.planets.len()].id(),
            Rect::from_center_size(c, Vec2::splat(size)),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    // Map one continuous shade across the bar with its darkest edge facing out.
    pub fn vignette(&self, p: &Painter, area: Rect, split: f32, radius: u8, bottom: bool) {
        let (y0, y1) = if bottom { (1., 0.) } else { (0., 1.) };
        let left = if bottom {
            CornerRadius {
                sw: radius,
                ..Default::default()
            }
        } else {
            CornerRadius {
                nw: radius,
                ..Default::default()
            }
        };
        let cap = (area.height() / 2.) as u8;
        let right = CornerRadius {
            ne: cap,
            se: cap,
            ..Default::default()
        };
        for (rect, corners) in [
            (area.with_max_x(split), left),
            (area.with_min_x(split), right),
        ] {
            let u = |x| (x - area.left()) / area.width();
            let uv = Rect::from_min_max(pos2(u(rect.left()), y0), pos2(u(rect.right()), y1));
            p.add(
                epaint::RectShape::filled(rect, corners, Color32::WHITE)
                    .with_texture(self.vignette.id(), uv),
            );
        }
    }

    pub fn frosted_backdrop(&self, p: &Painter, area: Rect) {
        // Keep the backdrop anchored to the window as the library scrolls.
        // Clamping beyond the sky samples its solid navy bottom edge.
        let uv = |pos: Pos2| ((pos - self.header.min) / self.header.size()).to_pos2();
        // Fade the blur and the black tint together into the original sky.
        // The bracket masks the other three edges.
        // Keep the glass dark behind the labels.
        let fade = 48.;
        let opacity = |x: f32| {
            let t = ((area.right() - x) / fade).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let mut mesh = Mesh::with_texture(self.blurred_sky.id());
        for i in 0..=13 {
            let x = if i == 0 {
                area.left()
            } else {
                area.right() - fade * (13 - i) as f32 / 12.
            };
            let color = Color32::from_rgba_unmultiplied(
                83,
                83,
                83,
                (255. * opacity(x) * (1. - 0.84 * self.warp)) as u8,
            );
            for y in [area.top(), area.bottom()] {
                let pos = pos2(x, y);
                mesh.vertices.push(epaint::Vertex {
                    pos,
                    uv: uv(pos),
                    color,
                });
            }
            if i > 0 {
                let j = 2 * i;
                mesh.add_triangle(j - 2, j, j + 1);
                mesh.add_triangle(j - 2, j + 1, j - 1);
            }
        }
        p.add(mesh);
        let inside = area.shrink(5.);
        for &(center, size, alpha) in &self.stars {
            if inside.contains(center) {
                p.image(
                    self.halo.id(),
                    Rect::from_center_size(center, Vec2::splat(7. + size * 3.)),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::from_white_alpha((alpha as f32 * opacity(center.x) / 12.) as u8),
                );
            }
        }
    }

    pub fn paint(&mut self, p: &Painter, bounds: Rect, running: bool) {
        self.warp = p
            .ctx()
            .animate_bool_with_time(Id::new("warp-flight"), running, 0.9);
        let (focused, dt) = p.ctx().input(|i| (i.focused, i.unstable_dt));
        if focused {
            // Avoid jumping forward on the first frame after a fullscreen game.
            self.elapsed += f64::from(dt.min(0.1));
            p.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        p.rect_filled(bounds, 0, Color32::BLACK);
        self.header = Rect::from_min_size(bounds.min, vec2(bounds.width(), 320.));
        p.image(
            self.sky.id(),
            self.header,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::from_white_alpha((255. * (1. - self.warp)) as u8),
        );
        if self.warp > 0. {
            let origin = bounds.center_top() + vec2(0., bounds.height() * 0.34);
            for i in 0..340 {
                let ray = Vec2::angled(i as f32 * 2.399963);
                let phase =
                    (noise(i as f32, 13.) + 0.5 + (self.elapsed * 0.46).fract() as f32).fract();
                let radius = bounds.size() * ray * phase.powi(3);
                let head = origin + radius;
                let tail = head - radius * (0.23 * self.warp);
                let alpha = (205. * self.warp * phase.powi(2)) as u8;
                let [r, g, b] = [[255, 218, 180], [209, 188, 216], [245, 236, 227]][i % 3];
                p.line_segment(
                    [tail, head],
                    Stroke::new(0.7 + phase, Color32::from_rgba_unmultiplied(r, g, b, alpha)),
                );
            }
        }
        // Faint distant stars are baked into the nebula. Two closer layers
        // move at different speeds, fading out at the planet's horizon.
        self.stars.clear();
        for i in 0..650 {
            let near = i % 4 == 0;
            let x = drift(
                0.5 + noise(i as f32, 23.),
                bounds.width(),
                self.elapsed,
                near,
            );
            let y = (0.5 + noise(i as f32, 34.)) * bounds.height();
            let visibility = if y < 320. {
                let d = horizon(x * 1200. / bounds.width(), y * 1.25);
                (d / 36.)
                    .clamp(0., 1.)
                    .max(((y - 220.) / 100.).clamp(0., 1.))
            } else {
                1.
            };
            let alpha = (55 + i % 97) as f32 * visibility * (1. - self.warp);
            let center = bounds.min + vec2(x, y);
            let radius = if near { 1.05 } else { 0.62 };
            self.stars.push((center, radius, alpha as u8));
            p.circle_filled(center, radius, Color32::from_white_alpha(alpha as u8));
        }
    }
}

fn drift(seed: f32, width: f32, seconds: f64, near: bool) -> f32 {
    let speed = if near { 3.6 } else { 1.2 };
    (f64::from(seed * width) + seconds * speed).rem_euclid(f64::from(width.max(1.))) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matte_light_preserves_rail_join_and_warms_panel_center() {
        assert_eq!(
            panel_light(0., 63.),
            Color32::from_black_alpha(side_shade(0.) as u8)
        );
        let center = panel_light(500., 36.);
        assert!(center.r() > center.b());
        assert!(center.a() < panel_light(500., 0.).a());
    }

    #[test]
    fn blur_softens_an_edge_and_preserves_uniform_areas() {
        let sky = pixels([40, 9], |x, _| {
            if x < 20. {
                Color32::BLACK
            } else {
                Color32::WHITE
            }
        });
        let blurred = blur_sky(&sky);
        assert_eq!(blurred.size, [10, 3]);
        assert_eq!(blurred[(0, 0)], Color32::BLACK);
        assert_eq!(blurred[(9, 2)], Color32::WHITE);
        assert!((1..128).contains(&blurred[(4, 1)].r()));
        assert!((128..255).contains(&blurred[(5, 1)].r()));
    }

    #[test]
    fn stars_drift_at_different_depths_and_wrap() {
        assert_eq!(drift(0.5, 100., 10., false), 62.);
        assert_eq!(drift(0.5, 100., 10., true), 86.);
        assert_eq!(drift(0.5, 100., 50., true), 30.);
    }
}
