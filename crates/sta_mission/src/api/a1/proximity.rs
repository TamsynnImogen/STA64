//! Armada I proximity searches: the `...Near...` counts and the nearest searches (#1485).
//!
//! Rules (read from the Armada I executable, static; not measured):
//! - **Guard.** Each call first looks its centre object up and answers its constant for a handle
//!   naming nothing live (0, a removed or a dying object): `0` objects counted, handle `0` found.
//!   `GetNearestObjectNearMe` tests presence only (a dying object still searches round itself).
//! - **Candidates** are the live (not dying) objects of the world, filtered by:
//!   the team argument, a *real* team (-1 any); the ODF name (nil or empty any, case ignored);
//!   and the radius: a radius of 0 or more keeps objects whose ground-plane (x, z) distance is
//!   within it, a negative radius keeps every distance. A derelict craft or station is left out of
//!   the counts and the nearest-object searches.
//! - The `...Near...` counts **count the centre object** when it matches; the nearest-object
//!   searches leave out the object they search round.
//! - `CountUnitsNearPoint(path, r, team, odf, n)`: round point `n` of the path; no point `n`, or no
//!   such path, counts 0.
//! - "Seen by a team" is the team's own scan (its units, its sensors, borrowed line-of-sight): a
//!   confirmed ally's sight does not count, as in Armada II.
//! - `CountVisibleUnitsNearObject(h, r, team, perceived, odf)`: only objects the centre's team sees;
//!   with `perceived` set and a team given, the object's perceived team must be that team too.
//! - `GetNearestObjectNearMe(h, r, team, odf, seen_by, perceived)` and
//!   `GetNearestObjectNearPosition(p, r, team, odf, seen_by, perceived, _)`: `seen_by` a team that
//!   must see the object (-1 none), `perceived` as above; the nearest by ground-plane distance, a
//!   tie going to the later object.
//! - `GetNearestStarbase(h, team)`: the nearest live starbase of the real team (-1 any) by 3D
//!   distance, the centre object included.
//! - `GetNearestEnemy(h, r)`: craft and stations inside the square of half-side `r` round the object
//!   (not a circle), live, not itself, seen by its team, whose perceived team is its team's enemy; the
//!   nearest by ground-plane distance.
//!
//! STA64's world holds units only: a nebula or other map region is never counted or found here
//! (the original's searches can return one).

use mlua::{Lua, Table, Value};
use sta_core::{EntityId, PlayerId};
use sta_sim::view::{Relation, UnitView};
use sta_sim::world::EntityKind;

use super::{A, Env, def};
use crate::api::search::odf_ok;
use crate::api::{Ctx, pos_f64};
use crate::api::a2::conditions::derelict::latched;

/// The ODF filter of an argument: nil or empty matches every unit.
fn filter(a: &A) -> Option<&str> {
    match a {
        A::Str(s) => Some(s),
        _ => None,
    }
}

/// A craft or station (with no content, a unit counts as a craft).
fn crewed(c: &Ctx, u: &UnitView) -> bool {
    c.def(u).is_none_or(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station))
}

/// A derelict craft or station: the searches leave it out.
fn derelict(c: &Ctx, u: &UnitView) -> bool {
    crewed(c, u) && latched(u)
}

fn ground(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

/// One search's filters.
struct Search<'a> {
    centre: (f64, f64, f64),
    radius: f64,
    team: Option<PlayerId>,
    odf: Option<&'a str>,
    /// Left out (the object a nearest search runs round).
    exclude: EntityId,
    /// A team that must see the object.
    seen_by: Option<PlayerId>,
    /// The object's perceived team must be `team` as well.
    perceived: bool,
}

/// Live, not derelict candidates of `s` with their ground-plane distance, ascending id.
fn candidates<'c>(c: &'c Ctx, s: &Search) -> Vec<(f64, &'c UnitView)> {
    let visible = s.seen_by.map(|p| c.scanned_ids(p));
    c.view
        .units
        .iter()
        .filter(|u| u.id != s.exclude && c.alive(u.id).is_some() && !derelict(c, u))
        .filter(|u| s.team.is_none_or(|t| u.owner == t && (!s.perceived || c.view.perceived_owner(u.id) == Some(t))))
        .filter(|u| visible.as_ref().is_none_or(|v| v.contains(&u.id)))
        .filter(|u| odf_ok(c, u, s.odf))
        .map(|u| (ground(s.centre, pos_f64(u.pos)), u))
        .filter(|(d, _)| s.radius < 0.0 || *d <= s.radius)
        .collect()
}

