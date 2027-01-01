//! The converted missions' `Cineractive` singleton and named `Path` handles.
//!
//! `lookFrom` retains a source; `lookAt` completes a simple entity/vector
//! pair with an instantaneous typed shot. Other calls stay generic, including
//! paths and their extra parameters. No meaning is assigned to the observed
//! `lookFrom(Path(name), number)` parameter yet.
//! One-argument fades use black. A single-vector offset is relative to the eye
//! track (`relative=true`), as MMM's `setCameraOffset` calls
//! `CineractiveCameraOffset(x, y, z, true)` (read from `mmm_loader.dll`, static).
//! `active = true` makes the cineractive skippable again (same source).
//!
//! MMM's `Path(name)` finds the named path, or makes an empty one by that name that every later
//! lookup finds (a cineractive shot, `Path(name)` again); `path:append(Vector)` and
//! `path:prepend(Vector)` add a point at the end or the start, `path:set(i, Vector)` replaces
//! point `i` (from 1) and returns whether it was in range (`mmm_loader.dll`, static). Here a name
//! the map lacks is made by its first point, so STA64's own `Path.exists` stays false for a path
//! that has none.

use mlua::{FromLua, Lua, MetaMethod, UserData, UserDataFields, UserDataMethods, Value, Variadic};
use sta_core::{Fixed, Vec3};
use sta_sim::command::Edit;
use sta_sim::present::{Arg, Presentation};
#[cfg(test)]
use sta_sim::present::Spot;

use crate::api::Shared;
use crate::api::entity::Entity;
use crate::api::camera_intent::{self, ArgRef, Intent, SpotRef};

struct PathRef {
    name: String,
    ctx: Shared,
}

impl UserData for PathRef {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("name", |_, p| Ok(p.name.clone()));
        f.add_field_method_get("count", |_, p| {
            Ok(p.ctx
                .borrow()
                .paths
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&p.name))
                .map_or(0, |(_, points)| points.len()))
        });
        f.add_field_method_get("points", |lua, p| {
            // Copy before constructing Lua values: no context borrow crosses a Lua call.
            let points = p
                .ctx
                .borrow()
                .paths
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&p.name))
                .map(|(_, points)| points.clone())
                .unwrap_or_default();
            let out = lua.create_table()?;
            for (i, [x, y, z]) in points.into_iter().enumerate() {
                out.raw_set(
                    i + 1,
                    crate::api::vector(lua, (f64::from(x), f64::from(y), f64::from(z)))?,
                )?;
            }
            Ok(out)
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("append", |_, p, point: Value| p.edit(&point, |points, q| { points.push(q); true }));
        m.add_method("prepend", |_, p, point: Value| p.edit(&point, |points, q| { points.insert(0, q); true }));
        m.add_method("set", |_, p, (index, point): (Value, Value)| {
            let index = match index {
                Value::Integer(i) => i,
                Value::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => n as i64,
                _ => return Err(mlua::Error::runtime("Path:set requires a point number")),
            };
            p.edit(&point, |points, q| match usize::try_from(index).ok().filter(|i| (1..=points.len()).contains(i)) {
                Some(i) => { points[i - 1] = q; true }
                None => false,
            })
        });
        m.add_method("remove", |_, p, index: Value| {
            let index = match index {
                Value::Integer(i) => i,
                Value::Number(n) if n.is_finite() => n.trunc().clamp(i64::MIN as f64, i64::MAX as f64) as i64,
                _ => return Err(mlua::Error::runtime("Path:remove requires a point number")),
            };
            let mut c = p.ctx.borrow_mut();
            if let Some((_, points)) = c.paths.iter_mut().find(|(name, _)| name.eq_ignore_ascii_case(&p.name)) {
                loader_remove(points, index);
            }
            Ok(())
        });
        m.add_meta_method(MetaMethod::Index, |lua, p, name: String| {
            p.ctx.borrow_mut().unsupported(&format!("Path.{name}"));
            crate::api::stub(lua)
        });
    }
}

impl PathRef {
    /// Change this path's points with a point from a `Vector`; the path exists (`Path(name)` made it).
    fn edit(&self, point: &Value, f: impl FnOnce(&mut Vec<[f32; 3]>, [f32; 3]) -> bool) -> mlua::Result<bool> {
        let Value::Table(t) = point else { return Err(mlua::Error::runtime("Path point must be a Vector")) };
        let (x, y, z): (f64, Option<f64>, f64) = (t.get("x")?, t.get("y")?, t.get("z")?);
        let q = [x as f32, y.unwrap_or(0.0) as f32, z as f32];
        let mut c = self.ctx.borrow_mut();
        let i = match c.paths.iter().position(|(name, _)| name.eq_ignore_ascii_case(&self.name)) {
            Some(i) => i,
            None => {
                let mut points = Vec::new();
                if !f(&mut points, q) {
                    return Ok(false);
                }
                c.paths.push((self.name.clone(), points));
                return Ok(true);
            }
        };
        Ok(f(&mut c.paths[i].1, q))
    }
}

