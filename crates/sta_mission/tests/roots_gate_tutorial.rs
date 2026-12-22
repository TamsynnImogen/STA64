//! #1791, install-gated (`STA64_TEST_ROOTS_INSTALL`, a Roots install; skips without it): the
//! Roots tutorial that teaches wormhole travel still completes its two gate objectives now that
//! Fleet Operations gates fly the stock Armada II entry and exit splines instead of setting a craft
//! down beside the partner.
//!
//! The mission is found by its shape, not by a name: the first Lua mission of the tutorial slot
//! whose map places exactly two gates (classes labelled `wormhole_obj` in the install's own
//! content). A plan
//! (`sta_mission::playthrough`) sends every craft of the human seat onto the gate nearest to it,
//! waits for the first objective, sends them back the same way and waits for the second. The
//! second objective is a position test round the gate the craft come out of, so it shows where
//! the exit spline puts them (see `sta_sim::wormholes::transit`).

use std::path::Path;
use std::sync::Arc;

use sta_mission::campaign::{CampaignBook, MissionHost, MissionScript, VfsHost};
use sta_mission::playthrough::{Config, play};

const WORMHOLE_CLASS: &str = "wormhole_obj";
/// The shell's tutorial slot (STA64's own menu identifier).
const TUTORIALS: &str = "tutorials";

/// The plan: two trips through the nearest gate, each waiting for the next objective. `GATES`
/// (the install's gate classes) is put in front of it at run time.
const PLAN: &str = r#"
local function gates()
  local out = {}
  for _, u in ipairs(VIEW.units) do if GATES[u.odf] then out[#out + 1] = u end end
  return out
end
local function complete(n)
  local o = objectives()[n]
  return o ~= nil and o.state == "Complete"
end
local function trip(n)
  local through = gates()
  for _, c in ipairs(units{ mine = true }) do
    local g = nearest(c, through)
    if g then move(c, g.x, g.z) end
  end
  note("trip " .. n)
end
wait_until(control, 120)
trip(1)
if wait_until(function() return complete(1) end, 240) then note("objective 1 complete") end
wait(2)
trip(2)
if wait_until(function() return complete(2) end, 240) then note("objective 2 complete") end
"#;

#[test]
fn the_roots_gate_tutorial_completes_both_trips_through_the_gates() {
    let Some(root) = std::env::var_os("STA64_TEST_ROOTS_INSTALL").filter(|v| !v.is_empty()) else {
        eprintln!("SKIP: set STA64_TEST_ROOTS_INSTALL (needs a Roots install)");
        return;
    };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).expect("mounts");
    let book = CampaignBook::load_vfs(&vfs);
    let host = VfsHost::load(Arc::new(vfs)).expect("content");
    let gate_classes: Vec<String> = host.content.units().filter(|u| u.class.0 == WORMHOLE_CLASS).map(|u| u.odf.clone()).collect();
    let campaign = book.campaign(TUTORIALS).expect("the install has tutorials");
    let found: Vec<usize> = campaign
        .missions
        .iter()
        .filter(|m| matches!(m.script, MissionScript::Lua { .. }))
        .filter(|m| {
            host.game_setup(campaign, m, 1).is_ok_and(|setup| {
                setup.map.objects.iter().filter(|o| gate_classes.iter().any(|c| c.eq_ignore_ascii_case(&o.odf))).count() == 2
            })
        })
        .map(|m| m.index)
        .collect();
    // The slot lists the tutorials first; later story missions on maps with a pair follow them.
    let index = *found.first().expect("a tutorial with a gate pair");
    let gates: Vec<String> = gate_classes.iter().map(|c| format!("[{c:?}] = true")).collect();
    let plan = format!("GATES = {{ {} }}\n{PLAN}", gates.join(", "));
    let run = play(&host, &book, TUTORIALS, index, &Config { ticks: 30 * 60 * 10, plan: Some(plan), seed: 1 }).expect("starts");
    let notes: Vec<(u64, &str)> = run.of("plan").map(|e| (e.tick, e.what.as_str())).collect();
    for e in run.events.iter().filter(|e| matches!(e.kind, "plan" | "plan-error" | "objective" | "error" | "raised")) {
        eprintln!("{:>6} {:<10} {}", e.tick, e.kind, e.what);
    }
    let at = |what: &str| notes.iter().find(|(_, w)| *w == what).map(|(t, _)| *t);
    let first = at("objective 1 complete").expect("the first trip completes the first objective");
    let second = at("objective 2 complete").expect("the trip back completes the second objective");
    assert!(at("trip 2").is_some_and(|t| t > first && second > t), "{notes:?}");
}
