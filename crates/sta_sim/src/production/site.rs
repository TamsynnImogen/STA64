//! Build sites: the one rule that says whether a structure may stand at a
//! point. `Sim::apply` checks it for a construction rig's `Order::Build`, and
//! the game's placement ghost calls it with the same inputs, so what the
//! ghost shows and what the sim accepts cannot differ.
//!
//! STA64 rule: a site is blocked by any other
//! object under the footprint, own or foreign ships included, and by the
//! edge of the map; the builder itself is ignored. Stations with a usable model box
//! use its horizontal bounds and side buffers under the stock Armada II and
//! rotation rules. The fallback footprint is a square derived from the unit's model ([`UnitDef::launch`](sta_content::UnitDef) `clear`,
//! the loosest circle round the model), taken at three quarters since a
//! bounding circle is looser than the hull. Positive-area overlap is refused;
//! exact edge contact is permitted. This is STA64's declared placement rule,
//! not a claim of measured native touching behavior.
//!
//! The Armada II family (neither Armada I nor STA64's Native) tests a station's site in
//! three layers (read from the executable, static):
//! - the map edge: the footprint grown by the station's `footprintBuffer`
//!   lies strictly inside the map shrunk by `RTS_CFG.h`'s `MAP_EDGE_BUFFER` (else the
//!   engine's own margin);
//! - the station grid: that grown footprint does not overlap another
//!   station's footprint grown by its own `footprintBuffer`, for stations
//!   whose buffer is above 0 and that `addToPlanner` does not leave out.
//!   Both boxes count in whole cells of `STATION_PLACEMENT_GRID_SIZE` from
//!   the map's minimum corner ([`StationGrid`]);
//! - other objects: the footprint without `footprintBuffer` does not overlap
//!   another object's square ([`object_square`]), a station's too: its own
//!   footprint counts in the grid only. An `is_starbase` class is not such an
//!   object below the deep map depth; it blocks through the grid.
//!
//! The Fleet Operations games pass over some objects there, ships with engines among them ([`SiteObjects`]).
//!
//! Their `beneficialBuild` keys can tie a class to the neighbourhood of others ([`suits`]).
//!
//! The deep map depth (`GameOptions::map_depth`; the Armada II family) changes the object layer
//! (read from the executable, static; the Fleet Operations hooks keep this part of the engine's test):
//! an object blocks only within the vertical band of the site ([`Candidate::band`]), a starbase
//! class is no longer passed over, and it holds no station-grid cells since the planners do not
//! register it.

use sta_content::{ContentDb, MapDepth, UnitDef};
use sta_core::{ContentKey, Fixed, Vec3};

use super::rules::{BeneficialOwners, SiteObjects, SiteRule};
use crate::spatial::{Shape, push_from_shape};

/// Shared XZ bounds for build admission and the displayed footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bounds {
    pub min: (Fixed, Fixed),
    pub max: (Fixed, Fixed),
}

impl Bounds {
    pub fn centered(at: Vec3, half_x: Fixed, half_z: Fixed) -> Self {
        let offset = |c: Fixed, h: Fixed, add: bool| {
            Fixed::from_bits(if add {
                c.to_bits().saturating_add(h.to_bits())
            } else {
                c.to_bits().saturating_sub(h.to_bits())
            })
        };
        Self {
            min: (offset(at.x, half_x, false), offset(at.z, half_z, false)),
            max: (offset(at.x, half_x, true), offset(at.z, half_z, true)),
        }
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.min.0 < other.max.0
            && other.min.0 < self.max.0
            && self.min.1 < other.max.1
            && other.min.1 < self.max.1
    }
}

/// Footprint radius used when a def has no model-derived one, units.
pub const DEFAULT_FOOTPRINT: i32 = 50;

/// Why a site is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    /// The footprint reaches past the playable volume.
    OffMap,
    /// Another object stands under the footprint.
    Blocked,
    /// The class may be built only near certain objects, or only away from them, and the site is not ([`suits`]).
    Unsuited,
}

/// Footprint radius of `def`, units.
pub fn footprint(db: &ContentDb, def: ContentKey) -> Fixed {
    let r = db
        .unit(def)
        .and_then(|d| d.launch.as_ref())
        .map(|l| l.clear)
        .filter(|c| *c > Fixed::ZERO)
        .unwrap_or(Fixed::from_int(DEFAULT_FOOTPRINT));
    r * Fixed::from_int(3) / Fixed::from_int(4)
}

/// Physical map bodies keep their existing typed extent. A resource volume
/// without a model uses the same 100-unit extent as the existing field display.
pub fn obstacle_radius(db: &ContentDb, def: ContentKey) -> Fixed {
    let Some(unit) = db.unit(def) else {
        return footprint(db, def);
    };
    match crate::world::EntityKind::of_def(unit) {
        crate::world::EntityKind::Resource if unit.radius <= Fixed::ZERO => Fixed::from_int(100),
        crate::world::EntityKind::Resource | crate::world::EntityKind::Prop
            if unit.radius > Fixed::ZERO =>
        {
            unit.radius
        }
        _ => footprint(db, def),
    }
}

