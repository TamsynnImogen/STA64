//! Numeric labels for individual directional shield pools in a selection card.
use sta_sim::Fixed;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldValueMode {
    Percent,
    Amount,
}

impl ShieldValueMode {
    pub fn from_setting(setting: Option<f32>) -> Option<Self> {
        match setting {
            Some(1.0) => Some(Self::Percent),
            Some(2.0) => Some(Self::Amount),
            _ => None,
        }
    }

    pub fn read(self, [current, maximum]: [Fixed; 2]) -> Option<ShieldValue> {
        if maximum <= Fixed::ZERO {
            return None;
        }
        let max = maximum.to_f32();
        let now = current.to_f32().clamp(0.0, max);
        let ratio = now / max;
        let amount = match self {
            Self::Percent => Amount::Percent((100.0 * ratio).round() as u32),
            Self::Amount => Amount::Pair(now.round() as u32, max.round() as u32),
        };
        let level = if ratio <= 0.25 {
            ShieldLevel::Critical
        } else if ratio <= 0.5 {
            ShieldLevel::Low
        } else {
            ShieldLevel::Normal
        };
        Some(ShieldValue { amount, level })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShieldLevel {
    Normal,
    Low,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Amount {
    Percent(u32),
    Pair(u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShieldValue {
    amount: Amount,
    pub level: ShieldLevel,
}

impl fmt::Display for ShieldValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.amount {
            Amount::Percent(value) => write!(f, "{value}"),
            Amount::Pair(now, cap) => write!(f, "{now}/{cap}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_modes_read_the_selected_pool_and_round_halves_up() {
        let read = |mode: f32, now, cap| {
            ShieldValueMode::from_setting(Some(mode))?
                .read([Fixed::from_f64(now), Fixed::from_f64(cap)])
                .map(|v| (v.to_string(), v.level))
        };
        assert_eq!(read(1., 1., 8.), Some(("13".into(), ShieldLevel::Critical)));
        assert_eq!(read(2., 2.5, 5.), Some(("3/5".into(), ShieldLevel::Low)));
        assert_eq!(
            read(2., 0., 72.),
            Some(("0/72".into(), ShieldLevel::Critical))
        );
        assert_eq!(read(1., 9., 8.), Some(("100".into(), ShieldLevel::Normal)));
        assert_eq!(read(1., 0., 0.), None);
        assert_eq!(read(0., 1., 1.), None);
        assert_eq!(ShieldValueMode::from_setting(None), None);
    }
}
