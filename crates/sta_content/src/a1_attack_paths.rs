//! Armada I Director’s Cut maneuvers (`3D_Paths/*.pth`). The original reads a
//! point count and that many XYZ triples. Each craft names its paths with
//! `attack_path<N>`, starting at zero and stopping at the first missing key.

use std::collections::BTreeMap;
use std::sync::Arc;

use sta_core::{Fixed, Vec3};
use sta_vfs::Vfs;

use crate::{UnitDef, Warning};

const PATH_DIR: &str = "3d_paths/";

fn parse(bytes: &[u8]) -> Option<Arc<[Vec3]>> {
    let mut tokens = std::str::from_utf8(bytes).ok()?.split_ascii_whitespace();
    let count = tokens.next()?.parse::<usize>().ok()?;
    if count == 0 {
        return None;
    }
    let mut component = || {
        let value: f32 = tokens.next()?.parse().ok()?;
        value.is_finite().then(|| Fixed::from_f64(f64::from(value)))
    };
    let mut points = Vec::new();
    for _ in 0..count {
        points.push(Vec3 { x: component()?, y: component()?, z: component()? });
    }
    Some(points.into())
}

pub(crate) fn attach<'a>(vfs: &Vfs, units: impl Iterator<Item = &'a mut UnitDef>) -> Vec<Warning> {
    let mut warnings = Vec::new();
    let mut paths = BTreeMap::new();
    for file in vfs.list(PATH_DIR) {
        let Some(name) = file.strip_prefix(PATH_DIR).filter(|name| !name.contains('/') && name.ends_with(".pth")) else {
            continue;
        };
        match vfs.read(&file).and_then(Result::ok).and_then(|bytes| parse(&bytes)) {
            Some(points) => { paths.insert(name.to_owned(), points); }
            None => warnings.push(Warning::new(file, "invalid Armada I attack path")),
        }
    }

    let default = paths.values().next();
    for unit in units.filter(|u| u.movement.max_speed > Fixed::ZERO) {
        let mut paths_for_unit = Vec::new();
        if unit.raw.str("attack_path0").is_none() {
            paths_for_unit.extend(default.cloned());
        } else {
            for i in 0.. {
                let Some(name) = unit.raw.str(&format!("attack_path{i}")) else { break };
                if let Some(path) = paths.get(&name.trim().to_ascii_lowercase()) {
                    paths_for_unit.push(Arc::clone(path));
                } else {
                    warnings.push(Warning::new(&unit.odf, format!("Armada I attack path {name:?} unavailable")));
                }
            }
        }
        unit.a1_attack_paths = paths_for_unit.into();
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_point_count_delimits_xyz_triples() {
        let points = parse(b"2\r\n-1.5 2 30\r\n0 -6 -15\r\nignored").unwrap();
        assert_eq!(points.as_ref(), [Vec3::from_f32([-1.5, 2.0, 30.0]), Vec3::from_f32([0.0, -6.0, -15.0])]);
        assert!(parse(b"2 1 2 3").is_none());
        assert!(parse(b"1 1 NaN 3").is_none());
    }

    #[test]
    fn named_paths_use_authored_order_and_stop_at_the_first_gap() {
        let Ok(dir) = std::env::var("STA64_TEST_A1_INSTALL") else {
            return;
        };
        let mut vfs = Vfs::default();
        vfs.push_dir("root".into(), dir.into()).unwrap();
        let mut craft = UnitDef::new("test", "craft");
        craft.movement.max_speed = Fixed::ONE;
        craft.raw = Arc::new(sta_odf::resolve("test", &mut |_| Some(r#"
            attack_path0 = "F5AP2.PTH"
            attack_path1 = "p3.pth"
            attack_path3 = "p2.pth"
        "#.into())).unwrap());

        assert!(attach(&vfs, [&mut craft].into_iter()).is_empty());
        let counts: Vec<_> = craft.a1_attack_paths.iter().map(|path| path.len()).collect();
        assert_eq!(counts, [11, 5]);
    }
}