pub const FORWARD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

pub fn cardinal_heading(turns: u8) -> (Fixed, Fixed) {
    match turns {
        1 => (Fixed::ONE, Fixed::ZERO),
        2 => (Fixed::ZERO, -Fixed::ONE),
        3 => (-Fixed::ONE, Fixed::ZERO),
        _ => FORWARD,
    }
}

/// The ordinary rig path owns the station's pose. Orbital structures retain their planet bearing.
pub fn can_rotate(db: &ContentDb, builder: ContentKey, product: ContentKey) -> bool {
    db.unit(builder).zip(db.unit(product)).is_some_and(|(builder, product)| {
        (db.rules().a2fo_station_rotation() || db.unit_features(product).station_rotation)
            && crate::world::EntityKind::build_requires_site(builder, product)
            && !builder.is_evolver()
            && crate::world::EntityKind::of_def(product) == crate::world::EntityKind::Station
            && !super::orbit::is_orbital(product)
    })
}

/// The Armada II family uses a fixed box; rotation-enabled stations turn
/// their asymmetric side buffers around the model origin along with the box.
/// The result is the footprint without `footprintBuffer`; see [`station_clearance`].
pub fn oriented_station_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let unit = db.unit(def)?;
    let rotates = db.rules().a2fo_station_rotation();
    if (!rotates && SiteRule::of(db.profile()) == SiteRule::OverlapOnly)
        || crate::world::EntityKind::of_def(unit) != crate::world::EntityKind::Station
        || super::orbit::is_orbital(unit)
    {
        return None;
    }
    let turns = if rotates { (0..4).find(|&turns| cardinal_heading(turns) == heading)? } else { 0 };
    let (min, max) = model_box(db, unit, turns)?;
    Some(Bounds { min: (add(at.x, min.0), add(at.z, min.1)), max: (add(at.x, max.0), add(at.z, max.1)) })
}

/// The model box of `unit` grown by its side buffers and turned by `turns` quarters, as `(x, z)` corners from its
/// origin. `None` without a readable box, or when the buffers leave nothing of it.
fn model_box(db: &ContentDb, unit: &sta_content::UnitDef, turns: u8) -> Option<((Fixed, Fixed), (Fixed, Fixed))> {
    let bounds = unit.repair_bounds?;
    let scaled = |p| sta_content::repair_geometry::scale_position(p, unit.scale);
    let min = scaled(bounds.min);
    let max = scaled(bounds.max);
    let [west, south, east, north] = unit.station_placement_margins(db.profile());
    let neg = |a: Fixed| subtract(Fixed::ZERO, a);
    let (x0, z0, x1, z1) = (subtract(min.x, west), subtract(min.z, south), add(max.x, east), add(max.z, north));
    if x0 >= x1 || z0 >= z1 {
        return None;
    }
    Some(match turns {
        1 => ((z0, neg(x1)), (z1, neg(x0))),
        2 => ((neg(x1), neg(z1)), (neg(x0), neg(z0))),
        3 => ((neg(z1), x0), (neg(z0), x1)),
        _ => ((x0, z0), (x1, z1)),
    })
}

fn add(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()))
}

fn subtract(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(a.to_bits().saturating_sub(b.to_bits()))
}

fn grow(b: Bounds, by: Fixed) -> Bounds {
    Bounds { min: (subtract(b.min.0, by), subtract(b.min.1, by)), max: (add(b.max.0, by), add(b.max.1, by)) }
}

/// The `footprintBuffer` a site of `def` keeps: Armada II family stations
/// other than orbital ones; 0 for everything else. The value is used as
/// written: a negative one shrinks the box the map edge and the station grid
/// test, and only a positive one makes a placed station block the grid (read
/// from the executable and the hooks, static).
pub fn footprint_buffer(db: &ContentDb, def: ContentKey) -> Fixed {
    db.unit(def)
        .filter(|unit| SiteRule::of(db.profile()) == SiteRule::ThreeLayers
            && crate::world::EntityKind::of_def(unit) == crate::world::EntityKind::Station
            && !super::orbit::is_orbital(unit))
        .map_or(Fixed::ZERO, sta_content::UnitDef::footprint_buffer)
}

