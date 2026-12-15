//! Roots Lua loader values and fields on existing seams (#2028 batch R1): each follows MMM's
//! loader (`mmm_loader.dll`, read from its source and binary, static).

use super::*;
use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_sim::command::{AlertState, WormholeEdit};
use sta_sim::present::{Arg, Presentation};

fn edits(rt: &mut MissionRuntime) -> Vec<Edit> {
    rt.take_commands().into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(e) => Some(e),
        _ => None,
    }).collect()
}

#[test]
fn vector_follows_the_loader_shape() {
    let rt = MissionRuntime::from_source("missions/T.lua", "", 1);
    let props: (f64, f64, f64) = rt.eval("local v = Vector(3, 4, 12); return v.length, v.lengthSquared, v:dot(Vector(1, 2, 3))").unwrap();
    assert_eq!(props, (13.0, 169.0, 3.0 + 8.0 + 36.0));
    let div: (f64, f64, f64) = rt.eval("local v = Vector(2, 4, 8) / 2; return v.x, v.y, v.z").unwrap();
    assert_eq!(div, (1.0, 2.0, 4.0));
    // The loader's cross product keeps its x component `y*o.y - z*o.y`.
    let cross: (f64, f64, f64) = rt.eval("local c = Vector(1, 2, 3):cross(Vector(4, 5, 6)); return c.x, c.y, c.z").unwrap();
    assert_eq!(cross, (2.0 * 5.0 - 3.0 * 5.0, 3.0 * 4.0 - 1.0 * 6.0, 1.0 * 5.0 - 2.0 * 4.0));
    let unit: (f64, f64, f64) = rt.eval("local n = Vector(0, 0, 5):normalize(); return n.x, n.y, n.z").unwrap();
    assert_eq!(unit, (0.0, 0.0, 1.0));
    assert!(rt.eval::<bool>("local n = Vector():normalize(); return n.x ~= n.x and n.y ~= n.y and n.z ~= n.z").unwrap(), "NaN, no guard");
    let lerp: (f64, f64, f64) = rt.eval(
        "local a, b = Vector(0, 0, 0), Vector(10, 20, 30); return a:lerp(b, 0.5).y, a:lerp(b, -1).z, a:lerp(b, 7).x",
    ).unwrap();
    assert_eq!(lerp, (10.0, 0.0, 10.0));
    // `Vector * Matrix` transforms by the transposed matrix.
    let moved: (f64, f64, f64) = rt.eval(
        "local m = Matrix(); m:set(1, 4, 5); local p = Vector(1, 1, 1) * m; return p.x, p.y, p.z",
    ).unwrap();
    assert_eq!(moved, (6.0, 1.0, 1.0));
    for bad in ["return Vector(1, 2, 3) * Vector(1, 2, 3)", "return 2 * Vector(1, 2, 3)", "return 2 / Vector(1, 2, 3)", "return Vector(1, 2, 3) + 1"] {
        assert!(rt.eval::<()>(bad).is_err(), "{bad} raises in the loader");
    }
    assert!(rt.eval::<bool>("return Vector(1, 2, 3).distance == nil").unwrap(), "not a loader name");
}

#[test]
fn entity_hide_impulse_speed_and_alert_use_the_existing_edits() {
    let mut g = game(
        r#"
        local hero = EntityFinder():findOne('hero')
        hero.hide = true
        hero.impulseSpeed = 50
        hero.alert = Craft.AlertState.Yellow
        READ = { hero.hide, hero.impulseSpeed, hero.alert, hero.underAttack, EntityFinder():findOne('wing').alert }
        "#,
    );
    let read: (bool, f64, i64, bool, i64) = g.rt.eval("return table.unpack(READ)").unwrap();
    assert_eq!(read, (true, 50.0, 1, false, 0));
    assert_eq!(edits(&mut g.rt), [
        Edit::Hidden(HERO, true),
        Edit::MaxSpeed(HERO, Some(Fixed::from_int(50))),
        Edit::Alert(HERO, AlertState::Yellow),
    ]);
    // The edits above were taken, so the sim never saw them: after the tick the read is the sim's.
    g.run(2);
    assert!(!g.rt.eval::<bool>("return EntityFinder():findOne('hero').hide").unwrap(), "the sim's flag");
    g.rt.eval::<()>("EntityFinder():findOne('hero').hide = true").unwrap();
    g.run(2);
    assert!(g.rt.eval::<bool>("return EntityFinder():findOne('hero').hide").unwrap(), "kept by the sim after the tick");
    assert!(g.rt.eval::<()>("EntityFinder():findOne('hero').hide = 1").is_err());
    g.rt.eval::<()>("EntityFinder():findOne('hero').alert = 9").unwrap();
    assert!(g.rt.unsupported().iter().any(|(k, _)| k.contains("Craft.alert")), "{:?}", g.rt.unsupported());
}

