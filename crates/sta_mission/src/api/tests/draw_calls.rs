//! `entity.scale` and `player.color` (#2028 batch H1): script edits the simulation keeps, read back at
//! once and from the view. Invented values.

use super::*;

#[test]
fn an_entity_scale_reads_back_and_reaches_the_simulation() {
    let mut g = game(
        "local done = false
        MMM.register(function()
            if done then return end
            local e = EntityFinder():findOne('hero')
            local s = e.scale
            BEFORE = string.format('%g,%g,%g', s.x, s.y, s.z)
            e.scale = Vector(2, 0.5, -3)
            s = e.scale
            AFTER = string.format('%g,%g,%g', s.x, s.y, s.z)
            BAD = pcall(function() e.scale = 2 end)
            done = true
        end)",
    );
    g.run(2);
    let before: String = g.global("BEFORE");
    let after: String = g.global("AFTER");
    assert_eq!((before, after), ("1,1,1".into(), "2,0.5,-3".into()), "unscaled before a write (interim); a write reads back at once");
    assert!(!g.global::<bool>("BAD"));
    let s = [Fixed::from_int(2), Fixed::from_f64(0.5), Fixed::from_int(-3)];
    assert_eq!(g.view.appearance.script_scale(HERO), Some(s));
    let read: (f64, f64, f64) = g.rt.eval("local s = EntityFinder():findOne('hero').scale; return s.x, s.y, s.z").unwrap();
    assert_eq!(read, (2.0, 0.5, -3.0), "from the view");
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}

#[test]
fn a_dead_handle_reads_the_undefined_vector_and_its_scale_write_does_nothing() {
    let mut g = game(
        "local done = false
        MMM.register(function()
            if done then return end
            local e = EntityFinder():findOne('foe')
            HANDLE = e
            e:remove()
            done = true
        end)",
    );
    g.run(3);
    let read: (f64, f64, f64) = g.rt.eval("HANDLE.scale = Vector(4, 4, 4); local s = HANDLE.scale; return s.x, s.y, s.z").unwrap();
    assert_eq!(read, (0.0, 0.0, 0.0));
    assert!(!g.rt.take_commands().iter().any(|c| matches!(c.kind, CommandKind::Edit(Edit::EntityScale(..)))));
}

#[test]
fn a_seat_colour_reads_back_unclamped_and_reaches_the_simulation() {
    let mut g = game(
        "local done = false
        MMM.register(function()
            if done then return end
            local p = Player(1)
            local c = p.color
            BEFORE = string.format('%g,%g,%g', c.r, c.g, c.b)
            p.color = Color(0.25, 2, -1)
            c = Player(1).color
            AFTER = string.format('%g,%g,%g', c.r, c.g, c.b)
            BAD = pcall(function() p.color = 'red' end)
            done = true
        end)",
    );
    g.run(2);
    let before: String = g.global("BEFORE");
    let after: String = g.global("AFTER");
    assert_eq!((before, after), ("1,1,1".into(), "0.25,2,-1".into()), "white for a seat without a map colour");
    assert!(!g.global::<bool>("BAD"));
    let rgb = [Fixed::from_f64(0.25), Fixed::from_int(2), Fixed::from_int(-1)];
    assert_eq!(g.view.appearance.seat_colours, [(PlayerId(1), rgb)]);
    let read: (f64, f64, f64) = g.rt.eval("local c = Player(1).color; return c.r, c.g, c.b").unwrap();
    assert_eq!(read, (0.25, 2.0, -1.0), "from the view");
    assert!(g.rt.unsupported().is_empty(), "{:?}", g.rt.unsupported());
}