/// The footprint grown by its `footprintBuffer` on every side: what the map
/// edge and the station grid test.
pub fn station_clearance(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Bounds {
    grow(placement_bounds(db, def, at, heading), footprint_buffer(db, def))
}

pub fn placement_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Bounds {
    oriented_station_bounds(db, def, at, heading).unwrap_or_else(|| unit_bounds(db, def, at))
}

/// Whether a craft of `builder` stays where it is while it turns into `into`.
pub fn evolves_in_place(db: &ContentDb, builder: ContentKey, into: ContentKey) -> bool {
    db.unit(builder).is_some_and(|d| d.is_evolver()) && db.unit(into).is_some_and(|d| d.is_starbase)
}

/// The room a craft of `builder` at `at` keeps while it turns into `into`. `None`: it keeps none.
pub fn evolving_obstacle(db: &ContentDb, builder: ContentKey, into: ContentKey, at: Vec3) -> Option<Obstacle> {
    let solid = db.unit(into).and_then(|unit| crate::avoid::solid_shape(db, unit, at, FORWARD));
    evolves_in_place(db, builder, into).then(|| Obstacle { solid, ..unit_bounds(db, into, at).into() })
}

pub fn unit_bounds(db: &ContentDb, def: ContentKey, at: Vec3) -> Bounds {
    let r = obstacle_radius(db, def);
    Bounds::centered(at, r, r)
}

/// A station may omit its permanent footprint. Other map bodies still have physical extent.
pub fn obstacle_bounds(db: &ContentDb, def: ContentKey, at: Vec3) -> Option<Bounds> {
    oriented_obstacle_bounds(db, def, at, FORWARD)
}

pub fn oriented_obstacle_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let unit = db.unit(def)?;
    if unit.fleet_policy.no_footprint && crate::world::EntityKind::of_def(unit) == crate::world::EntityKind::Station {
        return None;
    }
    Some(placement_bounds(db, def, at, heading))
}

/// What an existing object (or a reserved site) holds against a new site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    /// Tested against the new footprint without its `footprintBuffer`.
    /// `None`: the object layer skips it.
    pub body: Option<Bounds>,
    /// The station-grid cells it blocks, tested against the new footprint
    /// grown by its `footprintBuffer`.
    pub grid: Option<Bounds>,
    /// The object's height and bounding-sphere radius, for the vertical band of the deep map depth
    /// ([`Candidate::band`]). `None`: no height is known, so the band does not narrow its block.
    pub height: Option<(Fixed, Fixed)>,
    /// What craft steer round, tested against the room of a craft that turns into the station ([`Candidate::room`]).
    pub solid: Option<Shape>,
    /// The point a craft on its way comes to before it turns into its station, and the room it needs there: tested
    /// against what craft steer round of the new station ([`Candidate::solid`]).
    pub room: Option<(Vec3, Fixed)>,
}

impl From<Bounds> for Obstacle {
    fn from(body: Bounds) -> Self {
        Self { body: Some(body), grid: None, height: None, solid: None, room: None }
    }
}

/// What the object layer of the Armada II family tests of an existing object: the square whose half side is its class
/// radius ([`sta_content::UnitDef::class_radius`]) round the centre of its shape, the point the engine keeps as its
/// position (read from the executable, static). `None`: another game, or a class whose radius is not known.
/// An orbital station is an object like any other there (read from the executable, static).
fn object_square(db: &ContentDb, unit: &sta_content::UnitDef, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let radius = unit.class_radius();
    if radius <= Fixed::ZERO || SiteRule::of(db.profile()) != SiteRule::ThreeLayers {
        return None;
    }
    let centre = unit.shield_geometry.map_or(at, |shape| {
        let offset = crate::group::rotate_offset(shape.centre, heading);
        Vec3 { x: add(at.x, offset.x), y: at.y, z: add(at.z, offset.z) }
    });
    Some(Bounds::centered(centre, radius, radius))
}

/// The bounds of an existing object the client marks while a site is chosen: what keeps a site away from it, or a
/// station's footprint where the object layer passes over it, or the plain mark of a class that never blocks in any
/// Armada II family game. `None`: it keeps no site away.
pub fn marked_bounds(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed)) -> Option<Bounds> {
    let never = db.unit(def).is_some_and(|unit| crate::world::EntityKind::never_blocks(db.profile(), unit));
    let blocks = obstacle(db, def, at, heading, MapDepth::Normal);
    if !never && blocks.is_none_or(|by| by.body.is_none() && by.grid.is_none()) {
        return None;
    }
    blocks.and_then(|by| by.body).or_else(|| oriented_obstacle_bounds(db, def, at, heading))
}

/// Whether the match's map depth is the deep one under `rule`: the Armada II family's own
/// option, which every other profile counts as the normal depth.
fn is_deep(rule: SiteRule, depth: MapDepth) -> bool {
    depth == MapDepth::Deep && rule == SiteRule::ThreeLayers
}

/// `def` standing at `at` as an obstacle to a new site, or `None` when it
/// holds no footprint at all.
///
/// On the deep map depth (Armada II family; read from the executable, static) a starbase class is not
/// registered in the planners, so it holds no station-grid cells, and the object layer no longer passes
/// over it; the object's height and radius then decide whether it is within a site's vertical band.
pub fn obstacle(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed), depth: MapDepth) -> Option<Obstacle> {
    obstacle_among(db, def, at, heading, depth, SiteObjects::of(db.profile()))
}

/// The room `def` keeps from the order on where it is going to be built, also without a footprint of its own.
pub fn reserved(db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed), depth: MapDepth) -> Obstacle {
    let plain = || Obstacle::from(placement_bounds(db, def, at, heading));
    match obstacle(db, def, at, heading, depth) {
        Some(held) if oriented_obstacle_bounds(db, def, at, heading).is_some() => held,
        Some(held) => Obstacle { solid: held.solid, ..plain() },
        None => plain(),
    }
}

