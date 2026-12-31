//! A2 calls with no sim seam behind them that converted missions make at
//! start-up and during intros (LUA-11): global switches, the culling distance,
//! sound muting, the background geometry, the fade removal and team relations
//! (the resource writes are in `resource_calls`, LUA-22). Each validates its arguments by
//! the DLL's signature (read from the executable, static: the decorated names), retains the request as a
//! `Presentation::Call` (`SetObjectCullingDistance`, `RestoreObjectCullingDistance` and
//! `SetClippingDistance` are consumed by the client's view limits, `render::cull::ScriptView`:
//! presentation state, not simulation state) and, for the ones that change
//! game state, is counted in `unsupported()`; none raises. What each does in
//! the original is not measured; nothing here claims an effect.

use mlua::{Lua, MultiValue, ObjectLike, Table, Value};
use sta_sim::present::Arg;

use super::native_camera::{arity, boolean, number, submit, text};
use crate::api::{Shared, ai_switch};

/// One argument by its signature letter: `n` float, `b` bool, `s` string,
/// `i` signed 32-bit integer.
fn arg(name: &str, kind: char, v: &Value) -> mlua::Result<Arg> {
    match kind {
        'n' => number(name, v),
        'b' => boolean(name, v),
        's' => text(name, v),
        _ => match v {
            Value::Integer(n) if i32::try_from(*n).is_ok() => Ok(Arg::Int(*n)),
            Value::Number(n) if n.fract() == 0.0 && n.abs() < 2_147_483_648.0 => Ok(Arg::Int(*n as i64)),
            _ => Err(mlua::Error::runtime(format!("A2.{name} requires a signed 32-bit integer"))),
        },
    }
}

/// Keep a presentation request in the command stream.
fn call(lua: &Lua, ctx: &Shared, table: &Table, name: &'static str, sig: &'static str) -> mlua::Result<()> {
    let c = ctx.clone();
    table.set(
        name,
        lua.create_function(move |_, args: MultiValue| {
            arity(name, &args, sig.len())?;
            let args = sig.chars().zip(args.iter()).map(|(k, v)| arg(name, k, v)).collect::<mlua::Result<Vec<_>>>()?;
            submit(&c, name, args)
        })?,
    )
}

/// `MessageDisplay_Set_Text_From_File(name)`: the text file's first line is the message's title, the rest its
/// body; a text that is not empty shows the message, an empty one shows nothing (read from the executable,
/// static). The presentation call carries both texts, so a client needs no file. A file that is not there is
/// counted as unsupported, as for the objectives.
fn message_display(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    const NAME: &str = "MessageDisplay_Set_Text_From_File";
    let c = ctx.clone();
    table.set(
        "MessageDisplay_Set_Text_From_File",
        lua.create_function(move |_, args: MultiValue| {
            arity(NAME, &args, 1)?;
            let Arg::Text(file) = text(NAME, &args[0])? else { unreachable!() };
            let Some((_, bytes)) = crate::api::objectives::read_text(&c, "A2.MessageDisplay_Set_Text_From_File", &file)? else {
                c.borrow_mut().unsupported("A2.MessageDisplay_Set_Text_From_File");
                return Ok(());
            };
            let whole = sta_content::strings::decode_text(&bytes).replace("\r\n", "\n");
            if whole.is_empty() {
                return Ok(());
            }
            let (title, body) = whole.split_once('\n').unwrap_or((&whole, ""));
            submit(&c, NAME, vec![Arg::Text(title.to_owned()), Arg::Text(body.trim_end().to_owned())])
        })?,
    )
}

/// Both switches start enabled and change neutral dispatch or salvage.
fn ferengi_switches(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    use sta_sim::command::{Edit, MissionSwitch};
    for (name, label, which) in [
        ("FerengiCanSteal", "A2.FerengiCanSteal", MissionSwitch::FerengiSteal),
        ("FerengiCanTrade", "A2.FerengiCanTrade", MissionSwitch::FerengiTrade),
    ] {
        let c = ctx.clone();
        table.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                arity(name, &args, 1)?;
                let on = matches!(boolean(name, &args[0])?, Arg::Bool(true));
                crate::api::edit_feedback::queue(&mut c.borrow_mut(), label, Edit::MissionSwitch(which, on))
            })?,
        )?;
    }
    Ok(())
}

