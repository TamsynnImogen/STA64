//! Unsaved A2 maps enter the same authoring pipeline as installed maps. The
//! request is self-contained so the loading screen needs no temporary file.
use sta_bzn::{Map, StartLoc};

fn dimensions(name: &str, width: &str, depth: &str) -> Result<[u32; 2], String> {
    if name.is_empty() || name.len() > 48 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b' ')) {
        return Err("Use 1–48 letters (A–Z), digits, spaces, underscores or hyphens for the map name".into());
    }
    // Limit newly allocated playfields only. Do not constrain legacy maps.
    let size = |text: &str| text.parse::<u32>().ok().filter(|n| (1000..=50000).contains(n))
        .ok_or_else(|| "Map width and depth must each be 1000–50000".to_owned());
    Ok([size(width)?, size(depth)?])
}

pub(crate) fn request(name: &str, width: &str, depth: &str) -> Result<super::OpenMap, String> {
    let name = name.trim();
    let [x, z] = dimensions(name, width, depth)?;
    Ok(super::OpenMap(format!("new:{x}x{z}/{name}.bzn")))
}

pub(super) fn bytes(spec: &str) -> Result<Vec<u8>, String> {
    let (size, name) = spec.strip_suffix(".bzn").and_then(|s| s.split_once('/')).ok_or("Invalid map name")?;
    let (width, depth) = size.split_once('x').ok_or("Invalid map dimensions")?;
    let [x, z] = dimensions(name, width, depth)?.map(|n| n as f32);
    let start = |fraction: f32, kind: &str| StartLoc {
        pos: [x * fraction, 0.0, z * 0.5],
        team: -1,
        race: "race-unspecified".into(),
        kind: kind.into(),
    };
    // Slot zero is neutral. The two playable starts can be edited in Map Properties.
    let map = Map {
        version: 3013,
        description: name.to_owned(),
        file_name: format!("{name}.bzn"),
        min_extent: [0.0, -500.0, 0.0],
        size: [x, 1000.0, z],
        ambient: [0.3; 3],
        start_count: 2,
        start_locs: vec![start(0.5, "empty"), start(0.2, "player"), start(0.8, "ai-medium")],
        ..Default::default()
    };
    sta_bzn::write::write(&map).map_err(|error| error.to_string())
}

#[test]
fn blank_map_can_be_populated_saved_twice_and_reopened() {
    let path = request("Twin Stars", "10000", "8000").unwrap().0;
    assert_eq!(super::map_stem(&path), Some("Twin Stars"));
    let data = super::read_map(&sta_vfs::Vfs::default(), &path).unwrap();
    let map = sta_bzn::parse(&data).unwrap();
    assert_eq!(map.size, [10000.0, 1000.0, 8000.0]);
    assert_eq!(map.start_count, 2);
    assert_eq!(map.start_locs[1].pos, [2000.0, 0.0, 4000.0]);
    assert!(map.objects.is_empty());
    let mut doc = super::Document::new(path, data, map).unwrap();
    doc.push("scout", 1, [1500.0, 0.0, 850.0], [0.0, 1.0]).unwrap();
    let token = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let folder = std::env::temp_dir().join(format!("sta64-new-map-{token}"));
    let file = doc.save_copy(&folder).unwrap();
    assert_ne!(file, doc.save_copy(&folder).unwrap());
    let loaded = sta_bzn::parse(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(loaded.description, "Twin Stars");
    assert_eq!(loaded.objects[0].odf, "scout");
    assert_eq!(loaded.start_locs, doc.map.start_locs);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn bad_names_and_unsafe_sizes_are_refused_before_loading() {
    for name in [" ", "../x", "a\\b", "saved:bad", "bad.bzn"] {
        assert!(request(name, "6000", "6000").is_err());
    }
    for dim in ["", "999", "NaN", "50001", "-1000"] {
        assert!(request("Twin", dim, "6000").is_err());
        assert!(request("Twin", "6000", dim).is_err());
    }
}