/// [`reserved`] for a site `builder` is on its way to. STA64's own: a craft that turns into the station also needs the
/// room to come to its middle, as when it was sent there ([`Candidate::for_builder`]).
pub fn reserved_by(db: &ContentDb, builder: ContentKey, def: ContentKey, at: Vec3, heading: (Fixed, Fixed), depth: MapDepth) -> Obstacle {
    Obstacle { room: evolver_room(db, builder, at), ..reserved(db, def, at, heading, depth) }
}

/// The room round `at` a craft of `builder` needs to turn into its station there. `None`: another builder.
fn evolver_room(db: &ContentDb, builder: ContentKey, at: Vec3) -> Option<(Vec3, Fixed)> {
    db.unit(builder).filter(|d| d.is_evolver()).map(|d| (at, crate::avoid::goal_room(d)))
}

/// [`obstacle`] where `objects` count, whatever the game's sites pass over.
pub(crate) fn obstacle_among(
    db: &ContentDb, def: ContentKey, at: Vec3, heading: (Fixed, Fixed), depth: MapDepth, objects: SiteObjects,
) -> Option<Obstacle> {
    let unit = db.unit(def)?;
    if crate::world::EntityKind::never_blocks(db.profile(), unit) {
        return None;
    }
    let rule = SiteRule::of(db.profile());
    // A nebula a special weapon or a script made registers itself as a map's nebula does. What a script writes
    // over its class's `canWeBuildInHere` later is not asked (`mission_objects`).
    if rule == SiteRule::ThreeLayers && unit.class.0.eq_ignore_ascii_case("nebula_obj") {
        let reach = unit.special_hazard.map_or(unit.radius, |hazard| hazard.radius);
        return nebula_obstacle(Some(unit), objects, at, reach);
    }
    let solid = crate::avoid::solid_shape(db, unit, at, heading);
    let Some(footprint) = oriented_obstacle_bounds(db, def, at, heading) else {
        return solid.is_some().then_some(Obstacle { body: None, grid: None, height: None, solid, room: None });
    };
    let body = object_square(db, unit, at, heading).unwrap_or(footprint);
    let buffer = footprint_buffer(db, def);
    // Only a station the planners register blocks the grid, and only with a positive buffer.
    let deep = is_deep(rule, depth);
    let planned = unit.stats.add_to_planner != Some(false) && !(deep && unit.is_starbase);
    let grid = (buffer > Fixed::ZERO && planned).then(|| grow(footprint, buffer));
    // Below the deep map depth the object layer passes over starbases (read from the executable, static).
    let skipped = rule == SiteRule::ThreeLayers && unit.is_starbase && !deep;
    let skipped = skipped || objects.passes_over(unit);
    let radius = if rule == SiteRule::ThreeLayers && unit.class_radius() > Fixed::ZERO { unit.class_radius() } else { obstacle_radius(db, def) };
    Some(Obstacle { body: (!skipped).then_some(body), grid, height: Some((at.y, radius)), solid, room: None })
}

/// Where a station of `what` ordered at `at` is built: a `footprintAligned` class (Fleet Operations 4 and Roots)
/// snaps x and z to the station placement grid ([`sta_content::UnitDef::aligned_site`]); every placer's order and
/// the placement test take the snapped point (read from the hooks, static). Any other class keeps `at`.
pub fn aligned(db: &ContentDb, what: ContentKey, at: Vec3) -> Vec3 {
    let cell = db.rules().cfg.station_grid_size();
    db.unit(what)
        .and_then(|d| d.aligned_site(db.profile(), cell, at.x, at.z))
        .map_or(at, |(x, z)| Vec3 { x, z, ..at })
}

/// The objects that make a site good for a class ([`sta_content::UnitDef::beneficial_build`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beneficial {
    classes: Vec<ContentKey>,
    radius: Fixed,
    owners: BeneficialOwners,
    /// A site that is not good is refused.
    pub force: bool,
    invert: bool,
}

impl Beneficial {
    /// The rule of `what`; `None` when no listed name is a class. An orbital station has none: its placement test is
    /// its own (read from the hooks, static).
    pub fn of(db: &ContentDb, what: ContentKey) -> Option<Self> {
        let unit = db.unit(what).filter(|unit| !super::orbit::is_orbital(unit))?;
        let owners = BeneficialOwners::of(db.profile())?;
        let rule = unit.beneficial_build(db.profile())?;
        let classes: Vec<ContentKey> = rule.classes.iter().filter_map(|name| db.key(name)).collect();
        (!classes.is_empty()).then_some(Self { classes, radius: rule.radius, owners, force: rule.force, invert: rule.invert })
    }

    /// [`Self::of`] where it refuses sites (`beneficialBuildForce`).
    pub fn forced(db: &ContentDb, what: ContentKey) -> Option<Self> {
        Self::of(db, what).filter(|rule| rule.force)
    }

    /// Whether an object of `def` counts, by its owner's side.
    fn counts(&self, def: ContentKey, own: bool, allied: bool) -> bool {
        self.classes.contains(&def)
            && match self.owners {
                BeneficialOwners::Own => own,
                BeneficialOwners::Allied => own || allied,
            }
    }