/// MMM's `Path:remove(i)` as the loader runs it (`mmm_loader.dll`, read from its source and binary,
/// static; the engine's resize keeps the leading points): `i` from 1, out of range a no-op. The
/// loader copies the points out and back with a *byte* count equal to the number of points instead
/// of the points' size, so only that many bytes of the shortened list come from the copy with the
/// point taken out; the rest keep the list's old leading points. The last point goes, and the
/// first few bytes of the list are overwritten (bug-compatible; docs/behaviour-changes).
fn loader_remove(points: &mut Vec<[f32; 3]>, index: i64) {
    let n = points.len();
    let Some(i) = usize::try_from(index).ok().filter(|i| (1..=n).contains(i)) else { return };
    let bytes: Vec<u8> = points.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
    // `existing`: n zeroed points, of which the first n bytes are copied in, then point i erased.
    let mut existing = vec![0u8; 12 * n];
    existing[..n].copy_from_slice(&bytes[..n]);
    existing.drain(12 * (i - 1)..12 * i);
    // The resize to n - 1 keeps the first n - 1 points; then n - 1 bytes come back from `existing`.
    let mut out = bytes[..12 * (n - 1)].to_vec();
    out[..n - 1].copy_from_slice(&existing[..n - 1]);
    *points = out
        .chunks_exact(12)
        .map(|p| std::array::from_fn(|k| f32::from_le_bytes(p[4 * k..4 * k + 4].try_into().expect("four bytes"))))
        .collect();
}

/// The points of a `Path(name)` value, in order (none for a name no path has yet); `None` when the
/// value is not a path. For MMM's `unit:giveOrder(Order.X, path)`.
pub(crate) fn path_points(ctx: &Shared, v: &Value) -> Option<Vec<Vec3>> {
    let Value::UserData(u) = v else { return None };
    let name = u.borrow::<PathRef>().ok()?.name.clone();
    let c = ctx.borrow();
    let points = c.paths.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)).map(|(_, p)| p.as_slice()).unwrap_or_default();
    Some(points.iter().map(|&[x, y, z]| crate::api::to_vec3(f64::from(x), f64::from(y), f64::from(z))).collect())
}

fn fixed(n: f64) -> mlua::Result<Fixed> {
    if !n.is_finite() || !(-2147483648.0..2147483648.0).contains(&n) {
        return Err(mlua::Error::runtime(
            "presentation number must be finite and fit 32.32 fixed point",
        ));
    }
    Ok(Fixed::from_f64(n))
}

fn position(t: &mlua::Table) -> mlua::Result<Vec3> {
    Ok(Vec3 {
        x: fixed(t.get("x")?)?,
        y: fixed(t.get("y")?)?,
        z: fixed(t.get("z")?)?,
    })
}

fn spot(v: &Value) -> mlua::Result<SpotRef> {
    match v {
        Value::UserData(u) if u.is::<Entity>() => {
            let key = u.borrow::<Entity>()?.key.clone();
            if key.id().is_none() && !key.pending() {
                return Err(mlua::Error::runtime("camera entity spawn failed"));
            }
            Ok(SpotRef::Entity(key))
        }
        Value::UserData(u) if u.is::<PathRef>() => Ok(SpotRef::Path(u.borrow::<PathRef>()?.name.clone())),
        Value::Table(t) => Ok(SpotRef::Position(position(t)?)),
        _ => Err(mlua::Error::runtime("camera spot must be an entity, Vector or Path")),
    }
}

fn arg(v: &Value) -> mlua::Result<ArgRef> {
    match v {
        Value::Boolean(b) => Ok(ArgRef::Ready(Arg::Bool(*b))),
        Value::Integer(n) => Ok(ArgRef::Ready(Arg::Int(*n))),
        Value::Number(n) => Ok(ArgRef::Ready(Arg::Num(fixed(*n)?))),
        Value::String(s) => Ok(ArgRef::Ready(Arg::Text(s.to_str()?.to_owned()))),
        _ => spot(v).map(ArgRef::Spot),
    }
}

struct Cineractive {
    ctx: Shared,
    active: bool,
    skippable: bool,
    from: Option<SpotRef>,
    from_typed: bool,
    /// Set while the mission's `cineractiveFinish` runs: the engine's cineractive has ended, so
    /// shots and offsets do nothing; fades still work (`mmm_loader.dll`, static).
    finishing: bool,
    /// Bumped by every `active = true`, so a start made from inside `cineractiveFinish` survives it.
    starts: u64,
}

/// Copy the existing singleton's state without calling Lua or exporting a VM handle.
pub(super) fn active(lua: &Lua) -> mlua::Result<bool> {
    let singleton = lua.globals().raw_get::<mlua::AnyUserData>("Cineractive")?;
    let active = singleton.borrow::<Cineractive>()?.active;
    Ok(active)
}

/// The Roots engine's own level for a header without `CINE_SOUND_DAMPENING` (read from the executable, static).
const ROOTS_SOUND_DAMPENING: f64 = 0.34;

/// The Roots engine's sound multiplier while a cineractive runs: `MuteSounds` with the
/// header's `CINE_SOUND_DAMPENING` at every start, [`ROOTS_SOUND_DAMPENING`] without the key, `MuteSounds(1)` at the
/// end (read from the executable, static). Only that engine has the rule.
fn sound_dampening(ctx: &Shared) -> Option<Fixed> {
    let c = ctx.borrow();
    let db = c.content.as_deref()?;
    (db.profile() == sta_content::Profile::Fo4).then(|| db.rules().cine_sound_dampening().unwrap_or_else(|| Fixed::from_f64(ROOTS_SOUND_DAMPENING)))
}