/// The AI switches (LUA-20): validated by the DLL's signature and retained as a presentation call
/// like the others here, and queued as one request each for the host's AI hub
/// (`api::ai_switch`; unlike the calls above they are not counted as unsupported).
fn ai_switches(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    type Effect = fn(&mut crate::api::Ctx, &[Arg]);
    let switches: [(&'static str, &'static str, Effect); 7] = [
        ("DisableAllAITeams", "", |c, _| ai_switch::enable_all(c, false)),
        ("EnableAllAITeams", "", |c, _| ai_switch::enable_all(c, true)),
        ("EnableTeam", "i", |c, a| ai_switch::enable(c, team_arg(c, a), true)),
        ("DisableTeam", "i", |c, a| ai_switch::enable(c, team_arg(c, a), false)),
        ("SetIsAITeam", "ib", |c, a| {
            let team = team_arg(c, a);
            ai_switch::set_is_ai(c, "A2.SetIsAITeam", team, matches!(a.get(1), Some(Arg::Bool(true))));
        }),
        ("ResetStrategyCycle", "", |c, _| ai_switch::replan(c)),
        ("SetTeamDistressCallRange", "in", |c, a| {
            if let (Some(team), Some(Arg::Num(range))) = (team_arg(c, a), a.get(1)) {
                c.ai_requests.push(sta_ai::AiRequest::DistressRange(team, *range));
            }
        }),
    ];
    for (name, sig, effect) in switches {
        let c = ctx.clone();
        table.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                arity(name, &args, sig.len())?;
                let args = sig.chars().zip(args.iter()).map(|(k, v)| arg(name, k, v)).collect::<mlua::Result<Vec<_>>>()?;
                submit(&c, name, args.clone())?;
                effect(&mut c.borrow_mut(), &args);
                Ok(())
            })?,
        )?;
    }
    Ok(())
}

fn team_arg(c: &crate::api::Ctx, a: &[Arg]) -> Option<sta_core::PlayerId> {
    match a.first() {
        Some(Arg::Int(n)) => ai_switch::seat(c, *n),
        _ => None,
    }
}

