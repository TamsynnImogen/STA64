//! The one last-saved Instant Action setup. IDs are resolved against the mounted
//! content on load; a preset never selects a map or race by its list position.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use sta_content::StartingResources;

use super::data::{RANDOM_SIDE, SetupFog, SetupStartMarkers};
use super::{ScreenData, Seat, SeatControl, SetupDraft};
use crate::clock::MatchSpeed;

const FILE_NAME: &str = "instant-action-setup.cfg";
const VERSION: &str = "1";
const MAX_BYTES: u64 = 64 * 1024;

pub(super) fn save(draft: &SetupDraft, data: &ScreenData) -> Result<(), String> {
    let dir = crate::shared::user_dirs::config_dir().ok_or("No per-user config folder is available")?;
    save_at(&dir.join(FILE_NAME), draft, data)
}

pub(super) fn load(data: &ScreenData) -> Result<SetupDraft, String> {
    let dir = crate::shared::user_dirs::config_dir().ok_or("No per-user config folder is available")?;
    load_at(&dir.join(FILE_NAME), data)
}

fn save_at(path: &Path, draft: &SetupDraft, data: &ScreenData) -> Result<(), String> {
    validate(draft, data)?;
    let map = &data.maps[draft.map].def.name;
    let mut text = format!(
        "version={VERSION}\nmap={}\nseed={}\nseat_count={}\nobserving={}\nreturn_row={}\nspeed={}\nresources={}\nofficer_limit={}\ndirectors_cut={}\nallow_warp={}\nferengi={}\nauto_special_weapons={}\nmap_depth={}\ncolour={}\nfog={}\nrandom_placement={}\npreview_visible={}\nstart_markers={}\n",
        encode(map),
        draft.seed,
        draft.seats.len(),
        draft.observing,
        draft.return_row,
        speed_key(draft.speed),
        resources_key(draft.options.starting_resources),
        draft.options.officer_limit,
        draft.options.directors_cut,
        draft.options.allow_warp,
        draft.options.ferengi,
        draft.options.auto_special_weapons,
        draft.options.map_depth.key(),
        draft
            .colour
            .map_or_else(|| "default".to_owned(), |n| n.to_string()),
        draft.fog.key(),
        draft.random_placement,
        draft.preview_visible,
        draft.start_markers.key()
    );
    text.push_str(&format!("tech_level={}\n", draft.options.tech_level));
    text.push_str(&format!("build_time_percent={}\n", draft.options.build_time_percent));
    for slider in sta_content::setup_sliders::Slider::ALL {
        text.push_str(&format!("{}={}\n", slider.key(), draft.options.slider_percent(slider)));
    }
    if let Some(start) = draft.options.armada_one_start {
        use sta_content::StartingUnits;
        let mode = match start.units {
            StartingUnits::Map => "map",
            StartingUnits::Minimal => "minimal",
            StartingUnits::Standard => "standard",
            StartingUnits::Super => "super",
        };
        let stock = start.stock;
        text.push_str(&format!("a1_units={mode}\na1_dilithium={}\na1_crew={}\na1_officers={}\n",
            stock.dilithium, stock.crew, stock.officers));
    }
    for (i, seat) in draft.seats.iter().enumerate() {
        let control = match seat.control {
            SeatControl::Human => "human",
            SeatControl::Easy => "easy",
            SeatControl::Computer => "computer",
            SeatControl::Hard => "hard",
            SeatControl::Mcp => "mcp",
            SeatControl::Idle => "idle",
        };
        text.push_str(&format!(
            "seat.{i}.control={control}\nseat.{i}.race={}\nseat.{i}.team={}\n",
            encode(&seat.race),
            seat.team
        ));
    }
    crate::ui::settings::write_atomic(path, &text).map_err(|e| {
        format!(
            "Cannot save Instant Action settings to {}: {e}",
            path.display()
        )
    })
}