impl Cineractive {
    /// The engine's `CineractiveStart`: skippable again (MMM resets the flag on `active = true`,
    /// and the A1/A2 skip key always works there: read from the executables, static; a script
    /// that wants it otherwise sets `skippable` afterwards), the Roots sound dampening, then the
    /// mode request. Repeated while one runs, as MMM repeats it.
    fn start(&mut self) {
        self.skippable = true;
        self.active = true;
        self.starts += 1;
        if let Some(level) = sound_dampening(&self.ctx) {
            self.mute(level);
        }
        self.mode(true);
    }

    /// The engine's `CineractiveEnd`, before the mission's `cineractiveFinish`: `active` keeps
    /// reading what it read until the finish has run (see [`finish`]).
    fn engine_end(&mut self) {
        camera_intent::clear(&mut self.ctx.borrow_mut());
        // A subsequent lookAt must not resurrect a canceled pending source.
        // Preserve the previous behavior of already resolved sources.
        if self.from.as_ref().is_some_and(SpotRef::unresolved) {
            self.from = None;
            self.from_typed = false;
        }
        // The end of a cineractive resets every craft's impulse speed in the sim, so the
        // off request is sent only when one was running (LUA-27).
        if self.active {
            self.mode(false);
        }
        // The Roots engine's end sets full volume again whether or not a cineractive ran: only
        // the cineractive's deletion is skipped when none exists, the rest of the end (with the
        // added `MuteSounds(1)`) always runs (read from the executable, static).
        if sound_dampening(&self.ctx).is_some() {
            self.mute(Fixed::ONE);
        }
    }

    fn emit(&self, p: Presentation) {
        self.ctx.borrow_mut().edit(Edit::Present(p));
    }

    fn mute(&self, level: Fixed) {
        self.emit(Presentation::Call { name: "A2.MuteSounds".into(), args: vec![Arg::Num(level)] });
    }

    fn mode(&self, on: bool) {
        self.emit(Presentation::Cineractive { on, skippable: self.skippable });
    }

    /// MMM checks its cineractive flag first in every camera method: outside a cineractive (and
    /// inside `cineractiveFinish`, where the engine's cineractive is gone) they do nothing.
    fn camera_ready(&self) -> bool {
        self.active && !self.finishing
    }

    /// An argument shape MMM's binding has no overload for: luabind raises there (which stops
    /// the whole mission script); STA64 ignores the call and lists it.
    fn no_overload(&self, call: &str) -> mlua::Result<()> {
        self.ctx.borrow_mut().unsupported(&format!("Cineractive:{call}(no matching overload)"));
        Ok(())
    }

    /// `lookAt(entity | Vector)`, `lookFrom(entity | Vector)` and `lookFrom(Path, speed)`.
    fn look(&mut self, from: bool, values: Variadic<Value>) -> mlua::Result<()> {
        let call = if from { "lookFrom" } else { "lookAt" };
        let spot_of = |v: &Value| match v {
            Value::UserData(u) if u.is::<Entity>() || u.is::<PathRef>() => true,
            Value::Table(_) => true,
            _ => false,
        };
        let shape_ok = match values.as_slice() {
            [Value::UserData(u)] if u.is::<PathRef>() => false,
            [first] => spot_of(first),
            [Value::UserData(u), Value::Integer(_) | Value::Number(_)] => from && u.is::<PathRef>(),
            _ => false,
        };
        if !shape_ok {
            return self.no_overload(call);
        }
        if !self.camera_ready() {
            return Ok(());
        }
        let s = spot(&values[0])?;
        // Validate every extra before mutating state or emitting anything.
        let mut args = vec![ArgRef::Spot(s.clone())];
        for v in values.iter().skip(1) {
            args.push(arg(v)?);
        }
        let simple = args.len() == 1;
        if from {
            self.from = Some(s.clone());
            self.from_typed = simple;
            camera_intent::clear(&mut self.ctx.borrow_mut());
        } else if self.from_typed
            && let Some(source) = &self.from
        {
            // Complete the pair only here: a new source must not produce a
            // transient shot toward an earlier scene's target. A path shot
            // (`lookFrom(Path, speed)`) stays a call: the reducer cuts to it.
            return camera_intent::submit(&mut self.ctx.borrow_mut(), Intent::Shot {
                from: source.clone(),
                at: s,
            }).map_err(mlua::Error::runtime);
        }
        camera_intent::submit(&mut self.ctx.borrow_mut(), Intent::Call {
            name: if from {
                "Cineractive.lookFrom"
            } else {
                "Cineractive.lookAt"
            },
            args,
        }).map_err(mlua::Error::runtime)
    }
}

/// `Cineractive.active = false` (and the skip, `forced`): the engine's end first, then each
/// mission object's `cineractiveFinish(self, forced)` while `active` still reads as before, then
/// the flag off. MMM does this on every assignment, a redundant one included (`mmm_loader.dll`,
/// static). A finish that starts a new cineractive keeps it running (STA64's choice: MMM would
/// clear its flag under the new one). A finish error is logged, as `cineractiveBegin`'s.
pub(crate) fn finish(singleton: &mlua::AnyUserData, forced: bool) -> mlua::Result<()> {
    let (ctx, starts) = {
        let mut c = singleton.borrow_mut::<Cineractive>()?;
        c.engine_end();
        if c.finishing {
            // `active = false` from inside the finish: the engine's end only.
            c.active = false;
            return Ok(());
        }
        c.finishing = true;
        (c.ctx.clone(), c.starts)
    };
    call_mission_objects(&ctx, "cineractiveFinish", Some(forced));
    let mut c = singleton.borrow_mut::<Cineractive>()?;
    c.finishing = false;
    if c.starts == starts {
        c.active = false;
    }
    Ok(())
}

