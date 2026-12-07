//! Pending script edits and rejections correlated after host submission.

use std::collections::BTreeMap;

use sta_core::{EntityId, Fixed, PlayerId, Tick};
use sta_sim::SimEvent;
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::present::Presentation;

use super::Ctx;

struct Tracked {
    label: &'static str,
    edit: Edit,
    submitted: Option<Tick>,
}

#[derive(Clone, Copy)]
pub(super) enum WarpEdit {
    Unit(EntityId, Option<Fixed>),
    ResetAll,
}

impl WarpEdit {
    pub(super) fn from_command(command: &Command) -> Option<Self> {
        if command.player != PlayerId::SCRIPT {
            return None;
        }
        match &command.kind {
            CommandKind::Edit(Edit::WarpSpeed(id, speed)) => Some(Self::Unit(*id, *speed)),
            CommandKind::Edit(Edit::Present(Presentation::Cineractive { on: false, .. })) => {
                Some(Self::ResetAll)
            }
            _ => None,
        }
    }

    pub(super) fn speed_for(self, id: EntityId) -> Option<Option<Fixed>> {
        match self {
            Self::Unit(who, speed) if who == id => Some(speed),
            Self::ResetAll => Some(None),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Store {
    tracked: BTreeMap<u32, Tracked>,
    warp: BTreeMap<u32, (Tick, WarpEdit)>,
}

pub(super) fn queue(ctx: &mut Ctx, label: &'static str, edit: Edit) -> mlua::Result<()> {
    let seq = ctx
        .try_push(PlayerId::SCRIPT, CommandKind::Edit(edit.clone()))
        .map_err(mlua::Error::runtime)?;
    ctx.edit_feedback.tracked.insert(
        seq,
        Tracked {
            label,
            edit,
            submitted: None,
        },
    );
    Ok(())
}

impl Store {
    /// The latest impulse-speed edit the host has taken but the sim has not settled for `id`:
    /// `Some(None)` is a reset, `Some(Some(v))` a set.
    pub(super) fn pending_impulse(&self, id: sta_core::EntityId) -> Option<Option<sta_core::Fixed>> {
        self.tracked.values().rev().find_map(|t| match &t.edit {
            Edit::MaxSpeed(who, to) if *who == id && t.submitted.is_some() => Some(*to),
            _ => None,
        })
    }

    /// The latest alert edit the host has taken but the sim has not settled for `id`.
    pub(super) fn pending_alert(&self, id: sta_core::EntityId) -> Option<sta_sim::command::AlertState> {
        self.tracked.values().rev().find_map(|t| match &t.edit {
            Edit::Alert(who, s) if *who == id && t.submitted.is_some() => Some(*s),
            _ => None,
        })
    }

    /// A submitted set or reset that has yet to appear in the view.
    pub(super) fn pending_warp(&self, id: EntityId, tick: Tick) -> Option<Option<Fixed>> {
        self.warp.values().rev().filter(|(submitted, _)| tick <= *submitted)
            .find_map(|(_, edit)| edit.speed_for(id))
    }

    /// Read a script-authored flag assignment before the host applies it.
    pub(super) fn pending_a1_flag(&self, id: u32) -> Option<EntityId> {
        use sta_sim::a1_hero_flags::Edit as FlagEdit;
        self.tracked.values().rev().find_map(|tracked| match &tracked.edit {
            Edit::A1HeroFlag(FlagEdit::Create { id: flag, carrier, .. }
                | FlagEdit::Transfer { id: flag, destination: carrier }) if *flag == id => Some(*carrier),
            _ => None,
        })
    }

    pub(super) fn submit(&mut self, commands: &[Command], tick: Tick) {
        for command in commands {
            if let Some(edit) = WarpEdit::from_command(command) {
                self.warp.insert(command.seq, (tick, edit));
            }
            if command.player == PlayerId::SCRIPT
                && let Some(tracked) = self.tracked.get_mut(&command.seq)
                && matches!(&command.kind, CommandKind::Edit(edit) if *edit == tracked.edit)
            {
                tracked.submitted = Some(tick);
            }
        }
    }

    pub(super) fn process(&mut self, tick: Tick, events: &[SimEvent]) -> Vec<(&'static str, String)> {
        self.warp.retain(|_, (submitted, _)| tick <= *submitted);
        let settled: Vec<_> = self
            .tracked
            .iter()
            .filter_map(|(&seq, tracked)| tracked.submitted.filter(|&at| tick > at).map(|_| seq))
            .collect();
        let mut failures = Vec::new();
        for seq in settled {
            let tracked = self.tracked.remove(&seq).expect("listed tracked edit");
            if events.iter().any(|event| {
                matches!(event,
                SimEvent::Rejected { player: PlayerId::SCRIPT, seq: rejected } if *rejected == seq)
            }) {
                failures.push((
                    tracked.label,
                    format!(
                        "{}: simulation rejected SCRIPT seq {} {:?}",
                        tracked.label, seq, tracked.edit
                    ),
                ));
            }
        }
        failures
    }
}

pub(super) fn process(ctx: &mut Ctx) -> Vec<String> {
    let failures = ctx.edit_feedback.process(ctx.view.tick, &ctx.events);
    for &(label, _) in &failures {
        ctx.unsupported(&format!("{label}: simulation rejected edit"));
    }
    failures.into_iter().map(|(_, message)| message).collect()
}
