//! The nanite panel drift's rules, on invented panels and keys.
use super::*;

const SCREEN: IVec2 = IVec2::new(1000, 800);

fn params(speed: i32) -> Params {
    Params { speed, min_time: 1.0, max_time: 4.0, return_time: 1.5 }
}

fn px(left: i32, top: i32, w: i32, h: i32) -> Px {
    Px { left, top, right: left + w, bottom: top + h }
}

#[test]
fn start_draws_whole_speeds_with_the_upward_vertical_quirk() {
    let speed = 10;
    let homes: Vec<Px> = (0..8).map(|i| px(i * 120, 300, 100, 50)).collect();
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for seed in 0..64 {
        let drift = Drift::start(params(speed), &homes, ClientRng::new(seed));
        for p in &drift.panels {
            xs.push(p.velocity.x);
            ys.push(p.velocity.y);
            assert!((1.0..4.0).contains(&p.timer), "{}", p.timer);
            assert_eq!(p.at, p.home);
        }
    }
    // Horizontal: 0..=speed minus half the speed; vertical at the start: minus the whole speed.
    assert!(xs.iter().all(|x| (-5.0..=5.0).contains(x) && x.fract() == 0.0));
    assert!(ys.iter().all(|y| (-10.0..=0.0).contains(y) && y.fract() == 0.0));
    assert!(xs.contains(&-5.0) && xs.contains(&5.0) && xs.contains(&0.0));
    assert!(ys.contains(&-10.0) && ys.contains(&0.0));
}

#[test]
fn later_draws_are_symmetric_and_last_whole_seconds() {
    let mut drift = Drift::start(params(10), &[px(400, 300, 50, 50)], ClientRng::new(7));
    let mut ups_and_downs = (false, false);
    for _ in 0..400 {
        drift.panels[0].timer = -0.01;
        drift.panels[0].at = drift.panels[0].home;
        drift.step(1.0 / 30.0, 100.0, SCREEN);
        let p = &drift.panels[0];
        // minTime plus 0, 1 or 2 whole seconds (the span to maxTime is 3).
        assert!([1.0, 2.0, 3.0].contains(&p.timer), "{}", p.timer);
        assert!((-5.0..=5.0).contains(&p.velocity.y), "{:?}", p.velocity);
        ups_and_downs.0 |= p.velocity.y < 0.0;
        ups_and_downs.1 |= p.velocity.y > 0.0;
    }
    assert_eq!(ups_and_downs, (true, true));
}

#[test]
fn a_step_moves_by_the_speed_cut_to_whole_pixels_whatever_its_length() {
    let mut drift = Drift::start(params(4), &[px(400, 300, 50, 50)], ClientRng::new(1));
    drift.panels[0].velocity = Vec2::new(1.5, -1.9);
    drift.panels[0].timer = 10.0;
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].offset(), IVec2::new(1, -1));
    drift.step(1.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].offset(), IVec2::new(2, -2));
}

#[test]
fn an_odd_speed_leaves_half_the_draws_standing_still() {
    // Speed 3: draws -1.5, -0.5, 0.5, 1.5 cut to -1, 0, 0, 1: half the panels stand still on an axis.
    let homes: Vec<Px> = (0..8).map(|i| px(i * 120, 300, 100, 50)).collect();
    let still = (0..64)
        .flat_map(|seed| Drift::start(params(3), &homes, ClientRng::new(seed)).panels)
        .filter(|p| p.velocity.x as i32 == 0)
        .count();
    assert!(still > 64 * 8 / 3, "{still}");
}

#[test]
fn panels_bounce_off_the_window_edges() {
    let mut drift = Drift::start(params(10), &[px(2, 300, 100, 50), px(500, 745, 100, 50)], ClientRng::new(3));
    for p in &mut drift.panels {
        p.timer = 10.0;
    }
    drift.panels[0].velocity = Vec2::new(-5.0, 0.0);
    drift.panels[1].velocity = Vec2::new(0.0, 5.0);
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    let (left, bottom) = (&drift.panels[0], &drift.panels[1]);
    assert_eq!((left.at.left, left.velocity.x), (0, 5.0));
    assert_eq!((bottom.at.bottom, bottom.velocity.y), (SCREEN.y, -5.0));
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].at.left, 5);
    assert_eq!(drift.panels[1].at.bottom, SCREEN.y - 5);
}

