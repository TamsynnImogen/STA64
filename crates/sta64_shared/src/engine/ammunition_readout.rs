//! Presentation of an A2FO ammunition store from the latest simulation view.
use sta_content::ammunition::{Recharge, Store};
use sta_sim::Fixed;

#[derive(Debug, PartialEq, Eq)]
pub enum AmmunitionValue {
    Text(String),
    Ready,
    Waiting,
    Bar,
}

/// `pool` carries the placed craft's current quantity and capacity. The
/// definition supplies the reload policy, which can require a nearby provider.
pub fn readout(
    mode: Option<f32>,
    pool: [Fixed; 2],
    policy: Store,
    supplied: bool,
) -> Option<AmmunitionValue> {
    let capacity = i128::from(pool[1].to_bits());
    if capacity <= 0 {
        return None;
    }
    let current = i128::from(pool[0].to_bits()).clamp(0, capacity);
    let value = match mode {
        Some(1.0) => {
            // The host tolerates a ten-thousandth of a unit below an integer.
            let one = i128::from(Fixed::ONE.to_bits());
            let whole = |bits| (bits + one / 10_000) / one;
            AmmunitionValue::Text(format!("{}/{}", whole(current), whole(capacity)))
        }
        Some(2.0) if current * 10_000 >= capacity * 9_999 => AmmunitionValue::Ready,
        Some(2.0) => {
            let can_reload = match policy.recharge {
                Recharge::Automatic => true,
                Recharge::Resupply => supplied,
                Recharge::None => false,
            };
            if can_reload && policy.rate > Fixed::ZERO {
                let remaining = (capacity - current) as u64;
                let seconds = remaining.div_ceil(policy.rate.to_bits() as u64);
                AmmunitionValue::Text(format!("{seconds} s"))
            } else {
                AmmunitionValue::Waiting
            }
        }
        Some(3.0) => AmmunitionValue::Bar,
        _ => AmmunitionValue::Text(format!("{}%", (current * 100 + capacity / 2) / capacity)),
    };
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AmmunitionValue::*;

    fn reading(
        mode: f32,
        now: f64,
        cap: f64,
        recharge: Recharge,
        supplied: bool,
    ) -> Option<AmmunitionValue> {
        let store = Store {
            rate: Fixed::from_int(2),
            recharge,
            ..Store::default()
        };
        readout(
            Some(mode),
            [Fixed::from_f64(now), Fixed::from_f64(cap)],
            store,
            supplied,
        )
    }

    #[test]
    fn percentages_and_quantities_handle_fractional_store_levels() {
        let value = |mode, now, cap| reading(mode, now, cap, Recharge::None, false);
        assert_eq!(value(0., 1., 8.), Some(Text("13%".into())));
        assert_eq!(value(0., 0.99, 8.), Some(Text("12%".into())));
        assert_eq!(value(1., 2.99995, 8.), Some(Text("3/8".into())));
        assert_eq!(value(1., 2.999, 8.), Some(Text("2/8".into())));
        assert_eq!(value(0., 9., 8.), Some(Text("100%".into())));
        assert_eq!(value(0., -1., 8.), Some(Text("0%".into())));
        assert_eq!(value(3., 1., 8.), Some(Bar));
        assert_eq!(value(0., 0., 0.), None);
    }

    #[test]
    fn recharge_uses_live_capacity_and_provider_availability() {
        let timed = |now, mode, supplied| reading(2., now, 100., mode, supplied);
        assert_eq!(timed(99.995, Recharge::None, false), Some(Ready));
        assert_eq!(
            timed(99.98, Recharge::Automatic, false),
            Some(Text("1 s".into()))
        );
        assert_eq!(
            timed(94.5, Recharge::Resupply, true),
            Some(Text("3 s".into()))
        );
        assert_eq!(timed(94.5, Recharge::Resupply, false), Some(Waiting));
        assert_eq!(timed(94.5, Recharge::None, true), Some(Waiting));
    }
}