fn special_weapon_policy(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    use sta_sim::command::{Edit, SpecialWeaponPolicy};
    for (name, kind) in [("SetSpecialWeaponAttackInterval", 'n'), ("AllowMultipleSpecialWeaponFire", 'b')] {
        let c = ctx.clone();
        table.set(name, lua.create_function(move |_, args: MultiValue| {
            arity(name, &args, 2)?;
            let seat = arg(name, 'i', &args[0])?;
            let policy = match arg(name, kind, &args[1])? {
                Arg::Num(value) => SpecialWeaponPolicy::Interval(value),
                Arg::Bool(value) => SpecialWeaponPolicy::AllowMultiple(value),
                _ => unreachable!("validated policy"),
            };
            let mut context = c.borrow_mut();
            if let Some(seat) = team_arg(&context, &[seat]) {
                let label = if kind == 'n' { "A2.SetSpecialWeaponAttackInterval" } else { "A2.AllowMultipleSpecialWeaponFire" };
                crate::api::edit_feedback::queue(&mut context, label, Edit::SpecialWeaponPolicy(seat, policy))?;
            }
            Ok(())
        })?)?;
    }
    Ok(())
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    call(lua, ctx, table, "MuteSounds", "n")?;
    call(lua, ctx, table, "Starfield_Load_Background_Geometry", "s")?;
    call(lua, ctx, table, "SetObjectCullingDistance", "n")?;
    call(lua, ctx, table, "RestoreObjectCullingDistance", "")?;
    // `ObstacleAvoidance` writes a flag that nothing reads (read from the executable, static: LUA-36),
    // so it is an accepted no-op, not a gap. A1's `ObstacleAvoidence` is read there and is not this call.
    call(lua, ctx, table, "ObstacleAvoidance", "b")?;
    // `PathPlanning`, `CollisionPrevention` and `AllowWarp` are sim edits now (`switch_calls`, LUA-41).
    ferengi_switches(lua, ctx, table)?;
    ai_switches(lua, ctx, table)?;
    special_weapon_policy(lua, ctx, table)?;
    call(lua, ctx, table, "SetClippingDistance", "n")?;
    message_display(lua, ctx, table)?;
    let c = ctx.clone();
    table.set("ClearShroud", lua.create_function(move |_, args: MultiValue| {
        arity("ClearShroud", &args, 0)?;
        crate::api::script_sight::clear_shroud(&mut c.borrow_mut());
        submit(&c, "ClearShroud", Vec::new())
    })?)?;
    let c = ctx.clone();
    table.set("EnableWormholeTravel", lua.create_function(move |_, args: MultiValue| {
        use sta_sim::command::{Edit, WormholeEdit};
        let name = "EnableWormholeTravel";
        arity(name, &args, 2)?;
        let team = arg(name, 'i', &args[0])?;
        let on = matches!(boolean(name, &args[1])?, Arg::Bool(true));
        let mut context = c.borrow_mut();
        if let Some(team) = team_arg(&context, &[team]) {
            let edit = Edit::Wormhole(WormholeEdit::Travel(team, on));
            crate::api::edit_feedback::queue(&mut context, "A2.EnableWormholeTravel", edit)?;
        }
        Ok(())
    })?)?;
    for (name, enabled) in [("DisableSave", false), ("EnableSave", true)] {
        let c = ctx.clone();
        table.set(name, lua.create_function(move |_, args: MultiValue| {
            arity(name, &args, 0)?;
            c.borrow_mut().save_enabled = enabled;
            Ok(())
        })?)?;
    }
    let c = ctx.clone();
    table.set("DisableChat", lua.create_function(move |_, args: MultiValue| {
        let name = "DisableChat";
        arity(name, &args, 1)?;
        let value = boolean(name, &args[0])?;
        let disabled = value == Arg::Bool(true);
        submit(&c, name, vec![value])?;
        c.borrow_mut().chat_disabled = disabled;
        Ok(())
    })?)?;
    let c = ctx.clone();
    table.set(
        "ShowTradesTo",
        lua.create_function(move |_, args: MultiValue| {
            const NAME: &str = "ShowTradesTo";
            arity(NAME, &args, 1)?;
            let Arg::Int(team) = arg(NAME, 'i', &args[0])? else { unreachable!() };
            // Native teams 2 through 8 have a panel. Any other number hides it.
            let to = (2..=8).contains(&team).then(|| sta_core::PlayerId((team - 1) as u8));
            crate::api::edit_feedback::queue(&mut c.borrow_mut(), "A2.ShowTradesTo", sta_sim::command::Edit::ShowTradesTo(to))
        })?,
    )?;
    let c = ctx.clone();
    table.set(
        "StopMovie",
        lua.create_function(move |_, args: MultiValue| {
            arity("StopMovie", &args, 0)?;
            c.borrow_mut()
                .try_push(sta_core::PlayerId::SCRIPT, sta_sim::command::CommandKind::Edit(sta_sim::command::Edit::Present(sta_sim::present::Presentation::StopMovie)))
                .map_err(|reason| mlua::Error::runtime(format!("A2.StopMovie: {reason}")))?;
            c.borrow_mut().playback.movie = false;
            Ok(())
        })?,
    )?;
    // The end of a cineractive: the same singleton `Cineractive.active` drives.
    table.set(
        "CineractiveEnd",
        lua.create_function(move |lua, args: MultiValue| {
            arity("CineractiveEnd", &args, 0)?;
            let singleton: mlua::AnyUserData = lua.globals().raw_get("Cineractive")?;
            singleton.set("active", false)?;
            Ok(())
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::api::MissionConfig;
    use crate::runtime::MissionRuntime;

    #[test]
    fn ferengi_switches_queue_edits_in_both_directions() {
        use sta_sim::command::{CommandKind, Edit, MissionSwitch};
        for (name, which) in [("FerengiCanSteal", MissionSwitch::FerengiSteal), ("FerengiCanTrade", MissionSwitch::FerengiTrade)] {
            let mut rt = MissionRuntime::from_source_with("s.lua", "", 1, MissionConfig::default());
            rt.eval::<()>(&format!("A2.{name}(false)")).unwrap();
            assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
            rt.eval::<()>(&format!("A2.{name}(true)")).unwrap();
            assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
            for bad in ["(0)", "()", "(false, false)"] {
                assert!(rt.eval::<()>(&format!("A2.{name}{bad}")).is_err(), "{name}{bad}");
            }
            let commands = rt.take_commands();
            assert_eq!(commands.len(), 2);
            assert_eq!(commands[0].kind, CommandKind::Edit(Edit::MissionSwitch(which, false)));
            assert_eq!(commands[1].kind, CommandKind::Edit(Edit::MissionSwitch(which, true)));
        }
    }

    #[test]
    fn a_message_text_file_becomes_a_title_and_a_body() {
        use sta_sim::command::{CommandKind, Edit};
        use sta_sim::present::{Arg, Presentation};
        let mut rt = MissionRuntime::load("missions/T.lua", 1, |path| match path {
            "missions/T.lua" => Some(b"-- synthetic fixture\n".to_vec()),
            "objectives/note.txt" => Some(b"A new order\r\nFirst line.\r\n\r\nLast line.\r\n".to_vec()),
            "objectives/empty.txt" => Some(Vec::new()),
            _ => None,
        });
        rt.eval::<()>("A2.MessageDisplay_Set_Text_From_File('note.txt'); A2.MessageDisplay_Set_Text_From_File('empty.txt')").unwrap();
        assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
        let commands = rt.take_commands();
        assert_eq!(commands.len(), 1, "an empty text shows nothing");
        let CommandKind::Edit(Edit::Present(Presentation::Call { name, args })) = &commands[0].kind else { panic!("{commands:?}") };
        assert_eq!(name, "A2.MessageDisplay_Set_Text_From_File");
        assert_eq!(args[..], [Arg::Text("A new order".into()), Arg::Text("First line.\n\nLast line.".into())]);
        rt.eval::<()>("A2.MessageDisplay_Set_Text_From_File('missing.txt')").unwrap();
        assert!(rt.take_commands().is_empty());
        assert_eq!(rt.unsupported().len(), 1, "a missing file is reported");
        for bad in ["()", "(3)", "('a', 'b')", "('../escape.txt')"] {
            assert!(rt.eval::<()>(&format!("A2.MessageDisplay_Set_Text_From_File{bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn calls_are_checked_by_signature_and_counted_when_they_change_state() {
        let mut rt = MissionRuntime::from_source_with("s.lua", "", 1, MissionConfig::default());
        rt.eval::<()>("A2.MuteSounds(5.0); A2.FadeRemove(); A2.ObstacleAvoidance(false); A2.SetRelation(1, 8, 2); A2.CineractiveEnd()")
            .unwrap();
        for bad in ["A2.MuteSounds()", "A2.ObstacleAvoidance(0)", "A2.SetRelation(1, 2)", "A2.Starfield_Load_Background_Geometry(3)"] {
            assert!(rt.eval::<()>(bad).is_err(), "{bad}");
        }
        // The cineractive end is the typed event, sent only when one was running (LUA-27: it resets speeds).
        assert_eq!(rt.take_commands().len(), 4, "every valid call retains its request");
        let counted: Vec<String> = rt.unsupported().into_iter().map(|(k, _)| k).collect();
        assert!(!counted.iter().any(|k| k.contains("ObstacleAvoidance")), "its flag is never read: not a gap (LUA-36)");
        rt.eval::<()>("A2.ClearShroud(); A2.ShowTradesTo(2); A2.ShowTradesTo(-1)").unwrap();
        let commands = rt.take_commands();
        assert_eq!(commands.len(), 3);
        use sta_sim::command::{CommandKind, Edit};
        assert_eq!(commands[1].kind, CommandKind::Edit(Edit::ShowTradesTo(Some(sta_core::PlayerId(1)))));
        assert_eq!(commands[2].kind, CommandKind::Edit(Edit::ShowTradesTo(None)));
        let counted: Vec<String> = rt.unsupported().into_iter().map(|(k, _)| k).collect();
        assert!(!counted.iter().any(|k| k.contains("A2.ClearShroud")));
        assert!(!counted.iter().any(|k| k.contains("A2.ShowTradesTo")));
        assert!(!counted.iter().any(|k| k.contains("SetRelation")), "SetRelation is a sim edit now");
        assert!(!counted.iter().any(|k| k.contains("MuteSounds")), "a presentation hint is not a gap");
    }
}