/// `Cineractive.active = on`: a start calls each mission object's `cineractiveBegin`, an end
/// its `cineractiveFinish` (see [`finish`]).
fn set_active(this: &mlua::AnyUserData, on: bool) -> mlua::Result<()> {
    if !on {
        return finish(this, false);
    }
    let ctx = {
        let mut c = this.borrow_mut::<Cineractive>()?;
        c.start();
        c.ctx.clone()
    };
    call_mission_objects(&ctx, "cineractiveBegin", None);
    Ok(())
}

impl UserData for Cineractive {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("active", |_, c| Ok(c.active));
        f.add_field_method_get("skippable", |_, c| Ok(c.skippable));
        f.add_field_method_set("skippable", |_, c, on: bool| {
            c.skippable = on;
            // While none runs this would be an off request (see `active`).
            if c.active {
                c.mode(true);
            }
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        // `active` is set through `__newindex`, not a field setter: mlua's field setters are not
        // reentrant, and `cineractiveBegin` / `cineractiveFinish` run inside the assignment and
        // may set `Cineractive.active` again.
        m.add_meta_function(MetaMethod::NewIndex, |lua, (this, key, value): (mlua::AnyUserData, String, Value)| {
            if key != "active" {
                return Err(mlua::Error::runtime(format!("attempt to set an unknown field '{key}'")));
            }
            set_active(&this, bool::from_lua(value, lua)?)
        });
        m.add_meta_method(MetaMethod::Index, |lua, c, name: String| {
            c.ctx.borrow_mut().unsupported(&format!("Cineractive.{name}"));
            crate::api::stub(lua)
        });
        m.add_method_mut("lookFrom", |_, c, args: Variadic<Value>| c.look(true, args));
        m.add_method_mut("lookAt", |_, c, args: Variadic<Value>| c.look(false, args));
        m.add_method("setCameraOffset", |_, c, args: Variadic<Value>| {
            let [Value::Table(t)] = args.as_slice() else {
                return c.no_overload("setCameraOffset");
            };
            if !c.camera_ready() {
                return Ok(());
            }
            // `CineractiveCameraOffset(x, y, z, true)`: in the eye track's frame (static).
            c.emit(Presentation::CameraOffset {
                offset: position(t)?,
                relative: true,
            });
            Ok(())
        });
        for (name, out) in [("fadeIn", false), ("fadeOut", true)] {
            m.add_method(name, move |_, c, args: Variadic<Value>| {
                let seconds = match args.as_slice() {
                    [Value::Integer(n)] => *n as f64,
                    [Value::Number(n)] => *n,
                    _ => return c.no_overload(name),
                };
                // Fades pass the gate inside `cineractiveFinish` (the engine fades on its own).
                if !c.active {
                    return Ok(());
                }
                let seconds = fixed(seconds)?;
                if seconds < Fixed::ZERO {
                    return Err(mlua::Error::runtime("fade duration must be nonnegative"));
                }
                c.emit(Presentation::Fade {
                    out,
                    seconds,
                    rgb: [0; 3],
                });
                Ok(())
            });
        }
    }
}

/// MMM calls the mission's `cineractiveBegin()` from inside every `Cineractive.active = true`,
/// after the start, so the method sees the cineractive active, and `cineractiveFinish(forced)`
/// from inside every end (see [`finish`]); an error in either is logged ("cineractiveBegin
/// callback failed: ...") and does not reach the script that set the flag (`mmm_loader.dll`,
/// static). Each registered mission object that defines the method is called, in registration
/// order.
fn call_mission_objects(ctx: &Shared, method: &str, forced: Option<bool>) {
    let objects = ctx.borrow().mission_objects.clone();
    for (_, object) in objects {
        let result = object.get::<Option<mlua::Function>>(method).and_then(|callback| match (callback, forced) {
            (Some(callback), Some(forced)) => callback.call::<()>((object.clone(), forced)),
            (Some(callback), None) => callback.call::<()>(object.clone()),
            (None, _) => Ok(()),
        });
        if let Err(e) = result {
            let mut c = ctx.borrow_mut();
            if c.log.len() < 1000 {
                c.log.push(format!("{method} callback failed: {e}"));
            }
        }
    }
}

/// MMM's `Camera` singleton: `Camera:center(Vector | entity | path, index)` moves the strategy
/// camera there (mostly at a mission's start and after a cineractive); `Camera.target = v` is
/// `Camera:center(v)`, as the loader's property setter is (read from the loader source).
/// `Camera.target` reads the place the script last centred it on, whether by a point, an entity or
/// a path point (the engine has one camera interest, which all three move; read from the loader
/// source, static), or nil before any: the live camera is each client's own, which lockstep mission
/// Lua cannot read (ruling Q9). An entity counts where it stood at the call.
struct Camera {
    ctx: Shared,
}

impl Camera {
    /// Centre on the place `t` and remember it as `target`.
    fn center_on(&self, t: &mlua::Table) -> mlua::Result<()> {
        let p = position(t)?;
        self.ctx.borrow_mut().camera.note_centred(crate::api::pos_f64(p));
        camera_intent::submit(&mut self.ctx.borrow_mut(), Intent::Call { name: "Camera.center", args: vec![ArgRef::Ready(Arg::Position(p))] })
            .map_err(mlua::Error::runtime)
    }
}

impl UserData for Camera {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("target", |lua, c| {
            let centred = c.ctx.borrow().camera.centred();
            let Some([x, y, z]) = centred else { return Ok(Value::Nil) };
            Ok(Value::Table(crate::api::vector(lua, (x, y, z))?))
        });
        f.add_field_method_set("target", |_, c, value: Value| {
            let Value::Table(t) = value else {
                return Err(mlua::Error::runtime("Camera.target requires a Vector"));
            };
            c.center_on(&t)
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(MetaMethod::Index, |lua, c, name: String| {
            c.ctx.borrow_mut().unsupported(&format!("Camera.{name}"));
            crate::api::stub(lua)
        });
        m.add_method("center", |_, c, args: Variadic<Value>| {
            // A place, an entity, or a path and one of its points (Armada II's path form of
            // `CenterCamera`); anything else (a `Camera.target` read before any centring) leaves
            // the camera where it is.
            let first = match args.as_slice() {
                [first] => first,
                [Value::UserData(path), index] if path.is::<PathRef>() => {
                    let name = path.borrow::<PathRef>()?.name.clone();
                    let index = match index {
                        Value::Integer(n) if (0..=i64::from(i32::MAX)).contains(n) => *n,
                        Value::Number(n) if n.fract() == 0.0 && (0.0..=f64::from(i32::MAX)).contains(n) => *n as i64,
                        _ => return Err(mlua::Error::runtime("Camera:center requires a nonnegative path point index")),
                    };
                    camera_intent::note_centred_on_path(&mut c.ctx.borrow_mut(), &name, index);
                    return super::native_camera::submit(&c.ctx, "CenterCamera", vec![Arg::Text(name), Arg::Int(index)]);
                }
                _ => return Err(mlua::Error::runtime("Camera:center takes one Vector or entity, or a Path and a point index")),
            };
            let arg = match first {
                Value::Table(t) => return c.center_on(t),
                Value::UserData(u) if u.is::<Entity>() => {
                    let spot = spot(first)?;
                    if let Some(place) = crate::api::point_of(&c.ctx, first) {
                        c.ctx.borrow_mut().camera.note_centred(place);
                    }
                    ArgRef::Spot(spot)
                }
                _ => {
                    c.ctx.borrow_mut().unsupported("Camera:center(nil)");
                    return Ok(());
                }
            };
            camera_intent::submit(&mut c.ctx.borrow_mut(), Intent::Call { name: "Camera.center", args: vec![arg] }).map_err(mlua::Error::runtime)
        });
        // `Camera:zoom(v)` is Armada II's `SetCameraZoom(v)` (`mmm_loader.dll`, static).
        m.add_method("zoom", |_, c, args: Variadic<Value>| {
            let [value] = args.as_slice() else {
                return Err(mlua::Error::runtime("Camera:zoom takes one number"));
            };
            let arg = super::native_camera::number("SetCameraZoom", value)?;
            super::native_camera::submit(&c.ctx, "SetCameraZoom", vec![arg])
        });
        // `Camera:project(v)`: the loader answers the screen point of the local camera, or the zero
        // vector without one. Mission Lua runs in lockstep on every peer and in replays, so STA64
        // always answers the zero vector; a mod that needs screen positions uses the UI layer.
        m.add_method("project", |lua, _, _: Variadic<Value>| crate::api::vector(lua, (0.0, 0.0, 0.0)));
    }
}

pub(super) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    lua.globals().raw_set("Camera", lua.create_userdata(Camera { ctx: ctx.clone() })?)?;
    lua.globals().raw_set(
        "Cineractive",
        lua.create_userdata(Cineractive {
            ctx: ctx.clone(),
            active: false,
            skippable: false,
            from: None,
            from_typed: false,
            finishing: false,
            starts: 0,
        })?,
    )?;
    let path = lua.create_table()?;
    let c = ctx.clone();
    path.raw_set(
        "exists",
        lua.create_function(move |_, args: Variadic<Value>| {
            let [Value::String(name)] = args.as_slice() else {
                return Err(mlua::Error::runtime(
                    "Path.exists requires exactly one nonempty string",
                ));
            };
            let name = name.to_str()?;
            if name.is_empty() {
                return Err(mlua::Error::runtime(
                    "Path.exists requires exactly one nonempty string",
                ));
            }
            Ok(c.borrow()
                .paths
                .iter()
                .any(|(label, _)| label.eq_ignore_ascii_case(&name)))
        })?,
    )?;
    let mt = lua.create_table()?;
    let c = ctx.clone();
    mt.set(
        "__call",
        lua.create_function(move |_, (_class, name): (Value, String)| {
            if name.is_empty() {
                return Err(mlua::Error::runtime("Path requires a name"));
            }
            // Camera playback resolves exact authored labels; carry the resolved name.
            let name = c.borrow().paths.iter()
                .find(|(label, _)| label.eq_ignore_ascii_case(&name))
                .map(|(label, _)| label.clone()).unwrap_or(name);
            Ok(PathRef { name, ctx: c.clone() })
        })?,
    )?;
    let c = ctx.clone();
    mt.set(
        "__index",
        lua.create_function(move |lua, (_class, name): (Value, String)| {
            c.borrow_mut().unsupported(&format!("Path.{name}"));
            crate::api::stub(lua)
        })?,
    )?;
    path.set_metatable(Some(mt))?;
    lua.globals().raw_set("Path", path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::MissionRuntime;
    use sta_core::PlayerId;
    use sta_sim::command::CommandKind;

    fn presentations(rt: &mut MissionRuntime) -> Vec<Presentation> {
        rt.take_commands()
            .into_iter()
            .enumerate()
            .map(|(i, c)| {
                assert_eq!(c.player, PlayerId::SCRIPT);
                assert_eq!(c.seq, i as u32 + 1);
                match c.kind {
                    CommandKind::Edit(Edit::Present(p)) => p,
                    other => panic!("{other:?}"),
                }
            })
            .collect()
    }

    #[test]
    fn vectors_mode_offsets_and_fades_become_script_commands() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            Cineractive.active = true; Cineractive.skippable = true
            Cineractive:lookFrom(Vector(1, 2, 3)); Cineractive:lookAt(Vector(4, 5, 6))
            Cineractive:setCameraOffset(Vector(-10, 20, -30)); Cineractive:fadeIn(3); Cineractive:fadeOut(0.5)
            ACTIVE, SKIP = Cineractive.active, Cineractive.skippable
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert_eq!(rt.eval::<(bool, bool)>("return ACTIVE, SKIP").unwrap(), (true, true));
        let p = presentations(&mut rt);
        assert_eq!(
            p[0],
            Presentation::Cineractive {
                on: true,
                skippable: true
            }
        );
        assert_eq!(
            p[1],
            Presentation::Cineractive {
                on: true,
                skippable: true
            }
        );
        assert_eq!(
            p[3],
            Presentation::Shot {
                from: Spot::Position(Vec3::from_f32([1., 2., 3.])),
                at: Spot::Position(Vec3::from_f32([4., 5., 6.])),
                seconds: Fixed::ZERO
            }
        );
        assert_eq!(
            p[4],
            Presentation::CameraOffset {
                offset: Vec3::from_f32([-10., 20., -30.]),
                relative: true
            }
        );
        assert_eq!(
            p[5],
            Presentation::Fade {
                out: false,
                seconds: Fixed::from_int(3),
                rgb: [0; 3]
            }
        );
        assert_eq!(
            p[6],
            Presentation::Fade {
                out: true,
                seconds: Fixed::from_f64(0.5),
                rgb: [0; 3]
            }
        );
    }

