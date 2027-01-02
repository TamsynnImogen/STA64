//! The Roots Lua loader's entity, player and objectives fields, finder errors and colours
//! (`mmm_loader.dll`, static), through the public runtime.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_mission::api::MissionConfig;
use sta_mission::runtime::MissionRuntime;
use sta_sim::command::{CommandKind, Edit, WormholeEdit};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

struct Scene {
    rt: MissionRuntime,
    gates: [EntityId; 2],
    ship: EntityId,
}

fn scene(script: &str) -> Scene {
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4)
        .unit(UnitDef::new("gateway", "wormhole_obj"))
        .unit(UnitDef::new("shuttle", "craft")).build().unwrap());
    let setup = GameSetup {
        seed: 5,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: (0..2).map(|n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle }).collect(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let mut spawn = |odf: &str| sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let gates = [spawn("gateway"), spawn("gateway")];
    let ship = spawn("shuttle");
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("fields.lua", script, 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, gates, ship }
}

const HANDLES: &str = r#"
    local all = EntityFinder():find()
    A, B, SHIP = all[1], all[2], all[3]
"#;

fn edits(rt: &mut MissionRuntime) -> Vec<Edit> {
    rt.take_commands().into_iter().filter_map(|c| match c.kind { CommandKind::Edit(e) => Some(e), _ => None }).collect()
}