#[test]
fn craft_fields_on_terrain_are_stored_on_the_handle() {
    // A planet is a craft (the engine builds its planet class on its craft class); terrain is not.
    let g = game("MOON = EntityFinder():findOne(function(e) return e.class.label == 'planet' end):isType(Entity.Type.Craft)");
    assert!(g.global::<bool>("MOON"));
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(UnitDef::new("rocks", "asteroidfield")).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    sim.spawn_def(db.key("rocks").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("missions/T.lua", "M = EntityFinder():findOne(); M.impulseSpeed = 5", 1, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(edits(&mut rt).is_empty());
    assert_eq!(rt.eval::<f64>("return M.impulseSpeed").unwrap(), 5.0);
    assert!(rt.eval::<bool>("return M.systems == nil").unwrap(), "no craft, no systems");
}

#[test]
fn shields_value_is_absolute() {
    let mut g = game("H = EntityFinder():findOne('hero'); FULL = H.shieldsValue; H.shieldsValue = 100");
    assert_eq!(g.rt.eval::<f64>("return FULL").unwrap(), 400.0);
    assert_eq!(edits(&mut g.rt), [Edit::ShieldPercent(HERO, Fixed::from_f64(0.25))]);
    assert_eq!(g.rt.eval::<f64>("return H.shieldsValue").unwrap(), 100.0);
}

/// A shuttle with a special-energy pool and two gates, on an Armada II database.
fn gates() -> (MissionRuntime, EntityId, EntityId) {
    let mut shuttle = UnitDef::new("shuttle", "craft");
    shuttle.special_energy_max = Fixed::from_int(80);
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic)
        .unit(UnitDef::new("gateway", "wormhole_obj")).unit(shuttle).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let gate = sim.spawn_def(db.key("gateway").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let ship = sim.spawn_def(db.key("shuttle").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    let cfg = MissionConfig { content: Some(db), view: Some((*sim.view()).clone()), ..MissionConfig::default() };
    (MissionRuntime::from_source_with("missions/T.lua", "", 3, cfg), gate, ship)
}

#[test]
fn special_energy_reads_raw_and_writes_a_fraction() {
    let (mut rt, _, ship) = gates();
    let read: (f64, f64) = rt.eval("S = EntityFinder():find({ odf = 'shuttle' })[1]; return S.specialEnergy, S.specialEnergyValue").unwrap();
    assert_eq!(read, (80.0, 80.0 * 80.0), "the loader's value getter multiplies by the maximum");
    rt.eval::<()>("S.specialEnergy = 0.25").unwrap();
    assert_eq!(edits(&mut rt), [Edit::SetEnergy(ship, Fixed::from_int(20))]);
    assert_eq!(rt.eval::<f64>("return S.specialEnergy").unwrap(), 20.0);
}

#[test]
fn wormhole_owner_delete_on_transport_and_status() {
    let (mut rt, gate, _) = gates();
    let read: (bool, bool, i64, i64) = rt.eval(
        "W = EntityFinder():find({ odf = 'gateway' })[1]; return W.owner == nil, W.deleteOnTransport, W.status, Wormhole.State.Opening",
    ).unwrap();
    assert!(read.0, "no gate team yet, not the unit owner");
    // No crossing has animated the gate yet: it is in its first state, Closed.
    assert_eq!((read.1, read.2, read.3), (false, 0, 3));
    rt.eval::<()>("W.owner = Player(1); W.deleteOnTransport = true").unwrap();
    assert_eq!(edits(&mut rt), [
        Edit::Wormhole(WormholeEdit::Team(gate, Some(PlayerId(1)))),
        Edit::Wormhole(WormholeEdit::DeleteOnTransport(gate, true)),
    ]);
    assert_eq!(rt.eval::<(i64, bool)>("return W.owner.number, W.deleteOnTransport").unwrap(), (1, true));
    // The unit's own owner stays for any other entity.
    assert_eq!(rt.eval::<i64>("return EntityFinder():find({ odf = 'shuttle' })[1].owner.number").unwrap(), 0);
}

#[test]
fn player_resource_aliases_and_amount_traded() {
    let mut view = WorldView::default();
    view.attrs.latinum_traded = vec![(PlayerId(0), PlayerId(1), Fixed::from_int(30)), (PlayerId(1), PlayerId(0), Fixed::from_int(7))];
    let cfg = MissionConfig { view: Some(view), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    let traded: (f64, f64, f64, f64) = rt.eval(
        "local p, o = Player(0), Player(1); local L = Container.Type.Tritanium; \
         return p:getAmountTraded(L, Player.TradeDirection.To, o), p:getAmountTraded(L, Player.TradeDirection.From, o), \
         p:getAmountTraded(L, Player.TradeDirection.From, p), p:getAmountTraded(Container.Type.Biomatter, Player.TradeDirection.To, o)",
    ).unwrap();
    // `From` reads the row the engine fills at the sender's own index only: this seat's own
    // deliveries when asked about itself, nothing for another seat.
    assert_eq!(traded, (30.0, 0.0, 30.0, 0.0));
    assert!(rt.eval::<()>("return Player(0):getAmountTraded(3, 0, nil)").is_err());
    rt.eval::<()>("local r = Player(0).resources; r.supply = 5; r.tritanium = 6; r.collectiveConnections = 7").unwrap();
    assert_eq!(edits(&mut rt), [
        Edit::Cargo(PlayerId(0), 3, Fixed::from_int(5)),
        Edit::Cargo(PlayerId(0), 1, Fixed::from_int(6)),
        Edit::Cargo(PlayerId(0), 2, Fixed::from_int(7)),
    ]);
    assert!(rt.eval::<bool>("return Player(0).resources.officers == nil").unwrap());
}

#[test]
fn race_fields_read_the_race_odf() {
    let row = sta_content::RaceScriptValues {
        name: "fx".into(),
        number: 3,
        display_key: Some("MADE_UP_KEY".into()),
        slot: Some(2),
        boarding_strength: Fixed::from_f64(1.5),
        repair_strength: None,
    };
    // A second race whose ODF gives no setup slot.
    let other = sta_content::RaceScriptValues { name: "fy".into(), number: 0, display_key: None, slot: None, boarding_strength: Fixed::ONE, repair_strength: None };
    let db = Arc::new(sta_content::fake::db().with_race_script_values(vec![other, row]));
    let cfg = MissionConfig { content: Some(db), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
    let read: (f64, String, f64, i64) = rt.eval(
        "local r = Race.find('fx'); return r.boardingStrength, r.displayName, r.repairStrength, r.instantActionSlot",
    ).unwrap();
    // No `repairStrength` in the race ODF: the engine's default of one.
    assert_eq!(read, (1.5, "MADE_UP_KEY".into(), 1.0, 2));
    assert_eq!(rt.eval::<i64>("return Race.find('fx').number").unwrap(), 3);
    assert_eq!(rt.eval::<i64>("return Race.find(0).instantActionSlot").unwrap(), -1, "no slot in the race ODF");
    // `Race.find(number)` takes the number `number` gives.
    let round: (String, String, bool) = rt.eval("return Race.find(Race.find('fx').number).name, Race.find(0).name, Race.find(7) == nil").unwrap();
    assert_eq!(round, ("fx".into(), "fy".into(), true));
}

#[test]
fn update_time_spaces_the_update_passes() {
    let mut g = game("N = 0; Game.updateTime = 0.5; T = Game.updateTime; MMM.register(function() N = N + 1 end)");
    g.run(60);
    assert_eq!(g.global::<f64>("T"), 0.5);
    assert_eq!(g.global::<i64>("N"), 3, "at 0.5, 1.0 and 1.5 seconds");
    assert!(g.rt.eval::<()>("Game.updateTime = 'x'").is_err());
}

#[test]
fn ui_camera_debug_and_text_input_extras() {
    let mut rt = MissionRuntime::from_source("missions/T.lua", "", 1);
    let (line, x, y, z): (String, f64, f64, f64) = rt.eval(
        "local p = Camera:project(Vector(100, 0, 100)); return Debug.commandLine, p.x, p.y, p.z",
    ).unwrap();
    assert_eq!((line.as_str(), x, y, z), ("", 0.0, 0.0, 0.0), "deterministic: the answer without a camera");
    rt.eval::<()>("Camera:zoom(2); UI:showTradesTo(Player(1)); UI:showTradesTo(Player(0))").unwrap();
    assert_eq!(edits(&mut rt), [
        Edit::Present(Presentation::Call { name: "A2.SetCameraZoom".into(), args: vec![Arg::Num(Fixed::from_int(2))] }),
        Edit::ShowTradesTo(Some(PlayerId(1))),
        Edit::ShowTradesTo(None),
    ]);
    assert!(rt.eval::<()>("UI:showTradesTo(nil)").is_err());
    let hook: (String, String, String) = rt.eval(
        "TextInput:hook('cheat', {}, function() end, 'arg'); local h = TextInput.hooks.cheat; return h.id, h.argument, h.pattern",
    ).unwrap();
    assert_eq!(hook, ("cheat".into(), "arg".into(), String::new()));
}