fn load_at(path: &Path, data: &ScreenData) -> Result<SetupDraft, String> {
    let file = std::fs::File::open(path).map_err(|e| {
        format!(
            "Cannot open Instant Action settings at {}: {e}",
            path.display()
        )
    })?;
    let len = file
        .metadata()
        .map_err(|e| format!("Cannot inspect Instant Action settings: {e}"))?
        .len();
    if len > MAX_BYTES {
        return Err("Instant Action settings file is too large".into());
    }
    let mut text = String::new();
    file.take(MAX_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("Cannot read Instant Action settings: {e}"))?;
    if text.len() as u64 > MAX_BYTES {
        return Err("Instant Action settings file is too large".into());
    }
    let mut fields = BTreeMap::new();
    for (line, raw) in text.lines().enumerate() {
        let raw = raw.trim_end_matches('\r');
        if raw.is_empty() {
            continue;
        }
        let (key, value) = raw
            .split_once('=')
            .ok_or_else(|| format!("Invalid Instant Action settings line {}", line + 1))?;
        if key.is_empty() || fields.insert(key, value).is_some() {
            return Err(format!(
                "Invalid or repeated Instant Action setting '{key}'"
            ));
        }
    }
    let get = |key: &str| {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("Instant Action setting '{key}' is missing"))
    };
    if get("version")? != VERSION {
        return Err("Unsupported Instant Action settings version".into());
    }
    let map_name = decode(get("map")?)?;
    let map = data
        .maps
        .iter()
        .position(|m| m.def.name == map_name)
        .ok_or_else(|| format!("Saved map '{map_name}' is not available in the mounted content"))?;
    let slots = data.maps[map].slots();
    let count = number::<usize>(get("seat_count")?, "seat_count")?;
    if count != slots || count < 2 {
        return Err("Saved seat count does not match the mounted map".into());
    }
    let races = data.races_for_map(map);
    let mut seats = Vec::with_capacity(count);
    for i in 0..count {
        let control = match get(&format!("seat.{i}.control"))? {
            "human" => SeatControl::Human,
            "easy" => SeatControl::Easy,
            "computer" => SeatControl::Computer,
            "hard" => SeatControl::Hard,
            "mcp" => SeatControl::Mcp,
            "idle" => SeatControl::Idle,
            _ => return Err(format!("Invalid control for seat {}", i + 1)),
        };
        let race = decode(get(&format!("seat.{i}.race"))?)?;
        let race = if race == RANDOM_SIDE {
            race
        } else {
            data.seat_race(map, i, &race, &races)
                .map(str::to_owned)
                .ok_or_else(|| {
                    format!("Saved race '{race}' is not available in the mounted content")
                })?
        };
        let team = number::<u8>(get(&format!("seat.{i}.team"))?, "team")?;
        seats.push(Seat {
            control,
            race,
            team,
        });
    }
    let mut draft = SetupDraft::new(data);
    draft.map = map;
    draft.seed = number(get("seed")?, "seed")?;
    draft.seats = seats;
    draft.observing = boolean(get("observing")?, "observing")?;
    draft.return_row = number(get("return_row")?, "return_row")?;
    draft.speed = match get("speed")? {
        "slow" => MatchSpeed::Slow,
        "normal" => MatchSpeed::Normal,
        "fast" => MatchSpeed::Fast,
        _ => return Err("Invalid Instant Action speed".into()),
    };
    if let Some(level) = fields.get("tech_level") {
        draft.options.tech_level = number(level, "tech_level")?;
    }
    if let Some(value) = fields.get("build_time_percent") {
        let percent = number(value, "build_time_percent")?;
        if sta_sim::setup::GameOptions::build_time_offered(&data.content) {
            draft.options.build_time_percent = percent;
        }
    }
    // The cost and computer-player sliders (Armada II family): a preset made before them has no
    // key and loads the default; where the profile has none the saved value is ignored.
    for slider in sta_content::setup_sliders::Slider::ALL {
        if let Some(value) = fields.get(slider.key()) {
            let percent = number(value, slider.key())?;
            if data.slider_offered(slider) {
                match slider {
                    sta_content::setup_sliders::Slider::AiBuildTime => draft.options.ai_build_time_percent = percent,
                    sta_content::setup_sliders::Slider::AiResourceCost => draft.options.ai_resource_cost_percent = percent,
                    sta_content::setup_sliders::Slider::UnitCost => draft.options.unit_cost_percent = percent,
                }
            }
        }
    }
    draft.options.starting_resources = match get("resources")? {
        "normal" => StartingResources::Normal,
        "lots" => StartingResources::Lots,
        "unlimited" => StartingResources::Unlimited,
        _ => return Err("Invalid Instant Action starting resources".into()),
    };
    draft.options.officer_limit = number(get("officer_limit")?, "officer_limit")?;
    // Old presets have no Armada I rows and take the fresh defaults.
    // A new preset must name the entire set, including the remembered
    // amounts when the map supplies the initial balances.
    if ["a1_units", "a1_dilithium", "a1_crew", "a1_officers"].iter().any(|key| fields.contains_key(key)) {
        use sta_content::StartingUnits;
        let units = match get("a1_units")? {
            "map" => StartingUnits::Map,
            "minimal" => StartingUnits::Minimal,
            "standard" => StartingUnits::Standard,
            "super" => StartingUnits::Super,
            _ => return Err("Invalid a1_units selection".into()),
        };
        let stock = sta_content::a1_start::Stock {
            dilithium: number(get("a1_dilithium")?, "a1_dilithium")?,
            crew: number(get("a1_crew")?, "a1_crew")?,
            officers: number(get("a1_officers")?, "a1_officers")?,
        };
        if !stock.valid() {
            return Err("Invalid Armada I starting amounts".into());
        }
        if data.content.profile() == sta_content::Profile::Sta1Classic {
            // Restore the independently selected technology too. Entering
            // Super in the UI is the only action which auto-selects it.
            draft.options.armada_one_start = Some(sta_content::a1_start::Start { units, stock });
        }
    }
    let directors_cut = fields.get("directors_cut").map_or(Ok(false), |value| boolean(value, "directors_cut"))?;
    draft.options.directors_cut = directors_cut && data.content.profile() == sta_content::Profile::Sta1Classic;
    // The match option "warp allowed" (#1102): a preset made before the option has no key and loads it on; where the
    // content does not offer it the saved value is ignored (the option stays on), but an invalid value is still refused.
    let allow_warp = fields.get("allow_warp").map_or(Ok(true), |value| boolean(value, "allow_warp"))?;
    draft.options.allow_warp = allow_warp || !data.warp_offered();
    // The options "Ferengi" and "automatic special weapons", by the same rule.
    let switch = |key: &str| fields.get(key).map_or(Ok(true), |value| boolean(value, key));
    let (ferengi, auto_specials) = (switch("ferengi")?, switch("auto_special_weapons")?);
    draft.options.ferengi = ferengi || !data.match_switches_offered();
    draft.options.auto_special_weapons = auto_specials || !data.match_switches_offered();
    // The map depth (Armada II family): a preset made before it has no key and loads the normal depth; where the setup
    // does not offer it the saved value is ignored, but an invalid value is still refused.
    let map_depth = match fields.get("map_depth") {
        Some(value) => sta_content::MapDepth::from_key(value).ok_or("Invalid Instant Action map_depth")?,
        None => sta_content::MapDepth::Normal,
    };
    draft.options.map_depth = if data.map_depth_offered() { map_depth } else { sta_content::MapDepth::Normal };
    draft.colour = match get("colour")? {
        "default" => None,
        value => Some(number(value, "colour")?),
    };
    draft.fog = SetupFog::from_key(get("fog")?).ok_or("Invalid Instant Action fog mode")?;
    draft.random_placement = boolean(get("random_placement")?, "random_placement")?;
    draft.preview_visible = boolean(get("preview_visible")?, "preview_visible")?;
    draft.start_markers = SetupStartMarkers::from_key(get("start_markers")?)
        .ok_or("Invalid Instant Action start marker mode")?;
    validate(&draft, data)?;
    Ok(draft)
}