    #[test]
    fn named_paths_keep_extra_parameters_and_state_is_per_runtime() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            "Cineractive.active = true; Cineractive:lookFrom(Path('opening'), 0.14); Cineractive:lookAt(Vector(1,2,3))",
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let p = presentations(&mut rt);
        assert_eq!(
            p[1],
            Presentation::Call {
                name: "Cineractive.lookFrom".into(),
                args: vec![Arg::Text("opening".into()), Arg::Num(Fixed::from_f64(0.14))]
            }
        );
        assert!(matches!(&p[2], Presentation::Call { name, .. } if name == "Cineractive.lookAt"));
        let mut fresh = MissionRuntime::from_source("T.lua", "Cineractive.active = true; Cineractive:lookAt(Vector(1,2,3))", 1);
        assert!(matches!(
            presentations(&mut fresh).as_slice(),
            [Presentation::Cineractive { .. }, Presentation::Call { .. }]
        ));
    }

    #[test]
    fn camera_methods_do_nothing_outside_a_cineractive() {
        // MMM checks its cineractive flag first in every camera method (`mmm_loader.dll`, static).
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            Cineractive:lookFrom(Vector(1,2,3)); Cineractive:lookAt(Vector(4,5,6))
            Cineractive:lookFrom(Path('opening'), 0.5)
            Cineractive:setCameraOffset(Vector(1,0,0)); Cineractive:fadeIn(1); Cineractive:fadeOut(1)
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert!(presentations(&mut rt).is_empty());
        assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    }