/// `CountVisibleUnits(observer, team, perceived, odf)`: the counter at any distance.
pub(super) fn count_seen(c: &Ctx, observer: PlayerId, team: Option<PlayerId>, perceived: bool, odf: Option<&str>) -> usize {
    let s = Search { centre: (0.0, 0.0, 0.0), radius: -1.0, team, odf, exclude: EntityId::NONE, seen_by: Some(observer), perceived };
    candidates(c, &s).len()
}

/// The nearest candidate; a tie goes to the later one (ascending id).
fn nearest(c: &Ctx, s: &Search) -> Option<EntityId> {
    candidates(c, s).into_iter().fold(None, |best: Option<(f64, EntityId)>, (d, u)| match best {
        Some((b, _)) if d > b => best,
        _ => Some((d, u.id)),
    }).map(|(_, id)| id)
}

/// The centre object of a guarded call, alive; `None` (noted) when the handle names nothing live.
fn centre(e: &Env, call: &'static str, id: EntityId) -> mlua::Result<Option<UnitView>> {
    let c = e.ctx.borrow();
    match c.alive(id) {
        Some(u) => Ok(Some(u.clone())),
        None => {
            c.dead_handle("A1", call, id)?;
            Ok(None)
        }
    }
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    table.set("CountUnitsNearObject", def(lua, env, "CountUnitsNearObject", &["hfiS"], |_, e, _, a| {
        let team = e.team_filter("CountUnitsNearObject", a[2].int())?;
        let Some(me) = centre(e, "CountUnitsNearObject", a[0].id())? else { return Ok(Value::Integer(0)) };
        let c = e.ctx.borrow();
        let s = Search { centre: pos_f64(me.pos), radius: a[1].num(), team, odf: filter(&a[3]), exclude: EntityId::NONE, seen_by: None, perceived: false };
        Ok(Value::Integer(candidates(&c, &s).len() as i64))
    })?)?;

    table.set("CountUnitsNearPoint", def(lua, env, "CountUnitsNearPoint", &["sfiSi"], |lua, e, _, a| {
        let team = e.team_filter("CountUnitsNearPoint", a[2].int())?;
        let Some(point) = e.find_path_point(lua, "CountUnitsNearPoint", a[0].text(), a[4].int())? else { return Ok(Value::Integer(0)) };
        let c = e.ctx.borrow();
        let s = Search { centre: pos_f64(point), radius: a[1].num(), team, odf: filter(&a[3]), exclude: EntityId::NONE, seen_by: None, perceived: false };
        Ok(Value::Integer(candidates(&c, &s).len() as i64))
    })?)?;

    table.set("CountVisibleUnitsNearObject", def(lua, env, "CountVisibleUnitsNearObject", &["hfibS"], |_, e, _, a| {
        let team = e.team_filter("CountVisibleUnitsNearObject", a[2].int())?;
        let Some(me) = centre(e, "CountVisibleUnitsNearObject", a[0].id())? else { return Ok(Value::Integer(0)) };
        let c = e.ctx.borrow();
        let s = Search { centre: pos_f64(me.pos), radius: a[1].num(), team, odf: filter(&a[4]), exclude: EntityId::NONE, seen_by: Some(me.owner), perceived: a[3].boolean() };
        Ok(Value::Integer(candidates(&c, &s).len() as i64))
    })?)?;

    table.set("GetNearestEnemy", def(lua, env, "GetNearestEnemy", &["hf"], |_, e, _, a| {
        let Some(me) = centre(e, "GetNearestEnemy", a[0].id())? else { return Ok(e.handle_value(None)) };
        let c = e.ctx.borrow();
        let (at, half) = (pos_f64(me.pos), a[1].num());
        let visible = c.scanned_ids(me.owner);
        let found = c
            .view
            .units
            .iter()
            .filter(|u| u.id != me.id && c.alive(u.id).is_some() && crewed(&c, u) && visible.contains(&u.id))
            .filter(|u| {
                let p = pos_f64(u.pos);
                (p.0 - at.0).abs() <= half && (p.2 - at.2).abs() <= half
            })
            .filter(|u| c.view.perceived_owner(u.id).is_some_and(|p| c.relation(me.owner, p) == Relation::Enemy))
            .map(|u| (ground(at, pos_f64(u.pos)), u.id))
            .fold(None, |best: Option<(f64, EntityId)>, (d, id)| match best {
                Some((b, _)) if d > b => best,
                _ => Some((d, id)),
            });
        Ok(e.handle_value(found.map(|(_, id)| id)))
    })?)?;

    let is_station: mlua::Function = a2.get("IsStation")?;
    table.set("GetNearestStarbase", def(lua, env, "GetNearestStarbase", &["hi"], move |_, e, _, a| {
        let team = e.team_filter("GetNearestStarbase", a[1].int())?;
        let Some(me) = centre(e, "GetNearestStarbase", a[0].id())? else { return Ok(e.handle_value(None)) };
        {
            let c = e.ctx.borrow();
            if let Some(db) = c.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic) {
                // Armada.exe searches the registry populated by the Starbase constructor.
                let closest = c.view.units.iter()
                    .filter(|u| c.alive(u.id).is_some() && team.is_none_or(|t| u.owner == t)
                        && db.unit(u.def).is_some_and(|def| def.class.0 == "starbase"))
                    .min_by(|a, b| {
                        let distance = |u: &sta_sim::view::UnitView| crate::api::dist(pos_f64(me.pos), pos_f64(u.pos));
                        distance(a).total_cmp(&distance(b)).then(a.id.cmp(&b.id))
                    })
                    .map(|u| u.id);
                drop(c);
                return Ok(e.handle_value(closest));
            }
        }
        // Nearest first (3D), then id.
        let candidates: Vec<EntityId> = {
            let c = e.ctx.borrow();
            let mut found: Vec<(f64, EntityId)> = c
                .view
                .units
                .iter()
                .filter(|u| c.alive(u.id).is_some() && team.is_none_or(|t| u.owner == t))
                .map(|u| (crate::api::dist(pos_f64(me.pos), pos_f64(u.pos)), u.id))
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            found.into_iter().map(|(_, id)| id).collect()
        };
        for id in candidates {
            if is_station.call::<bool>(i64::from(id.0)).map_err(super::rename_error)? {
                return Ok(e.handle_value(Some(id)));
            }
        }
        Ok(e.handle_value(None))
    })?)?;

    table.set("GetNearestObjectNearMe", def(lua, env, "GetNearestObjectNearMe", &["hfiSib"], |_, e, _, a| {
        let team = e.team_filter("GetNearestObjectNearMe", a[2].int())?;
        let seen_by = e.team_filter("GetNearestObjectNearMe", a[4].int())?;
        let id = a[0].id();
        // Presence only: a dying object still searches round itself.
        let me = e.ctx.borrow().unit(id).cloned();
        let Some(me) = me else {
            e.ctx.borrow().dead_handle("A1", "GetNearestObjectNearMe", id)?;
            return Ok(e.handle_value(None));
        };
        let c = e.ctx.borrow();
        let s = Search { centre: pos_f64(me.pos), radius: a[1].num(), team, odf: filter(&a[3]), exclude: me.id, seen_by, perceived: a[5].boolean() };
        Ok(e.handle_value(nearest(&c, &s)))
    })?)?;

    table.set("GetNearestObjectNearPosition", def(lua, env, "GetNearestObjectNearPosition", &["vfiSibi"], |_, e, _, a| {
        let team = e.team_filter("GetNearestObjectNearPosition", a[2].int())?;
        let seen_by = e.team_filter("GetNearestObjectNearPosition", a[4].int())?;
        let A::Vec(p) = &a[0] else { unreachable!("spec v") };
        let c = e.ctx.borrow();
        let s = Search { centre: pos_f64(*p), radius: a[1].num(), team, odf: filter(&a[3]), exclude: EntityId::NONE, seen_by, perceived: a[5].boolean() };
        Ok(e.handle_value(nearest(&c, &s)))
    })?)?;
    Ok(())
}
