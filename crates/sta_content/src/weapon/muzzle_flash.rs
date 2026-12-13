//! Presentation metadata on a resolved weapon, independent of its ordnance.
use sta_odf::Odf;

#[derive(Debug, Clone, PartialEq)]
pub struct MuzzleFlash {
    pub sprite: String,
    pub size: f32,
    pub duration: f32,
    pub color: [f32; 3],
}

impl MuzzleFlash {
    /// Invalid overrides suppress the whole effect. A missing key alone takes its default.
    pub fn read(odf: &Odf) -> Option<Self> {
        let sprite = odf.str("muzzleFlashSprite")?.trim();
        if sprite.is_empty() || sprite.len() > 255 || sprite.contains('\0') {
            return None;
        }
        let positive = |key: &str, default: f32, max: f32| {
            let Some(raw) = odf.str(key) else {
                return Some(default);
            };
            let s = raw.trim();
            let value = s
                .strip_suffix(['f', 'F'])
                .unwrap_or(s)
                .parse::<f32>()
                .ok()?;
            (value > 0.0 && value <= max).then_some(value)
        };
        let mut color = [1.0; 3];
        if let Some(raw) = odf.str("muzzleFlashColor") {
            let mut rgb = raw.split_ascii_whitespace();
            for channel in &mut color {
                *channel = rgb.next()?.parse::<f32>().ok()?;
                if !(0.0..=1.0).contains(channel) {
                    return None;
                }
            }
            if rgb.next().is_some() {
                return None;
            }
        }
        Some(Self {
            sprite: sprite.to_ascii_lowercase(),
            size: positive("muzzleFlashSize", 8.0, 10000.0)?,
            duration: positive("muzzleFlashDuration", 0.12, 10.0)?,
            color,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flash(overrides: &str) -> Option<MuzzleFlash> {
        let odf = sta_odf::resolve("child", &mut |name| {
            Some(if name.starts_with("child") {
                format!("#include \"parent.odf\"\n{overrides}\n")
            } else {
                "muzzleFlashSprite = \"SparkBlue\"\n".into()
            })
        })
        .unwrap();
        MuzzleFlash::read(&odf)
    }

    #[test]
    fn inherited_defaults_limits_and_explicit_disable() {
        assert_eq!(
            flash("").unwrap(),
            MuzzleFlash {
                sprite: "sparkblue".into(),
                size: 8.0,
                duration: 0.12,
                color: [1.0; 3],
            }
        );
        let f = flash(
            "muzzleFlashSize = 10000F\nmuzzleFlashDuration = 10f\nmuzzleFlashColor = \"0 1 0.25\"",
        )
        .unwrap();
        assert_eq!(
            (f.size, f.duration, f.color),
            (10000.0, 10.0, [0.0, 1.0, 0.25])
        );
        assert!(flash("muzzleFlashSprite = \"\"").is_none());
        for len in [255, 256] {
            assert_eq!(
                flash(&format!("muzzleFlashSprite = \"{}\"", "x".repeat(len))).is_some(),
                len == 255
            );
        }
    }

    #[test]
    fn invalid_overrides_do_not_silently_take_defaults() {
        for bad in [
            "Size = 10001",
            "Size = 0",
            "Size = 2ff",
            "Duration = -1",
            "Duration = 10.1",
            "Duration = NaN",
            "Duration = 0.5 1",
            "Color = \"1 1\"",
            "Color = \"1 1 1 0\"",
            "Color = \"1 -0.01 1\"",
            "Color = \"NaN 1 1\"",
            "Color = \"0 0 1.01\"",
        ] {
            assert!(flash(&format!("muzzleFlash{bad}")).is_none(), "{bad}");
        }
    }
}