    /// Whether any site at all can be good: some object that counts stands, or none may be near.
    pub fn has_a_place(&self, objects: impl IntoIterator<Item = (ContentKey, Vec3, bool, bool)>) -> bool {
        self.invert || objects.into_iter().any(|(def, _, own, allied)| self.counts(def, own, allied))
    }

    /// Whether a site at `at` is good, with the live finished `objects` as `(class, position, own, allied)` for the
    /// player who builds. The distance is from middle to middle, height included, and may be exactly the radius.
    pub fn good(&self, at: Vec3, objects: impl IntoIterator<Item = (ContentKey, Vec3, bool, bool)>) -> bool {
        let reach = self.radius.max(Fixed::ZERO).to_bits().unsigned_abs() as u128;
        let near = objects.into_iter().any(|(def, pos, own, allied)| {
            self.counts(def, own, allied)
                && crate::combat::fire_node::distance_sq(at, pos) <= reach * reach
        });
        near != self.invert
    }
}

/// The live finished objects of `view`, as [`Beneficial::good`] takes them for a building of `owner`. An ally is one both
/// sides call so, as in the sim.
pub fn beneficial_objects(view: &crate::view::WorldView, owner: sta_core::PlayerId) -> impl Iterator<Item = (ContentKey, Vec3, bool, bool)> + '_ {
    use crate::context::is_friend;
    view.units.iter()
        .filter(|unit| unit.progress.is_none() && !unit.flags.contains(crate::view::UnitFlags::DYING))
        .map(move |unit| (unit.def, unit.pos, unit.owner == owner,
            is_friend(view, owner, unit.owner) && is_friend(view, unit.owner, owner)))
}

/// Whether the `beneficialBuildForce` rule of `what` allows a site at `at` (read from the Fleet Operations hooks,
/// static); `objects` as for [`Beneficial::good`].
pub fn suits(db: &ContentDb, what: ContentKey, at: Vec3, objects: impl IntoIterator<Item = (ContentKey, Vec3, bool, bool)>) -> bool {
    Beneficial::forced(db, what).is_none_or(|rule| rule.good(at, objects))
}

/// A new site's footprints and the map-edge margin it keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// The footprint the object layer tests.
    pub body: Bounds,
    /// The footprint grown by `footprintBuffer`, for the map edge and the grid.
    pub clearance: Bounds,
    /// `Some`: the Armada II family's edge rule, strictly inside the map shrunk
    /// by this margin. `None`: STA64's rule, inside the map or on its edge.
    pub edge_margin: Option<Fixed>,
    /// `Some`: the Armada II family's station grid cell side; the grid layer
    /// compares whole cells ([`StationGrid`]). `None`: exact rectangles.
    pub grid_cell: Option<Fixed>,
    /// `Some((y0, y1))`: the deep map depth's vertical band. The object layer then blocks only an object
    /// whose height is within `y0 - r` and `y1 + r` of the site (`r` its bounding radius); `y0` and `y1`
    /// are the model box's lowest and highest points grown by `downBuffer` and `upBuffer`. `None`: every
    /// object above or below the footprint blocks.
    pub band: Option<(Fixed, Fixed)>,
    /// `Some`: a craft that turns into the station comes to this point and needs this room round it
    /// ([`Candidate::for_builder`]).
    pub room: Option<(Vec3, Fixed)>,
    /// What craft will steer round once the station stands, against [`Obstacle::room`].
    pub solid: Option<Shape>,
}

impl Candidate {
    /// A plain footprint under STA64's own edge rule.
    pub fn plain(body: Bounds) -> Self {
        Self { body, clearance: body, edge_margin: None, grid_cell: None, band: None, room: None, solid: None }
    }

    /// The site at `at` where `builder` builds it. STA64's own: a craft that turns into the station has to come to its
    /// middle, so a place steering keeps it out of is not free. Any other builder stops beside its site.
    pub fn for_builder(self, db: &ContentDb, builder: ContentKey, at: Vec3) -> Self {
        Self { room: evolver_room(db, builder, at), ..self }
    }
}

/// The Armada II family's station placement grid (read from the executable, static; every Armada II
/// family engine): cells of side `STATION_PLACEMENT_GRID_SIZE` counted from the map's minimum x and z
/// corner, as many per axis as whole cells fit in the map. A box covers the cells from the one holding its
/// minimum corner to the one holding its maximum corner, both included: each corner's offset from the map
/// corner is divided by the cell side and cut toward zero, then clamped to the grid (below 0 to the first
/// cell, past the end to the last). A box whose maximum cell comes before its minimum one covers none.
/// Placed stations block the cells of their grown box; a site is refused when its grown box covers a
/// blocked cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationGrid {
    origin: (Fixed, Fixed),
    cell: Fixed,
    count: (i64, i64),
}