#[test]
fn a_panel_running_into_another_undoes_the_step_and_reverses() {
    // Head-on along x: the x speed reverses.
    let mut drift = Drift::start(params(10), &[px(100, 100, 50, 50), px(153, 100, 50, 50)], ClientRng::new(5));
    for p in &mut drift.panels {
        p.timer = 10.0;
        p.velocity = Vec2::ZERO;
    }
    drift.panels[0].velocity = Vec2::new(4.0, 0.0);
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].at, drift.panels[0].home);
    assert_eq!(drift.panels[0].velocity, Vec2::new(-4.0, 0.0));

    // Diagonal, entering through the top edge of the other: the y speed reverses.
    let mut drift = Drift::start(params(10), &[px(100, 100, 50, 50), px(120, 152, 50, 50)], ClientRng::new(5));
    for p in &mut drift.panels {
        p.timer = 10.0;
        p.velocity = Vec2::ZERO;
    }
    drift.panels[0].velocity = Vec2::new(3.0, 3.0);
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].at, drift.panels[0].home);
    assert_eq!(drift.panels[0].velocity, Vec2::new(3.0, -3.0));

    // Corner to corner, equally deep on both axes: both reverse.
    let mut drift = Drift::start(params(10), &[px(100, 100, 50, 50), px(152, 152, 50, 50)], ClientRng::new(5));
    for p in &mut drift.panels {
        p.timer = 10.0;
        p.velocity = Vec2::ZERO;
    }
    drift.panels[0].velocity = Vec2::new(3.0, 3.0);
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].velocity, Vec2::new(-3.0, -3.0));
}

#[test]
fn panels_glide_home_over_the_last_seconds() {
    let mut drift = Drift::start(params(10), &[px(400, 300, 50, 50)], ClientRng::new(9));
    drift.panels[0].at = px(460, 270, 50, 50);
    let dt = 1.0 / 30.0;
    // Under 1.5 s before the end (the return time): no drift, a straight glide home.
    let mut remaining = 1.5 - dt;
    let mut halfway = None;
    while remaining > 0.0 {
        drift.step(dt, remaining, SCREEN);
        remaining -= dt;
        if halfway.is_none() && remaining <= 0.75 {
            halfway = Some(drift.panels[0].offset());
        }
    }
    let halfway = halfway.unwrap();
    assert!((28..=32).contains(&halfway.x) && (-16..=-14).contains(&halfway.y), "{halfway:?}");
    assert!(drift.panels[0].offset().abs().max_element() <= 1, "{:?}", drift.panels[0].offset());
}

#[test]
fn drift_keys_become_step_units_and_default_like_the_class() {
    let p = Params::from(NaniteDrift::default());
    assert_eq!(p, Params { speed: 2, min_time: 2.0, max_time: 5.0, return_time: 2.0 });
}

#[test]
fn the_panels_are_the_cfgs_visible_movable_panels_and_the_palette() {
    let (cfg, _) = sta_content::GuiCfg::parse(
        "invented.cfg",
        "minimapPanelArea = 0 800 400 400\nresourcePanelArea = 500 0 600 40\nhiddenPanelArea = 10 10 0 0\n\
         infoPanelArea = 1000 900 600 300\npaletteSingleButtonArea = 0 0 40 40\npopupPaletteXA = 420\npopupPaletteYA = 900\n\
         staticPaletteWidthA = 2\nstaticPaletteHeightA = 2\n",
    );
    let layout = StockLayout::new(&cfg.layout((1600, 1200)), Vec2::new(1600.0, 1200.0));
    let homes = panel_homes(&layout, &HudFeed::default());
    assert!(homes.contains(&R::new(0.0, 800.0, 400.0, 400.0)), "{homes:?}");
    assert!(homes.contains(&R::new(500.0, 0.0, 600.0, 40.0)), "{homes:?}");
    assert!(homes.contains(&R::new(1000.0, 900.0, 600.0, 300.0)), "{homes:?}");
    assert!(homes.iter().any(|h| h.x == 420.0 && h.w == 80.0 && h.h == 80.0), "{homes:?}");
    assert_eq!(homes.len(), 4, "{homes:?}");
    // A node inside a panel belongs to it; one straddling two belongs to none.
    assert_eq!(home_of(&homes, R::new(10.0, 810.0, 100.0, 100.0)), homes.iter().position(|h| h.y == 800.0));
    assert_eq!(home_of(&homes, R::new(300.0, 700.0, 300.0, 300.0)), None);
}