    #[test]
    fn camera_calls_inside_the_finish_keep_only_fades() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            MMM.register({
                update = function() end,
                cineractiveFinish = function()
                    Cineractive:lookFrom(Vector(1,2,3)); Cineractive:lookAt(Vector(4,5,6))
                    Cineractive:setCameraOffset(Vector(1,0,0)); Cineractive:fadeIn(2)
                end,
            })
            Cineractive.active = true
            Cineractive.active = false
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let p = presentations(&mut rt);
        assert_eq!(p.len(), 3, "{p:?}");
        assert!(matches!(p[1], Presentation::Cineractive { on: false, .. }));
        assert!(matches!(p[2], Presentation::Fade { out: false, .. }));
    }

    #[test]
    fn later_camera_pairs_do_not_shoot_toward_a_previous_target_or_approximate_paths() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            Cineractive.active = true
            Cineractive:lookFrom(Vector(1,0,0)); Cineractive:lookAt(Vector(2,0,0))
            Cineractive:lookFrom(Vector(3,0,0)); Cineractive:lookAt(Vector(4,0,0))
            Cineractive:lookFrom(Path('next'), 0.14); Cineractive:lookAt(Vector(5,0,0))
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let p = presentations(&mut rt);
        assert_eq!(p.len(), 7);
        assert!(matches!(&p[3], Presentation::Call { name, .. } if name == "Cineractive.lookFrom"));
        let shots: Vec<_> = p
            .iter()
            .filter_map(|p| match p {
                Presentation::Shot { from, at, .. } => Some((from.clone(), at.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(
            shots,
            vec![
                (
                    Spot::Position(Vec3::from_f32([1., 0., 0.])),
                    Spot::Position(Vec3::from_f32([2., 0., 0.]))
                ),
                (
                    Spot::Position(Vec3::from_f32([3., 0., 0.])),
                    Spot::Position(Vec3::from_f32([4., 0., 0.]))
                ),
            ]
        );
        assert!(matches!(&p[5], Presentation::Call { name, .. } if name == "Cineractive.lookFrom"));
        assert!(matches!(&p[6], Presentation::Call { name, .. } if name == "Cineractive.lookAt"));
    }

    #[test]
    fn shapes_without_an_overload_are_ignored_and_listed() {
        // luabind raises "no matching overload" there, which stops the whole mission script;
        // STA64 ignores the call. Bad numbers still raise.
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            Cineractive.active = true
            Cineractive:fadeIn(1, 2); Cineractive:fadeOut('slow')
            Cineractive:setCameraOffset(Vector(1,2,3), true)
            Cineractive:lookFrom(Vector(1,2,3), function() end)
            Cineractive:lookAt(nil); Cineractive:lookAt(Path('opening')); Cineractive:lookAt(Vector(1,2,3), 4)
            Cineractive:lookFrom(Path('opening'))
            assert(not pcall(function() Cineractive:fadeIn(-1) end))
            assert(not pcall(function() Cineractive:fadeIn(0/0) end))
            assert(not pcall(function() Cineractive:lookAt(Vector(math.huge,0,0)) end))
            Cineractive:lookAt(Vector(4,5,6))
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert!(matches!(
            presentations(&mut rt).as_slice(),
            [Presentation::Cineractive { .. }, Presentation::Call { .. }]
        ));
        let listed: u32 = rt.unsupported().iter().filter(|(n, _)| n.contains("no matching overload")).map(|(_, n)| n).sum();
        assert_eq!(listed, 8, "{:?}", rt.unsupported());
    }

    fn content(header: &str, profile: sta_content::Profile) -> crate::api::MissionConfig {
        let db = sta_content::ContentDb::builder().profile(profile).build().unwrap()
            .with_rules(sta_content::Rules::from_header(header).0);
        crate::api::MissionConfig { content: Some(std::sync::Arc::new(db)), ..Default::default() }
    }

    #[test]
    fn the_roots_engine_damps_sounds_for_each_cineractive() {
        let script = "Cineractive.active = true; Cineractive.active = true; Cineractive.active = false; Cineractive.active = false";
        let mute = |level: f64| Presentation::Call { name: "A2.MuteSounds".into(), args: vec![Arg::Num(Fixed::from_f64(level))] };
        let header = "float CINE_SOUND_DAMPENING = 0.25;\n";
        let mut roots = MissionRuntime::from_source_with("T.lua", script, 1, content(header, sta_content::Profile::Fo4));
        let on = Presentation::Cineractive { on: true, skippable: true };
        assert_eq!(presentations(&mut roots), vec![
            mute(0.25), on.clone(), mute(0.25), on,
            // The repeated end sends full volume again: the engine's end always does.
            Presentation::Cineractive { on: false, skippable: true }, mute(1.0), mute(1.0),
        ]);
        // Without the key the engine's own level.
        let mut bare = MissionRuntime::from_source_with("T.lua", script, 1, content("", sta_content::Profile::Fo4));
        assert_eq!(presentations(&mut bare)[0], mute(ROOTS_SOUND_DAMPENING));
        // Another engine has no such rule, whatever its header says.
        use sta_content::Profile::*;
        for profile in [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4] {
            let mut other = MissionRuntime::from_source_with("T.lua", script, 1, content(header, profile));
            assert!(!presentations(&mut other).iter().any(|p| matches!(p, Presentation::Call { .. })), "{profile:?}");
        }
    }

    #[test]
    fn a_path_shot_drops_the_target_and_resets_the_offset() {
        let cfg = crate::api::MissionConfig {
            paths: vec![("RUN".into(), vec![[0., 0., 0.], [100., 0., 0.], [200., 0., 0.]])],
            ..Default::default()
        };
        let rt = MissionRuntime::from_source_with(
            "T.lua",
            r#"
            Cineractive.active = true
            Cineractive:lookFrom(Vector(1,2,3)); Cineractive:lookAt(Vector(4,5,6))
            Cineractive:setCameraOffset(Vector(0,50,0))
            Cineractive:lookFrom(Path('RUN'), 0.5)
        "#,
            1,
            cfg,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let shot = rt.cineractive().shot.unwrap();
        assert!(shot.target.is_none());
        assert_eq!(shot.offset.what, crate::cineractive::Offset::Fixed([0.0; 3]));
        assert!(!shot.constant_speed);
        assert!(matches!(shot.eye.what, crate::cineractive::Track::Path(_)));
        rt.eval::<()>("Cineractive:lookAt(Vector(7,8,9))").unwrap();
        assert_eq!(rt.cineractive().shot.unwrap().target.map(|t| t.what), Some(crate::cineractive::Track::Fixed([7.0, 8.0, 9.0])));
    }

    #[test]
    fn camera_center_moves_the_strategy_camera_and_target_reads_back() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            assert(Camera.target == nil)
            Camera:center(Vector(10, 0, 20))
            local t = Camera.target
            assert(t.x == 10 and t.z == 20)
            Camera:center(Camera.target)
            Camera:center(nil)
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let p = presentations(&mut rt);
        assert_eq!(p.len(), 2);
        assert!(matches!(&p[0], Presentation::Call { name, args } if name == "Camera.center" && matches!(args[..], [Arg::Position(_)])));
        assert_eq!(rt.unsupported(), [("Camera:center(nil)".into(), 1)]);
    }

    #[test]
    fn camera_center_takes_a_path_point_and_a_target_write_centres() {
        let mut rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            Camera:center(Path('made_up_path'), 2)
            Camera.target = Vector(5, 0, 6)
            local t = Camera.target
            assert(t.x == 5 and t.z == 6)
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        let p = presentations(&mut rt);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0], Presentation::Call { name: "A2.CenterCamera".into(), args: vec![Arg::Text("made_up_path".into()), Arg::Int(2)] });
        assert!(matches!(&p[1], Presentation::Call { name, args } if name == "Camera.center" && matches!(args[..], [Arg::Position(_)])));
        assert!(rt.eval::<()>("Camera.target = 5").is_err());
        assert!(rt.eval::<()>("Camera:center(Path('made_up_path'), -1)").is_err());
    }

    #[test]
    fn camera_target_reads_the_last_place_whatever_named_it() {
        let db = std::sync::Arc::new(sta_content::fake::db());
        let ship = sta_sim::world::Entity::from_def(
            db.unit(db.key("fx_cruiser").unwrap()).unwrap(),
            db.features(),
            sta_core::PlayerId(0),
            crate::api::to_vec3(30.0, 0.0, 40.0),
            (Fixed::ZERO, Fixed::ONE),
        );
        let mut unit = ship.view();
        unit.id = sta_core::EntityId(1);
        let cfg = crate::api::MissionConfig {
            view: Some(sta_sim::WorldView { units: vec![unit], ..Default::default() }),
            content: Some(db),
            paths: vec![("Lane".into(), vec![[1.0, 0.0, 2.0], [3.0, 0.0, 4.0]])],
            ..Default::default()
        };
        let rt = MissionRuntime::from_source_with("T.lua", "", 1, cfg);
        rt.eval::<()>("function at() return Camera.target.x .. ' ' .. Camera.target.z end").unwrap();
        let at = |call: &str| rt.eval::<String>(&format!("{call}; return at()")).unwrap();
        assert_eq!(at("Camera:center(EntityFinder():findOne())"), "30.0 40.0");
        assert_eq!(at("Camera:center(Path('Lane'), 1)"), "3.0 4.0");
        assert_eq!(at("Camera:center(Path('Lane'), 9)"), "3.0 4.0", "no such point: the camera stays");
        assert_eq!(at("A2.CenterCamera(1)"), "30.0 40.0", "the same camera");
        assert_eq!(at("A2.CenterCamera('Lane', 0)"), "1.0 2.0");
    }

    #[test]
    fn unimplemented_path_api_retains_stubs_instead_of_fabricating_geometry() {
        let rt = MissionRuntime::from_source(
            "T.lua",
            r#"
            local path = Path('opening')
            assert(path.name == 'opening')
            path:madeUpCall()
            path:remove(1)
            assert(not Path.exists('opening'))
        "#,
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert_eq!(rt.unsupported(), [("Path.madeUpCall".into(), 1)]);
    }

    #[test]
    fn path_remove_keeps_the_loaders_byte_count() {
        // Three points, the second removed: the shortened list keeps the first two, as the
        // engine's resize leaves them, and the two bytes copied back are the first point's own.
        let mut points = vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]];
        loader_remove(&mut points, 2);
        assert_eq!(points, [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        // The first removed: two bytes of the second point's place (zeroed, past the copied
        // bytes) land on the first point's x.
        let mut points = vec![[1.5, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]];
        loader_remove(&mut points, 1);
        let x = f32::from_le_bytes([0, 0, 1.5f32.to_le_bytes()[2], 1.5f32.to_le_bytes()[3]]);
        assert_eq!(points, [[x, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        // Out of range, and the one point.
        let mut points = vec![[1.0, 2.0, 3.0]];
        loader_remove(&mut points, 0);
        loader_remove(&mut points, 2);
        assert_eq!(points.len(), 1);
        loader_remove(&mut points, 1);
        assert!(points.is_empty());
        // A long list: thirteen points put more than one point's worth of bytes through the copy.
        let mut points: Vec<[f32; 3]> = (0..13).map(|i| [i as f32, 0.5, -1.0]).collect();
        loader_remove(&mut points, 1);
        assert_eq!(points.len(), 12);
        // The twelve bytes copied back: one byte of the old second point, then zeros.
        assert_eq!(points[0], [0.0, 0.0, 0.0]);
        assert_eq!(points[1], [1.0, 0.5, -1.0]);
        assert_eq!(points[11], [11.0, 0.5, -1.0], "the last point is the one that goes");
    }

    #[test]
    fn path_remove_from_lua() {
        let rt = MissionRuntime::from_source(
            "T.lua",
            "local p = Path('made_up_route'); p:append(Vector(1, 2, 3)); p:append(Vector(4, 5, 6)); \
             p:append(Vector(7, 8, 9)); p:remove(2); p:remove(9); N = p.count; P = p.points",
            1,
        );
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert_eq!(rt.eval::<i64>("return N").unwrap(), 2);
        assert_eq!(rt.eval::<(f64, f64)>("return P[1].x, P[2].z").unwrap(), (1.0, 6.0));
        assert!(rt.eval::<()>("Path('made_up_route'):remove('x')").is_err());
    }
}