impl StationGrid {
    /// The grid of a map spanning `lo..hi` with cells of side `cell`; `None` when `cell` is not positive.
    pub fn new(lo: Vec3, hi: Vec3, cell: Fixed) -> Option<Self> {
        if cell <= Fixed::ZERO {
            return None;
        }
        let whole = |span: Fixed| (i128::from(span.to_bits()) / i128::from(cell.to_bits())) as i64;
        Some(Self {
            origin: (lo.x, lo.z),
            cell,
            count: (whole(subtract(hi.x, lo.x)), whole(subtract(hi.z, lo.z))),
        })
    }

    fn index(&self, at: Fixed, origin: Fixed, count: i64) -> i64 {
        // Integer division cuts toward zero, as the engine's conversion does.
        let i = (i128::from(subtract(at, origin).to_bits()) / i128::from(self.cell.to_bits())) as i64;
        i.max(0).min(count.max(1) - 1)
    }

    /// The cells `b` covers, `((x0, x1), (z0, z1))`, both ends included.
    pub fn cells(&self, b: Bounds) -> ((i64, i64), (i64, i64)) {
        let x = |v| self.index(v, self.origin.0, self.count.0);
        let z = |v| self.index(v, self.origin.1, self.count.1);
        ((x(b.min.0), x(b.max.0)), (z(b.min.1), z(b.max.1)))
    }

    /// The rectangle of the cells `b` covers.
    pub fn covered(&self, b: Bounds) -> Bounds {
        let ((x0, x1), (z0, z1)) = self.cells(b);
        let edge = |origin: Fixed, i: i64| add(origin, Fixed::from_bits(self.cell.to_bits().saturating_mul(i)));
        Bounds {
            min: (edge(self.origin.0, x0), edge(self.origin.1, z0)),
            max: (edge(self.origin.0, x1 + 1), edge(self.origin.1, z1 + 1)),
        }
    }

    /// Whether `a` and `b` cover a common cell.
    pub fn shares_cell(&self, a: Bounds, b: Bounds) -> bool {
        let (ax, az) = self.cells(a);
        let (bx, bz) = self.cells(b);
        let meet = |(a0, a1): (i64, i64), (b0, b1): (i64, i64)| a0.max(b0) <= a1.min(b1);
        meet(ax, bx) && meet(az, bz)
    }
}

/// The site `what` would take at `at`, facing `heading`.
pub fn candidate(db: &ContentDb, what: ContentKey, at: Vec3, heading: (Fixed, Fixed), depth: MapDepth) -> Candidate {
    let rule = SiteRule::of(db.profile());
    let three_layers = rule == SiteRule::ThreeLayers;
    Candidate {
        band: is_deep(rule, depth).then(|| vertical_band(db, what, at)),
        body: placement_bounds(db, what, at, heading),
        clearance: station_clearance(db, what, at, heading),
        edge_margin: three_layers
            .then(|| db.rules().cfg.map_edge_margin().max(Fixed::ZERO)),
        grid_cell: three_layers.then(|| {
            Some(db.rules().cfg.station_grid_size())
                .filter(|cell| *cell > Fixed::ZERO)
                .unwrap_or_else(|| Fixed::from_f64(sta_content::def::DEFAULT_STATION_PLACEMENT_GRID_SIZE))
        }),
        room: None,
        solid: db.unit(what).and_then(|unit| crate::avoid::solid_shape(db, unit, at, heading)),
    }
}

/// The spot the engine's open-spot search ([`crate::Sim::open_spot`]) tests for `what` at `at`: a station's is its site;
/// a craft's is its model box grown by its side buffers, unturned, and by its `footprintBuffer` against the map edge and
/// the station grid (read from the executable and the hooks, static). A craft without a readable box takes the footprint
/// it has as an obstacle.
pub fn spot_candidate(db: &ContentDb, what: ContentKey, at: Vec3, depth: MapDepth) -> Candidate {
    let site = candidate(db, what, at, FORWARD, depth);
    let craft = db.unit(what).filter(|unit| crate::world::EntityKind::of_def(unit) == crate::world::EntityKind::Craft);
    craft.map_or(site, |unit| on_model_box(db, unit, at, site))
}

/// The spot an object that is neither craft nor station is tested for at `at`, by the placement test every class starts
/// from: its model box as a craft's ([`spot_candidate`]), and on the deep map depth its class radius above and below
/// `at` (read from the executable, static; Armada II family).
pub fn object_candidate(db: &ContentDb, what: ContentKey, at: Vec3, depth: MapDepth) -> Candidate {
    let site = candidate(db, what, at, FORWARD, depth);
    let Some(unit) = db.unit(what) else { return site };
    let radius = unit.class_radius();
    Candidate { band: site.band.map(|_| (subtract(at.y, radius), add(at.y, radius))), ..on_model_box(db, unit, at, site) }
}

/// `site` on the model box of `unit` unturned, grown by its side buffers, and by its `footprintBuffer` against the map
/// edge and the station grid. Without a readable box it stays as it is.
fn on_model_box(db: &ContentDb, unit: &UnitDef, at: Vec3, site: Candidate) -> Candidate {
    let Some((min, max)) = model_box(db, unit, 0) else { return site };
    let body = Bounds { min: (add(at.x, min.0), add(at.z, min.1)), max: (add(at.x, max.0), add(at.z, max.1)) };
    Candidate { body, clearance: grow(body, unit.footprint_buffer()), ..site }
}