fn validate(draft: &SetupDraft, data: &ScreenData) -> Result<(), String> {
    if draft.options.build_time_percent != draft.options.build_time_counted(&data.content) {
        return Err("Saved build_time_percent is outside the profile range or step".into());
    }
    for slider in sta_content::setup_sliders::Slider::ALL {
        if draft.options.slider_percent(slider) != draft.options.slider_counted(&data.content, slider) {
            return Err(format!("Saved {} is outside the profile range or step", slider.key()));
        }
    }
    let level = draft.options.starting_resources;
    if level.counted(data.content.profile()) != level {
        return Err("Saved starting resources are unavailable in the mounted content".into());
    }
    if draft.options.tech_level >= crate::frontend::tech_level::count(data.content.profile()) {
        return Err("Saved tech level is unavailable in the mounted content".into());
    }
    let map = data
        .maps
        .get(draft.map)
        .ok_or("Selected map is not available")?;
    let slots = map.slots();
    if slots < 2 || draft.seats.len() != slots {
        return Err("Seat count does not match the selected map".into());
    }
    if draft.return_row >= slots {
        return Err("Saved player return row is outside the map".into());
    }
    if draft.seats.iter().filter(|seat| seat.control == SeatControl::Mcp).count() > 1 {
        return Err("Instant Action settings can reserve one MCP slot".into());
    }
    let humans = draft
        .seats
        .iter()
        .enumerate()
        .filter(|(_, s)| s.control == SeatControl::Human)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    if humans.len() != usize::from(!draft.observing)
        || (!draft.observing && humans[0] != draft.return_row)
    {
        return Err("Saved local player and observer mode disagree".into());
    }
    let races = data.races_for_map(draft.map);
    if races.is_empty()
        || draft.seats.iter().enumerate().any(|(row, s)| {
            s.team as usize >= slots
                || (s.race != RANDOM_SIDE && data.seat_race(draft.map, row, &s.race, &races).is_none())
        })
    {
        return Err("Saved race or team is not available for this map".into());
    }
    if let Some(start) = draft.options.armada_one_start {
        let choices = &data.content.rules().a1_start_choices;
        if !choices.dilithium.contains(&start.stock.dilithium)
            || !choices.crew.contains(&start.stock.crew)
            || !choices.officers.contains(&start.stock.officers)
        {
            return Err("Saved starting amounts are unavailable in the mounted content".into());
        }
    }
    let limits = &data.content.rules().officer_limits;
    if (!limits.is_empty() && draft.options.officer_limit as usize >= limits.len())
        || (limits.is_empty() && draft.options.officer_limit != 0)
    {
        return Err("Saved officer limit is not available in the mounted content".into());
    }
    if draft
        .colour
        .is_some_and(|n| n >= data.colours.swatches().len())
    {
        return Err("Saved colour is not available in the mounted palette".into());
    }
    match (draft.random_placement, draft.start_markers) {
        (
            false,
            SetupStartMarkers::All | SetupStartMarkers::Available | SetupStartMarkers::Allies,
        )
        | (true, SetupStartMarkers::All | SetupStartMarkers::None) => {}
        _ => return Err("Saved start marker mode does not match placement mode".into()),
    }
    Ok(())
}

