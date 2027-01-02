//! What the per-game questions of the command grid answer, written out for all six games: the special-weapon
//! buttons, the transport command and the formations. Invented content.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_sim::view::UnitFlags;
use sta_sim::{EntityId, Fixed, PlayerId, UnitView, Vec3, WorldView};

use super::specials::tests::mixed_feed_with;
use super::{SpecialPress, in_transport_range, one, palette_specials, rail_transport, shared, special_givers, special_press_orders, transport_can_aim, transporters};
use crate::ui::hud::model::{Act, HudFeed, Page, grid, special_press};

/// The six games, in the order of the tables below.
const GAMES: [Profile; 6] = [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// `row` is what `answer` says for each of [`GAMES`].
fn row(name: &str, answer: impl Fn(Profile) -> String, row: [&str; 6]) {
    assert_eq!(GAMES.map(answer), row, "{name}");
}

fn ids(ids: &[EntityId]) -> String {
    ids.iter().map(|id| id.0.to_string()).collect::<Vec<_>>().join(" ")
}

/// One own ship per entry, each with the named specials (name, ordnance, `buttonSlot`).
type Ships<'a> = &'a [&'a [(&'a str, Option<&'a str>, i64)]];

/// The keys of the special buttons of `ships`.
fn keys(ships: Ships<'_>) -> impl Fn(Profile) -> String {
    move |game| palette_specials(&mixed_feed_with(game, ships, &|_| {}, &|_| {})).iter().map(|s| s.key.to_string()).collect::<Vec<_>>().join(" ")
}

#[test]
fn every_table_covers_every_game() {
    assert!(Profile::ALL.iter().all(|game| GAMES.contains(game)) && Profile::ALL.len() == GAMES.len());
}

#[test]
fn special_buttons_per_game() {
    row("one ship, places 2 and 2", keys(&[&[("a", Some("a_shot"), 2), ("b", Some("b_shot"), 2)]]), ["0 1", "0 1", "2 6", "2 6", "2 6", "2 9"]);
    row("one ship, place 8", keys(&[&[("a", Some("a_shot"), 8)]]), ["0", "0", "6", "6", "6", "8"]);
    row("one ship, place 0", keys(&[&[("a", Some("a_shot"), 0)]]), ["0", "0", "", "", "", ""]);
    row("two ships, both place 2", keys(&[&[("a", Some("a_shot"), 2)], &[("b", Some("b_shot"), 2)]]), ["0", "0", "2 11", "2 54", "2 54", "2 54"]);
    row("two ships, one mode at two places", keys(&[&[("a", Some("shot"), 2)], &[("b", Some("shot"), 4)]]), ["0", "0", "2", "2 4", "2 4", "2 4"]);
}

#[test]
fn whom_a_special_press_orders_per_game() {
    // Two ships with the same weapon; the second has it on.
    let feed = |game| {
        let mut feed = mixed_feed_with(game, &[&[("a", None, 2)], &[("a", None, 2)]], &|_| {}, &|_| {});
        Arc::make_mut(&mut feed.view).a1_specials.active = vec![(EntityId(2), 0)];
        feed
    };
    let givers = |press| move |game| {
        let feed = feed(game);
        let units: Vec<EntityId> = special_givers(&feed, &palette_specials(&feed)[0], press).into_iter().map(|(id, _)| id).collect();
        ids(&units)
    };
    row("plain", givers(SpecialPress::Plain), ["1 2", "1 2", "2", "2", "2", "2"]);
    row("with Shift", givers(SpecialPress::SwitchOn), ["1 2", "1 2", "1", "1", "1", "1"]);
    row("aimed", givers(SpecialPress::Aimed), ["1 2", "1 2", "1 2", "1 2", "1 2", "1 2"]);
    // The orders of a plain press: the second one, in the Armada II family, only counts as a command.
    row("orders", |game| {
        let feed = feed(game);
        special_press_orders(&feed, &palette_specials(&feed)[0], SpecialPress::Plain).iter().map(|(_, units)| ids(units)).collect::<Vec<_>>().join(", ")
    }, ["1 2", "1 2", "2, 1", "2, 1", "2, 1", "2, 1"]);
    row("orders of a ship whose weapon recharges", |game| {
        let mut feed = mixed_feed_with(game, &[&[("a", None, 2)]], &|_| {}, &|_| {});
        let key = palette_specials(&feed)[0].key;
        Arc::make_mut(&mut feed.view).a1_specials.cooling = vec![(EntityId(1), 0)];
        special_press(&feed, key, SpecialPress::Plain).iter().map(|(_, units)| ids(units)).collect::<Vec<_>>().join(", ")
    }, ["", "", "1", "1", "1", "1"]);
    // Three ships with a cloak: the first cloaks, the second is cloaked, the third comes out of its cloak.
    row("a cloak button", |game| {
        use sta_sim::view::{CloakPhase, CloakRow};
        let cloak = |w: &mut sta_content::WeaponDef| { w.class = sta_content::ClassLabel::new("cloakingdevice"); w.a2_special = None; };
        let mut feed = mixed_feed_with(game, &[[("a", None, 2)].as_slice(); 3], &cloak, &|_| {});
        Arc::make_mut(&mut feed.view).cloak_rows = [(1, CloakPhase::Engaging), (2, CloakPhase::Cloaked), (3, CloakPhase::Disengaging)]
            .map(|(id, phase)| CloakRow { id: EntityId(id), phase, left: 5, total: 10 }).to_vec();
        [SpecialPress::Plain, SpecialPress::SwitchOn].map(|press| {
            let units: Vec<EntityId> = special_givers(&feed, &palette_specials(&feed)[0], press).into_iter().map(|(id, _)| id).collect();
            ids(&units)
        }).join(", ")
    }, ["1 2 3, 1 2 3", "1 2 3, 1 2 3", "1 2, 3", "1 2, 3", "1 2, 3", "1 2, 3"]);
}

/// Own ships 1 (crew 40 of 50) and 2 (6 of 50, too few to beam any away), 3 (40 of 50, its definition an original
/// file without a `transporter` flag); enemy ships 4, far away, and 5, close.
fn transport_feed(game: Profile, selected: &[u32]) -> HudFeed {
    let fake = sta_content::fake::db();
    let mut original = UnitDef::new("tx_original", "craft");
    original.raw = Arc::new(sta_odf::resolve("tx_original", &mut |_| Some("classLabel = \"craft\"\n".to_owned())).unwrap());
    let mut build = ContentDb::builder().profile(game).features(game.features()).unit(original);
    for weapon in fake.weapons() { build = build.weapon(weapon.clone()); }
    for unit in fake.units() { build = build.unit(unit.clone()); }
    let db = Arc::new(build.build().unwrap());
    let make = |id: u32, odf: &str, owner: u8, x: f32, crew: i32| UnitView {
        id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(owner),
        pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4],
        crew: Some([Fixed::from_int(crew), Fixed::from_int(50)]), energy: None, autonomy: None,
        flags: UnitFlags::SELECTABLE, progress: None,
    };
    let units = vec![
        make(1, "fx_cruiser", 1, 0.0, 40), make(2, "fx_cruiser", 1, 10.0, 6), make(3, "tx_original", 1, 20.0, 40),
        make(4, "fx_cruiser", 2, 5000.0, 40), make(5, "fx_cruiser", 2, 30.0, 40),
    ];
    HudFeed {
        view: Arc::new(WorldView { units, ..Default::default() }),
        player: PlayerId(1), selected: selected.iter().copied().map(EntityId).collect(), content: Some(db), ..Default::default()
    }
}

#[test]
fn the_transport_command_per_game() {
    let own = [1, 2, 3].map(EntityId);
    row("may transport now", |game| ids(&transporters(&transport_feed(game, &[]), &own, false)), ["", "1 3", "1", "1", "1", "1"]);
    row("the button of the undermanned ship aims", |game| {
        let feed = transport_feed(game, &[2]);
        transport_can_aim(&feed, &shared(&feed)).to_string()
    }, ["false", "true", "false", "false", "false", "false"]);
    row("the palette offers it to an original file without the flag", |game| {
        let feed = transport_feed(game, &[3]);
        one(feed.content.as_deref().unwrap(), &feed.view, feed.view.unit(EntityId(3)).unwrap()).transport_family.to_string()
    }, ["false", "true", "false", "false", "false", "false"]);
    let near = |target| move |game| ids(&in_transport_range(&transport_feed(game, &[]), vec![EntityId(1), EntityId(2)], EntityId(target)));
    row("carriers for a far target", near(4), ["1 2", "", "1 2", "1 2", "1 2", "1 2"]);
    row("carriers for a close target", near(5), ["1 2"; 6]);
    row("lit, and whom a press stops, while 1 and 2 transport", |game| {
        let mut feed = transport_feed(game, &[1, 2]);
        Arc::make_mut(&mut feed.view).transport_rows = [1, 2].map(|id| (EntityId(id), EntityId(5))).to_vec();
        let rail = rail_transport(&feed);
        format!("{} {}", rail.lit, ids(&rail.stop))
    }, ["false ", "true 1 2", "false ", "false ", "false ", "false "]);
}

#[test]
fn the_formations_per_game() {
    row("the grid opens a formations page", |game| {
        grid(&transport_feed(game, &[1]), Page::Top).iter().any(|b| b.act == Act::OpenFormations).to_string()
    }, ["true", "false", "true", "true", "true", "true"]);
    row("buttons on the page without formations in the content", |game| grid(&transport_feed(game, &[1]), Page::Formations).len().to_string(), ["4", "1", "4", "4", "4", "4"]);
}