/// The deep map depth's vertical band of a site of `what` at `at`: the model box's lowest and highest
/// points (a class without a readable box has no height of its own) grown by `downBuffer` and
/// `upBuffer` (read from the executable, static; the Fleet Operations hooks pass the same box on).
fn vertical_band(db: &ContentDb, what: ContentKey, at: Vec3) -> (Fixed, Fixed) {
    let Some(unit) = db.unit(what) else { return (at.y, at.y) };
    let (down, up) = unit.station_vertical_margins(db.profile());
    let (low, high) = unit.repair_bounds.map_or((Fixed::ZERO, Fixed::ZERO), |b| {
        let scaled = |p| sta_content::repair_geometry::scale_position(p, unit.scale);
        (scaled(b.min).y, scaled(b.max).y)
    });
    (subtract(add(at.y, low), down), add(add(at.y, high), up))
}

pub fn region_bounds(region: &sta_content::Region) -> Option<Bounds> {
    use sta_content::RegionShape;
    match region.shape {
        RegionShape::Sphere { centre, radius } if radius > Fixed::ZERO => {
            Some(Bounds::centered(centre, radius, radius))
        }
        RegionShape::Box { min, max } if min.x < max.x && min.z < max.z => Some(Bounds {
            min: (min.x, min.z),
            max: (max.x, max.z),
        }),
        _ => None,
    }
}

/// `region` as an obstacle to a new site, or `None` when it blocks none.
///
/// The Armada II family (read from the executable, static): a nebula blocks building
/// through the station grid when its class registers it in the planners (`addToPathPlanner`,
/// default 1) without `canWeBuildInHere`, blocking the square that reaches its `effectRadius` to each
/// side of its centre. The wider square its pathing cost takes is the route planner's own. The object layer
/// passes over nebulae unless `nebulaType == 6`: such a nebula blocks, even where the grid allows building,
/// when its centre lies strictly inside the station box grown by its class radius, on the deep map depth only
/// within the vertical band. The Fleet Operations games ask a nebula only when its class sets `avoidMe`
/// ([`SiteObjects`]).
/// Armada I (not measured) and Native keep STA64's rule: the region's bounding square blocks
/// like an object.
///
/// A field that moves counts where the map puts it, also for the room of a craft that turns into the station.
pub fn region_obstacle(db: &ContentDb, region: &sta_content::Region) -> Option<Obstacle> {
    let bounds = region_bounds(region)?;
    if region.kind != sta_content::RegionKind::Nebula || SiteRule::of(db.profile()) == SiteRule::OverlapOnly {
        let solid = crate::regions::solids(std::slice::from_ref(region)).pop().map(Shape::Solid);
        return Some(Obstacle { solid, ..bounds.into() });
    }
    let sta_content::RegionShape::Sphere { centre, radius } = region.shape else { return Some(bounds.into()) };
    let def = db.key(&region.odf).and_then(|key| db.unit(key));
    nebula_obstacle(def, SiteObjects::of(db.profile()), centre, radius)
}

/// What a nebula of class `def` with this `effectRadius` holds against a new site in the Armada II family
/// ([`region_obstacle`]), the map's and those made in the match alike.
fn nebula_obstacle(def: Option<&UnitDef>, objects: SiteObjects, centre: Vec3, radius: Fixed) -> Option<Obstacle> {
    let body = def
        .filter(|d| d.nebula_effects.is_some_and(|e| e.role() == sta_content::NebulaKind::Blocking))
        .filter(|d| !objects.passes_over(d))
        .map(|d| {
            let half = Some(d.class_radius()).filter(|&r| r > Fixed::ZERO).unwrap_or(radius);
            Bounds::centered(centre, half, half)
        });
    let reach = body.map_or(radius, |b: Bounds| subtract(b.max.0, centre.x));
    let pathing = def.and_then(|d| d.nebula_pathing);
    let grid = if pathing.is_some_and(|p| !p.planned || p.build_inside) {
        None
    } else {
        Some(Bounds::centered(centre, radius, radius))
    };
    if body.is_none() && grid.is_none() {
        return None;
    }
    Some(Obstacle { body, grid, height: Some((centre.y, reach)), solid: None, room: None })
}

/// A straight deployment leg intersects a station's navigation body. A rig
/// touching a station may leave it on a leg pointing away from the station.
pub fn station_blocks_approach(from: Vec3, to: Vec3, station: Vec3, station_radius: Fixed, builder_radius: Fixed) -> bool {
    if station_radius <= Fixed::ZERO { return false; }
    let whole = |v: Fixed| i128::from(v.to_bits() >> 32);
    let dx = |p: Vec3| whole(p.x) - whole(from.x);
    let dz = |p: Vec3| whole(p.z) - whole(from.z);
    if dx(to) * dx(station) + dz(to) * dz(station) <= 0 { return false; }
    let radius = (station_radius + builder_radius) * Fixed::from_f64(0.75) + Fixed::from_int(6);
    crate::nav::segment_near(from, to, station, radius)
}