fn speed_key(speed: MatchSpeed) -> &'static str {
    match speed {
        MatchSpeed::Slow => "slow",
        MatchSpeed::Normal => "normal",
        MatchSpeed::Fast => "fast",
    }
}

fn resources_key(resources: StartingResources) -> &'static str {
    match resources {
        StartingResources::Normal => "normal",
        StartingResources::Lots => "lots",
        StartingResources::Unlimited => "unlimited",
    }
}

fn boolean(value: &str, key: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(format!("Invalid boolean for '{key}'")),
    }
}

fn number<T: std::str::FromStr>(value: &str, key: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("Invalid number for '{key}'"))
}

// Keep the file ASCII and escape line breaks, controls and literal percent signs.
fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte == b'%' || !(0x20..0x7f).contains(&byte) {
            out.push_str(&format!("%{byte:02X}"));
        } else {
            out.push(char::from(byte));
        }
    }
    out
}

fn decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes
                .get(i + 1..i + 3)
                .ok_or("Invalid percent escape in Instant Action settings")?;
            let digit = |b: u8| {
                (b as char)
                    .to_digit(16)
                    .map(|n| n as u8)
                    .ok_or("Invalid percent escape in Instant Action settings")
            };
            out.push((digit(hex[0])? << 4) | digit(hex[1])?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Invalid UTF-8 in Instant Action setting".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "sta64-preset-{name}-{}-{:?}.cfg",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    #[test]
    fn round_trip_uses_map_identity_and_all_choices() {
        let mut data = ScreenData::fake();
        let mut draft = SetupDraft::new(&data);
        draft.set_map(&data, 1);
        draft.seed = 42;
        draft.set_observing(true);
        draft.seats[0].control = SeatControl::Mcp;
        draft.seats[1].control = SeatControl::Easy;
        draft.seats[1].race = "fx".into();
        draft.seats[2].control = SeatControl::Hard;
        draft.seats[3].race = RANDOM_SIDE.into();
        draft.seats[2].team = 0;
        draft.speed = MatchSpeed::Fast;
        draft.options.starting_resources = StartingResources::Lots;
        draft.options.tech_level = 3;
        draft.options.build_time_percent = 135;
        draft.colour = Some(0);
        draft.fog = SetupFog::ShroudOnly;
        draft.random_placement = true;
        draft.preview_visible = false;
        draft.start_markers = SetupStartMarkers::None;
        let file = path("roundtrip");
        save_at(&file, &draft, &data).unwrap();
        data.maps.reverse();
        let loaded = load_at(&file, &data).unwrap();
        assert_eq!(loaded.map, 0);
        assert_eq!(loaded.seats, draft.seats);
        assert_eq!(loaded.seed, 42);
        assert_eq!(loaded.speed, MatchSpeed::Fast);
        assert_eq!(loaded.options, draft.options);
        assert!(loaded.observing);
        assert_eq!(loaded.colour, Some(0));
        assert_eq!(loaded.fog, SetupFog::ShroudOnly);
        assert!(loaded.random_placement);
        assert!(!loaded.preview_visible);
        assert_eq!(loaded.start_markers, SetupStartMarkers::None);
        std::fs::remove_file(file).unwrap();
    }


    #[test]
    fn original_sides_presets_follow_names_across_translations() {
        let file = path("original-sides");
        let home = ScreenData::with_original_sides("North");
        let away = ScreenData::with_original_sides("South");
        let mut draft = SetupDraft::new(&home);
        draft.seats[1].race = "klingon".into();
        save_at(&file, &draft, &home).unwrap();
        let loaded = load_at(&file, &away).unwrap();
        assert_eq!(loaded.seats, draft.seats);
        assert_eq!(away.race_label(&loaded.seats[1].race, None), "South");
        assert!(loaded.seats[0].race.is_empty());
        std::fs::remove_file(file).unwrap();
    }

    fn with_race() -> ScreenData {
        let mut data = ScreenData::fake();
        data.races = std::sync::Arc::new(sta_content::Races::from_defs(vec![sta_content::RaceDef {
            stem: "fx".into(),
            name: "fx".into(),
            display_key: None,
            slot: Some(0),
            interface: None,
            interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None,
            multiplayer_music: None,
            music_tracks: Vec::new(),
            standard_units: Vec::new(),
            minimal_units: Vec::new(), super_units: Vec::new(),
            stock: [0; 4],
            lots_stock: [0; 4],
            normal_crew: None,
            lots_crew: None,
        }]));
        data
    }

    #[test]
    fn assault_preset_preserves_a_locked_alias_without_offering_it_on_other_seats() {
        use std::sync::Arc;

        let mut data = with_race();
        data.content = Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap());
        let first = data.races.get("fx").unwrap().clone();
        let alias = sta_content::RaceDef { name: "archive".into(), stem: "archive".into(), ..first.clone() };
        data.races = Arc::new(sta_content::Races::from_defs(vec![first, alias]));
        let slot = data.maps[0].playable_starts()[1].slot;
        Arc::make_mut(&mut data.maps[0].def).objective = sta_content::MapObjective::Assault {
            duration: sta_core::Fixed::from_int(10),
            starts: vec![sta_content::AssaultStart { slot, team: None, race: Some("archive".into()) }],
        };
        let file = path("locked-alias");
        let mut draft = SetupDraft::new(&data);
        assert_eq!(draft.seats[1].race, "archive");
        save_at(&file, &draft, &data).unwrap();
        let mut loaded = load_at(&file, &data).unwrap();
        std::fs::remove_file(file).unwrap();
        let setup = loaded.to_setup(&data).unwrap();
        assert_eq!(setup.players[0].race, "fx");
        assert_eq!(setup.players[1].race, "archive");
        draft.seats[0].race = "archive".into();
        assert!(validate(&draft, &data).is_err());
        loaded.set_map(&data, 1);
        assert_eq!(loaded.seats[1].race, RANDOM_SIDE);
        assert!(loaded.to_setup(&data).is_some());
    }

    #[test]
    fn evolution_tech_level_in_presets_uses_the_six_menu_slots() {
        let mut data = with_race();
        data.content = std::sync::Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::FleetOps4).build().unwrap());
        let mut draft = SetupDraft::new(&data);
        let file = path("evolution-levels");
        draft.options.tech_level = 5;
        save_at(&file, &draft, &data).unwrap();
        let loaded = load_at(&file, &data).unwrap();
        assert_eq!(loaded.options.tech_level, 5);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("tech_level=5", "tech_level=6")).unwrap();
        assert!(load_at(&file, &data).unwrap_err().contains("tech level"));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn cost_and_computer_sliders_in_presets_respect_profile_and_step_and_default_old_files() {
        use sta_content::setup_sliders::Slider;
        let mut data = with_race();
        data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).build().unwrap());
        let file = path("setup-sliders");
        let mut draft = SetupDraft::new(&data);
        draft.options.ai_build_time_percent = 150;
        draft.options.ai_resource_cost_percent = 35;
        draft.options.unit_cost_percent = 250;
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let loaded = load_at(&file, &data).unwrap();
        assert_eq!((loaded.options.ai_build_time_percent, loaded.options.ai_resource_cost_percent, loaded.options.unit_cost_percent), (150, 35, 250));
        let key = "unit_cost_percent=250\n";
        assert!(text.contains(key) && text.contains("ai_build_time_percent=150\n") && text.contains("ai_resource_cost_percent=35\n"));
        for value in ["260", "600", "many"] {
            std::fs::write(&file, text.replace(key, &format!("unit_cost_percent={value}\n"))).unwrap();
            assert!(load_at(&file, &data).unwrap_err().contains("unit_cost_percent"), "{value}");
        }
        // A preset from before the sliders loads the defaults.
        let old: String = text.lines().filter(|l| !Slider::ALL.iter().any(|s| l.starts_with(s.key()))).map(|l| format!("{l}\n")).collect();
        std::fs::write(&file, &old).unwrap();
        let loaded = load_at(&file, &data).unwrap();
        assert_eq!((loaded.options.ai_build_time_percent, loaded.options.ai_resource_cost_percent, loaded.options.unit_cost_percent), (100, 100, 100));
        // Armada I has none of them: the saved values are ignored.
        std::fs::write(&file, &text).unwrap();
        data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let loaded = load_at(&file, &data).unwrap();
        assert_eq!((loaded.options.ai_build_time_percent, loaded.options.ai_resource_cost_percent, loaded.options.unit_cost_percent), (100, 100, 100));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn build_time_presets_respect_profile_and_step_and_default_old_files() {
        let mut data = with_race();
        let file = path("build-time");
        let mut draft = SetupDraft::new(&data);
        draft.options.build_time_percent = 295;
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let key = "build_time_percent=295\n";
        assert!(text.contains(key));
        assert_eq!(load_at(&file, &data).unwrap().options.build_time_percent, 295);
        for value in ["0", "101", "300", "many"] {
            std::fs::write(&file, text.replace(key, &format!("build_time_percent={value}\n"))).unwrap();
            assert!(load_at(&file, &data).unwrap_err().contains("build_time_percent"));
        }
        std::fs::write(&file, text.replace(key, "")).unwrap();
        assert_eq!(load_at(&file, &data).unwrap().options.build_time_percent, 100);
        std::fs::write(&file, &text).unwrap();
        for profile in [sta_content::Profile::Fo4, sta_content::Profile::Sta1Classic] {
            data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            if profile == sta_content::Profile::Fo4 {
                assert!(load_at(&file, &data).unwrap_err().contains("build_time_percent"));
            } else {
                assert_eq!(load_at(&file, &data).unwrap().options.build_time_percent, 100);
            }
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn old_presets_default_to_zero_and_invalid_levels_are_refused() {
        let data = ScreenData::fake();
        let file = path("levels");
        save_at(&file, &SetupDraft::new(&data), &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let old = text.replace("tech_level=0\n", "");
        std::fs::write(&file, &old).unwrap();
        assert_eq!(load_at(&file, &data).unwrap().options.tech_level, 0);
        for invalid in ["99", "-1", "bad"] {
            std::fs::write(&file, format!("{old}tech_level={invalid}\n")).unwrap();
            assert!(load_at(&file, &data).is_err());
        }
        std::fs::remove_file(file).unwrap();
    }

    /// The map depth is a preset key (`map_depth`): kept where the setup offers it, loaded as normal where it does not
    /// and for a preset made before the option; an invalid value is refused.
    #[test]
    fn a_preset_keeps_the_map_depth_where_it_is_offered_and_loads_normal_otherwise() {
        use sta_content::{MapDepth, Profile};
        let on = |profile| {
            let mut data = with_race();
            data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            data
        };
        let (a2, a1) = (on(Profile::Sta2Classic), on(Profile::Sta1Classic));
        let file = path("map-depth");
        let mut draft = SetupDraft::new(&a2);
        assert_eq!(draft.options.map_depth, MapDepth::Normal, "normal by default");
        for depth in MapDepth::ALL {
            draft.options.map_depth = depth;
            save_at(&file, &draft, &a2).unwrap();
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text.contains(&format!("map_depth={}\n", depth.key())));
            assert_eq!(load_at(&file, &a2).unwrap().options.map_depth, depth, "round trip");
            assert_eq!(load_at(&file, &a1).unwrap().options.map_depth, MapDepth::Normal, "ignored where it is not offered");
            let mut hidden = a2.clone();
            hidden.show_map_depth = false;
            assert_eq!(load_at(&file, &hidden).unwrap().options.map_depth, MapDepth::Normal, "ignored where the hook hides it");
            std::fs::write(&file, text.replace(&format!("map_depth={}\n", depth.key()), "")).unwrap();
            assert_eq!(load_at(&file, &a2).unwrap().options.map_depth, MapDepth::Normal, "no key: normal");
            std::fs::write(&file, text.replace(&format!("map_depth={}\n", depth.key()), "map_depth=bottomless\n")).unwrap();
            assert!(load_at(&file, &a2).unwrap_err().contains("map_depth"));
        }
    }

    /// `ferengi`, `auto_special_weapons` and the third level of `resources` follow the same rules as
    /// `allow_warp`: saved, on without a key, ignored where the profile lacks the options.
    #[test]
    fn the_match_switches_and_the_third_resource_level_are_preset_keys() {
        let of = |profile| {
            let mut data = ScreenData::fake();
            data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            data
        };
        let (data, other) = (of(sta_content::Profile::Fo4), of(sta_content::Profile::Native));
        let file = path("match-switches");
        let mut draft = SetupDraft::new(&data);
        draft.options.ferengi = false;
        draft.options.auto_special_weapons = false;
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let switches = |data: &ScreenData| load_at(&file, data).map(|draft| (draft.options.ferengi, draft.options.auto_special_weapons));
        assert_eq!(switches(&data), Ok((false, false)));
        assert_eq!(switches(&other), Ok((true, true)), "ignored where they are not offered");
        std::fs::write(&file, text.replace("ferengi=false\n", "").replace("auto_special_weapons=false\n", "")).unwrap();
        assert_eq!(switches(&data), Ok((true, true)), "a preset without the keys");
        std::fs::write(&file, text.replace("ferengi=false", "ferengi=maybe")).unwrap();
        assert!(switches(&data).unwrap_err().contains("ferengi"));
        draft.options.starting_resources = StartingResources::Unlimited;
        save_at(&file, &draft, &data).unwrap();
        assert_eq!(load_at(&file, &data).unwrap().options.starting_resources, StartingResources::Unlimited);
        assert!(load_at(&file, &other).unwrap_err().contains("resources"), "two levels only");
        std::fs::remove_file(file).unwrap();
    }

    /// The match option "warp allowed" is a preset key (`allow_warp`, #1102): saved and loaded like the other options,
    /// where the content offers it; a preset without the key (made before the option) loads it on; where it is not
    /// offered the saved value is ignored; an invalid value is refused; an unknown key is ignored, so an older build
    /// reads a newer preset.
    #[test]
    fn a_preset_keeps_warp_allowed_where_it_is_offered_and_loads_it_on_otherwise() {
        let offered = |on: bool| {
            let mut data = with_race();
            let db = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).build().unwrap();
            data.content = std::sync::Arc::new(if on { db } else { db.clone().with_rules(db.rules().clone().with_warp(Some(false))) });
            data
        };
        let (data, other) = (offered(true), offered(false));
        let file = path("warp-option");
        let mut draft = SetupDraft::new(&data);
        assert!(draft.options.allow_warp, "on by default");
        draft.options.allow_warp = false;
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("allow_warp=false\n"));
        assert!(!load_at(&file, &data).unwrap().options.allow_warp, "round trip with the option off");
        assert!(load_at(&file, &other).unwrap().options.allow_warp, "ignored where it is not offered");
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut hook = data.clone();
            hook.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            assert!(!load_at(&file, &hook).unwrap().options.allow_warp, "{profile:?}");
            hook.show_warp = false;
            assert!(load_at(&file, &hook).unwrap().options.allow_warp, "no hidden preset veto");
        }
        // a preset from before the option, and one with a key an older build does not know
        std::fs::write(&file, text.replace("allow_warp=false\n", "")).unwrap();
        assert!(load_at(&file, &data).unwrap().options.allow_warp, "no key: on");
        std::fs::write(&file, format!("{text}future_key=1\n")).unwrap();
        assert!(!load_at(&file, &data).unwrap().options.allow_warp, "unknown keys are ignored");
        // an invalid value is refused, also where the option is not offered
        std::fs::write(&file, text.replace("allow_warp=false", "allow_warp=maybe")).unwrap();
        assert!(load_at(&file, &data).unwrap_err().contains("allow_warp"));
        assert!(load_at(&file, &other).unwrap_err().contains("allow_warp"));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn armada_one_preset_preserves_custom_technology_and_rejects_partial_or_unavailable_rows() {
        let mut data = with_race();
        data.content = std::sync::Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let file = path("a1-start-options");
        let mut draft = SetupDraft::new(&data);
        let defaults = draft.options.clone();
        draft.options.tech_level = 2;
        let start = draft.options.armada_one_start.as_mut().unwrap();
        start.units = sta_content::StartingUnits::Super;
        start.stock.crew = 99999;
        start.stock.dilithium = 4000;
        start.stock.officers = 250;
        save_at(&file, &draft, &data).unwrap();
        assert_eq!(load_at(&file, &data).unwrap().options, draft.options);
        let text = std::fs::read_to_string(&file).unwrap();
        for invalid in ["a1_crew=-1\n", "", "a1_crew=40\n", "a1_crew=99999\na1_crew=5000\n"] {
            std::fs::write(&file, text.replace("a1_crew=99999\n", invalid)).unwrap();
            assert!(load_at(&file, &data).is_err());
        }
        let old = text.lines().filter(|line| !line.starts_with("a1_")).collect::<Vec<_>>().join("\n");
        std::fs::write(&file, old).unwrap();
        assert_eq!(load_at(&file, &data).unwrap().options.armada_one_start, defaults.armada_one_start);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn old_preset_defaults_directors_cut_off_and_invalid_value_is_rejected() {
        let mut data = ScreenData::fake();
        data.races = std::sync::Arc::new(sta_content::Races::from_defs(vec![sta_content::RaceDef {
            stem: "fx".into(),
            name: "fx".into(),
            display_key: None,
            slot: Some(0),
            interface: None,
            interface_sprites: None, interface_sprites_override_global: false,
            single_player_music: None,
            multiplayer_music: None,
            music_tracks: Vec::new(),
            standard_units: Vec::new(),
            minimal_units: Vec::new(), super_units: Vec::new(),
            stock: [0; 4],
            lots_stock: [0; 4],
            normal_crew: None,
            lots_crew: None,
        }]));
        let other_profile = data.clone();
        data.content = std::sync::Arc::new(sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta1Classic).build().unwrap());
        let file = path("directors-legacy");
        let mut draft = SetupDraft::new(&data);
        draft.options.directors_cut = true;
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(load_at(&file, &data).unwrap().options.directors_cut);
        assert!(!load_at(&file, &other_profile).unwrap().options.directors_cut);
        std::fs::write(&file, text.replace("directors_cut=true\n", "")).unwrap();
        assert!(!load_at(&file, &data).unwrap().options.directors_cut);
        std::fs::write(&file, text.replace("directors_cut=true", "directors_cut=maybe")).unwrap();
        assert!(load_at(&file, &data).unwrap_err().contains("directors_cut"));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn invalid_file_and_missing_content_do_not_return_partial_draft() {
        let data = ScreenData::fake();
        let file = path("invalid");
        let draft = SetupDraft::new(&data);
        save_at(&file, &draft, &data).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("seat.0.team=0", "seat.0.team=999")).unwrap();
        assert!(load_at(&file, &data).unwrap_err().contains("team"));
        std::fs::write(&file, text.replace("map=", "map=missing-")).unwrap();
        assert!(load_at(&file, &data).unwrap_err().contains("map"));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn invalid_draft_does_not_replace_last_saved_setup() {
        let data = ScreenData::fake();
        let file = path("preserve");
        let mut draft = SetupDraft::new(&data);
        save_at(&file, &draft, &data).unwrap();
        let before = std::fs::read(&file).unwrap();
        draft.seats[0].race = "missing-race".into();
        assert!(save_at(&file, &draft, &data).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), before);
        std::fs::remove_file(file).unwrap();
    }
}