#[test]
fn wormhole_fields_become_the_engine_edits() {
    let mut s = scene(HANDLES);
    s.rt.eval::<()>(r#"
        A.link = B
        LINK = A.link == B
        A.link = SHIP; SHIP.link = A; A.link = 7
        B.expireOnClose = false
        local p = Player(1)
        p.useWormholes = false
        USE = p.useWormholes
        A2.EnableWormholeTravel(1, false)
    "#).unwrap();
    assert!(s.rt.errors().is_empty(), "{:?}", s.rt.errors());
    assert!(s.rt.eval::<bool>("return LINK and USE == false").unwrap());
    let [a, b] = s.gates;
    let edits = edits(&mut s.rt);
    // Only gates link; `expireOnClose = false` still arms the expiry; `useWormholes` is the same
    // switch as `EnableWormholeTravel`.
    assert_eq!(edits, [
        Edit::Wormhole(WormholeEdit::Link(a, b)),
        Edit::Wormhole(WormholeEdit::ExpireOnClose(b)),
        Edit::Wormhole(WormholeEdit::Travel(PlayerId(1), false)),
        Edit::Wormhole(WormholeEdit::Travel(PlayerId(1), false)),
    ]);
    let _ = s.ship;
}

#[test]
fn unknown_fields_are_stored_on_the_handle_and_never_raise() {
    let mut s = scene(HANDLES);
    s.rt.eval::<()>(r#"
        A.note = 'gate'; SHIP.deltaRoll = 0; SHIP.deltaYaw = 0.5
        local p = Player(0); p.custom = 42
        V0 = Objectives.visible
        Objectives.show = true
        local t = Timer('t', 1); t.owner = 'me'
        R = { A.note, SHIP.deltaRoll, SHIP.deltaYaw, p.custom, Objectives.show, Objectives.visible, t.owner }
        OTHER = EntityFinder():find()[1].note == nil
    "#).unwrap();
    assert!(s.rt.errors().is_empty(), "{:?}", s.rt.errors());
    assert!(s.rt.eval::<bool>("return R[1] == 'gate' and R[2] == 0 and R[3] == 0.5 and R[4] == 42 and R[5] == true and R[6] == V0 and R[7] == 'me'").unwrap());
    // Another handle of the same unit does not see it, and a name nobody wrote reads nil. (Compared in
    // the script: a global that holds nil reads as the permissive stub from outside.)
    assert!(s.rt.eval::<bool>("return OTHER == true").unwrap());
    let unset: (bool, bool, bool) = s
        .rt
        .eval("return SHIP.neverWritten == nil, Player(1).neverWritten == nil, Timer('u', 1).neverWritten == nil")
        .unwrap();
    assert_eq!(unset, (true, true, true));
    assert!(s.rt.unsupported().iter().any(|(n, _)| n == "stub field entity.neverWritten"), "still counted: {:?}", s.rt.unsupported());
    assert!(edits(&mut s.rt).is_empty());
    // On a ship the nebula spin weights are handle fields too, not counted (#2028 H1).
    let unsupported = s.rt.unsupported();
    assert!(!unsupported.iter().any(|(n, _)| n.contains(".delta")), "{unsupported:?}");
}

#[test]
fn a_raising_finder_filter_counts_as_passed() {
    let s = scene("");
    s.rt.eval::<()>(r#"
        local found = EntityFinder(function(e) error('filter boom') end):find(function(e) return e.odf == 'gateway.odf' end)
        N = #found
        ONE = EntityFinder(function(e) error('filter boom') end):findOne() ~= nil
    "#).unwrap();
    assert!(s.rt.errors().is_empty(), "{:?}", s.rt.errors());
    assert_eq!(s.rt.eval::<i64>("return N").unwrap(), 2);
    assert!(s.rt.eval::<bool>("return ONE").unwrap());
    assert!(s.rt.log().iter().any(|l| l.contains("filter boom")), "{:?}", s.rt.log());
}

#[test]
fn color_has_every_constructor_and_operator_without_clamping() {
    let s = scene(r#"
        local black, packed, wide = Color(), Color(0xFF8000), Color(2, -1, 0)
        BLACK = black.r == 0 and black.g == 0 and black.b == 0
        PACKED = { packed.r, packed.g, packed.b }
        HIGH = Color(0x1FF8000) == packed
        WIDE = wide.r == 2 and wide.g == -1
        local sum = Color(1, 0, 0) + Color(0, 1, 0)
        SUM = tostring(sum)
        local d = (Color(1, 0.5, 0) * 2) / 4 - Color(0.25, 0, 0)
        DIFF = tostring(d)
        MID = tostring(Color.lerp(Color(0, 0, 0), Color(1, 1, 1), 0.5))
        local c = Color(1, 0.5, 0); c.g = 0.25
        SET = tostring(c)
    "#);
    let rt = &s.rt;
    assert!(rt.eval::<bool>("return BLACK and HIGH and WIDE").unwrap());
    assert_eq!(rt.eval::<(f64, f64, f64)>("return PACKED[1], PACKED[2], PACKED[3]").unwrap(), (1.0, 128.0 / 255.0, 0.0));
    assert_eq!(rt.eval::<String>("return SUM").unwrap(), "1,1,0");
    assert_eq!(rt.eval::<String>("return DIFF").unwrap(), "0.25,0.25,0");
    assert_eq!(rt.eval::<String>("return MID").unwrap(), "0.5,0.5,0.5");
    assert_eq!(rt.eval::<String>("return SET").unwrap(), "1,0.25,0");
}

/// A system the class does not have is off, not disabled, until a script writes `active = true`, and that counts also
/// with `permanentDisable` set. One without hit points that the class does not mark as absent is on.
#[test]
fn a_system_the_class_does_not_have_reads_as_off() {
    let mut hulk = UnitDef::new("hulk", "craft");
    hulk.systems_absent = 1;
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(hulk).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let hulk = sim.spawn_def(db.key("hulk").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("absent.lua", "HULK = EntityFinder():find()[1]", 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    let read = |rt: &MissionRuntime, system: &str, call: &str| {
        let ask = |chunk: String| rt.eval::<bool>(&chunk).unwrap_or_else(|e| panic!("{chunk}: {e}"));
        [ask(format!("return HULK.systems.{system}.active")), ask(format!("return A2.{call}Active({})", hulk.0)), ask(format!("return A2.{call}Disabled({})", hulk.0))]
    };
    assert_eq!(read(&rt, "engines", "Engines"), [false, false, false], "absent");
    assert_eq!(read(&rt, "sensors", "Sensors"), [true, true, false], "without hit points only");
    rt.eval::<()>("HULK.systems.engines.active = true; HULK.systems.engines.permanentDisable = true").unwrap();
    let out = sim.step(&rt.take_commands());
    rt.think(&out.view, &out.events, &mut Vec::new());
    assert_eq!(read(&rt, "engines", "Engines"), [true, true, true], "switched on, with the flag");
}