/// Shared rectangle intersection test under STA64's own rule: exact
/// rectangles, no station grid.
pub fn check_bounds(
    bounds: Option<&(Vec3, Vec3)>,
    candidate: Bounds,
    others: impl IntoIterator<Item = Bounds>,
) -> Result<(), SiteError> {
    check_candidate(bounds, Candidate::plain(candidate), others.into_iter().map(Obstacle::from))
}

/// The three placement layers: the map edge, the station grid and other objects.
/// The grid layer counts whole cells when the candidate has a grid cell and the
/// map is bounded (its minimum corner is the grid's origin); without a map it
/// compares exact rectangles. An orbital station never comes here: its orbit asks
/// for nothing but a free slot.
pub fn check_candidate(
    bounds: Option<&(Vec3, Vec3)>,
    candidate: Candidate,
    others: impl IntoIterator<Item = Obstacle>,
) -> Result<(), SiteError> {
    if let Some((lo, hi)) = bounds {
        let c = candidate.clearance;
        let off = match candidate.edge_margin {
            Some(m) => c.min.0 <= add(lo.x, m) || c.min.1 <= add(lo.z, m)
                || c.max.0 >= subtract(hi.x, m) || c.max.1 >= subtract(hi.z, m),
            None => c.min.0 < lo.x || c.max.0 > hi.x || c.min.1 < lo.z || c.max.1 > hi.z,
        };
        if off {
            return Err(SiteError::OffMap);
        }
    }
    let grid = bounds.zip(candidate.grid_cell).and_then(|((lo, hi), cell)| StationGrid::new(*lo, *hi, cell));
    let grid_blocks = |g: Bounds| match grid {
        Some(grid) => grid.shares_cell(candidate.clearance, g),
        None => candidate.clearance.overlaps(g),
    };
    // On the deep map depth only an object within the vertical band blocks in the object layer.
    let in_band = |other: &Obstacle| match (candidate.band, other.height) {
        (Some((y0, y1)), Some((y, r))) => subtract(y0, r) < y && y < add(y1, r),
        _ => true,
    };
    let keeps_off = |room: Option<(Vec3, Fixed)>, shape: Option<Shape>| room.zip(shape)
        .is_some_and(|((at, room), shape)| push_from_shape(at, room, &shape) != (Fixed::ZERO, Fixed::ZERO));
    if others.into_iter().any(|other| {
        other.body.is_some_and(|b| candidate.body.overlaps(b) && in_band(&other)) || other.grid.is_some_and(grid_blocks)
            || keeps_off(candidate.room, other.solid) || keeps_off(other.room, candidate.solid)
    }) {
        return Err(SiteError::Blocked);
    }
    Ok(())
}

/// Whether `what` may stand at `at`. `bounds` is the map's playable volume
/// (`None`: unbounded); `others` are the obstacles as `(position, footprint)`,
/// with the builder and anything that does not block (shots) already left
/// out. Only X and Z count.
pub fn check_site(
    db: &ContentDb,
    bounds: Option<&(Vec3, Vec3)>,
    what: ContentKey,
    at: Vec3,
    others: impl IntoIterator<Item = (Vec3, Fixed)>,
) -> Result<(), SiteError> {
    check_candidate(
        bounds,
        candidate(db, what, at, FORWARD, MapDepth::Normal),
        others.into_iter().map(|(p, r)| Obstacle::from(Bounds::centered(p, r, r))),
    )
}

/// The obstacles in a view, for callers outside the sim (the placement
/// ghost): every unit with a content def except `ignore`. Additional pending
/// deploys and typed regions are supplied by the live placement adapter.
pub fn view_obstacles(
    db: &ContentDb,
    view: &crate::WorldView,
    ignore: Option<sta_core::EntityId>,
) -> Vec<(Vec3, Fixed)> {
    view.units
        .iter()
        .filter(|u| Some(u.id) != ignore)
        .filter(|u| obstacle_bounds(db, u.def, u.pos).is_some())
        .map(|u| (u.pos, obstacle_radius(db, u.def)))
        .chain(view.retained_footprints.iter().map(|r| {
            let two = Fixed::from_int(2);
            (Vec3 { x: r.min.0 + (r.max.0 - r.min.0) / two, y: Fixed::ZERO, z: r.min.1 + (r.max.1 - r.min.1) / two },
                (r.max.0 - r.min.0) / two)
        }))
        .collect()
}

impl crate::Sim {
    /// [`suits`] for `what` ordered from `builder` at `at`, by the side of the builder's owner.
    pub(crate) fn site_suits(&self, db: &ContentDb, builder: sta_core::EntityId, what: ContentKey, at: Vec3) -> bool {
        let Some(owner) = self.units.get(builder).map(|unit| unit.owner) else { return true };
        let sides = self.diplomacy();
        let objects = self.units.iter()
            .filter(|unit| !unit.is_unfinished() && !unit.flags.contains(crate::view::UnitFlags::DYING))
            .map(|unit| (unit.def, unit.pos, unit.owner == owner, sides.confirmed_ally(owner, unit.owner)));
        suits(db, what, aligned(db, what, at), objects)
    }
}