#[test]
fn windows_the_original_does_not_move_stay_out_of_the_drift() {
    // Every movable panel and windows that stay, each on its own patch of the canvas.
    let movable = ["cinematic", "minimap", "info", "button", "resource", "replay"];
    let fixed = ["comm", "objectives", "pauseGame", "dropPlayer", "invented"];
    let mut text = String::new();
    for (i, name) in movable.iter().chain(&fixed).enumerate() {
        text.push_str(&format!("{name}PanelArea = {} 0 100 100\n", i * 110));
    }
    let (cfg, _) = sta_content::GuiCfg::parse("invented.cfg", &text);
    let layout = StockLayout::new(&cfg.layout((1600, 1200)), Vec2::new(1600.0, 1200.0));
    let homes = panel_homes(&layout, &HudFeed::default());
    assert_eq!(homes.len(), movable.len(), "{homes:?}");
    for (i, name) in movable.iter().enumerate() {
        assert!(homes.contains(&R::new(i as f32 * 110.0, 0.0, 100.0, 100.0)), "{name} is movable: {homes:?}");
    }
    // A node of a window that stays finds no home, so it gets no offset and no pointer shift.
    let comm = R::new(movable.len() as f32 * 110.0, 0.0, 100.0, 100.0);
    assert_eq!(home_of(&homes, comm), None);
}

#[test]
fn only_the_hit_players_client_scrambles_and_not_on_the_armada_i_hud() {
    use sta_sim::specials::ScrambleView;
    let mut feed = HudFeed { player: sta_core::PlayerId(1), ..HudFeed::default() };
    let mut view = (*feed.view).clone();
    let weapon = sta_core::ContentKey(3);
    view.a1_specials.scrambled.push(ScrambleView { player: sta_core::PlayerId(2), until: 90, weapon });
    feed.view = std::sync::Arc::new(view.clone());
    assert_eq!(local_scramble(&feed, false), None);
    view.a1_specials.scrambled.push(ScrambleView { player: sta_core::PlayerId(1), until: 60, weapon });
    feed.view = std::sync::Arc::new(view);
    assert_eq!(local_scramble(&feed, false), Some((60, weapon)));
    assert_eq!(local_scramble(&feed, true), None);
}

#[test]
fn the_overlap_axis_compares_whole_number_quotients() {
    // Depths 5 and 3 over steps 6 and 4: quotients 0 and 0 as whole numbers, so both axes reverse
    // (as fractions, 0.83 and 0.75, only y would).
    let mut drift = Drift::start(params(12), &[px(100, 100, 50, 50), px(151, 151, 50, 50)], ClientRng::new(5));
    for p in &mut drift.panels {
        p.timer = 10.0;
        p.velocity = Vec2::ZERO;
    }
    drift.panels[0].velocity = Vec2::new(6.0, 4.0);
    drift.step(1.0 / 30.0, 100.0, SCREEN);
    assert_eq!(drift.panels[0].velocity, Vec2::new(-6.0, -4.0));
    assert_eq!(drift.panels[0].at, drift.panels[0].home);
}

#[test]
fn pointer_rectangles_shift_once_whether_or_not_the_hud_rebuilt_them() {
    let homes = [R::new(0.0, 0.0, 100.0, 100.0)];
    let offsets = [Vec2::new(7.0, -3.0)];
    let built = vec![R::new(10.0, 10.0, 20.0, 20.0), R::new(300.0, 300.0, 10.0, 10.0)];
    let shifted = vec![R::new(17.0, 7.0, 20.0, 20.0), R::new(300.0, 300.0, 10.0, 10.0)];
    let mut memo = SolidMemo::default();
    let mut solid = built.clone();
    memo.shift(&mut solid, &homes, &offsets);
    assert_eq!(solid, shifted);
    // A frame in which the HUD did not rebuild them: still one shift.
    memo.shift(&mut solid, &homes, &offsets);
    assert_eq!(solid, shifted);
    // Rebuilt: shifted from the new rectangles.
    solid.clone_from(&built);
    memo.shift(&mut solid, &homes, &offsets);
    assert_eq!(solid, shifted);
    memo.restore(&mut solid);
    assert_eq!(solid, built);
}
