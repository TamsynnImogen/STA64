//! Generate the sky and miniature planets once, then let egui cache them.
use eframe::egui::*;

pub struct Space {
    sky: TextureHandle,
    elapsed: f64,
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

fn texture(
    ctx: &Context,
    name: &str,
    size: [usize; 2],
    pixel: impl Fn(f32, f32) -> Color32,
) -> TextureHandle {
    let [w, h] = size;
    let mut image = ColorImage::filled(size, Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            image[(x, y)] = pixel(x as f32, y as f32);
        }
    }
    ctx.load_texture(name, image, TextureOptions::LINEAR)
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
    let channel = |base: f32, m: f32, l: f32, g: f32, r: f32| {
        (base + (mist * m + land * l + glow * g + rim * r + stars) * fade) as u8
    };
    Color32::from_rgb(
        channel(6., 38., 45., 24., 92.),
        channel(11., 30., 94., 92., 175.),
        channel(23., 92., 135., 149., 200.),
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
        Self {
            elapsed: 0.,
            sky: texture(ctx, "sky", [1200, 400], sky),
            planets: palette
                .into_iter()
                .enumerate()
                .map(|(i, c)| texture(ctx, "planet", [160, 160], |x, y| planet(x, y, i, c)))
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
    pub fn paint(&mut self, p: &Painter, bounds: Rect) {
        let (focused, dt) = p.ctx().input(|i| (i.focused, i.unstable_dt));
        if focused {
            // Avoid jumping forward on the first frame after a fullscreen game.
            self.elapsed += f64::from(dt.min(0.1));
            p.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        p.rect_filled(bounds, 0, Color32::from_rgb(6, 11, 23));
        let header = Rect::from_min_size(bounds.min, vec2(bounds.width(), 320.));
        p.image(
            self.sky.id(),
            header,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        // Faint distant stars are baked into the nebula. Two closer layers
        // move at different speeds, fading out at the planet's horizon.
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
            let alpha = (55 + i % 97) as f32 * visibility;
            p.circle_filled(
                bounds.min + vec2(x, y),
                if near { 0.94 } else { 0.57 },
                Color32::from_white_alpha(alpha as u8),
            );
        }
    }
}

fn drift(seed: f32, width: f32, seconds: f64, near: bool) -> f32 {
    let speed = if near { 1.6 } else { 0.55 };
    (f64::from(seed * width) + seconds * speed).rem_euclid(f64::from(width.max(1.))) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_drift_at_different_depths_and_wrap() {
        assert_eq!(drift(0.5, 100., 10., false), 55.5);
        assert_eq!(drift(0.5, 100., 10., true), 66.);
        assert_eq!(drift(0.5, 100., 50., true), 30.);
    }
}
