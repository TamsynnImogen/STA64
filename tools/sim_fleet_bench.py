#!/usr/bin/env python3
"""Run the fleet-battle bench scenes through `sim_ticks` and record or compare the results.

The scenes (`bench/scenes/fleet-<profile>-<ships a side>.ini`) need the player's own
installs, so this runs on a developer machine, not in CI. Each scene runs `--repeat`
times; the run with the median mean tick time is kept, which steadies the numbers
against a busy machine. Allocation counts and the final digest do not vary between
runs of one build, so they are compared exactly; times are compared with a tolerance.

    tools/agent-cargo build --release -p sta_bench --example sim_ticks
    python3 tools/sim_fleet_bench.py run --a2 <root> --a1 <root> --fo <root> --out base.json
    # ... change, rebuild ...
    python3 tools/sim_fleet_bench.py run ... --out new.json
    python3 tools/sim_fleet_bench.py compare base.json new.json [--tolerance 0.10]

`compare` exits 1 when a scene's digest changed (the change is not exact), or when its
mean tick time or steady allocations per tick rose by more than the tolerance.
See docs/TESTBENCH.md, "Fleet scenes".
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCENES = ROOT / "bench" / "scenes"
# Which install (and mod) each scene family mounts.
FAMILIES = {
    "a1": ("a1", None),
    "a2": ("a2", None),
    "fo4": ("fo", "Fleet Ops 4.0"),
}


def run_one(sim_ticks, scene, ticks, install, mod_name):
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "r.json"
        cmd = [str(sim_ticks), "scene", str(scene), str(ticks), "--install", install, "--json", str(out)]
        if mod_name:
            cmd += ["--mod", mod_name]
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)
        return json.loads(out.read_text())


def cmd_run(args):
    sim_ticks = Path(args.sim_ticks)
    if not sim_ticks.exists():
        sys.exit(f"{sim_ticks} missing: build it with tools/agent-cargo build --release -p sta_bench --example sim_ticks")
    installs = {"a1": args.a1, "a2": args.a2, "fo": args.fo}
    results = {}
    for scene in sorted(SCENES.glob("fleet-*.ini")):
        family = scene.stem.split("-")[1]
        install_key, mod_name = FAMILIES[family]
        install = installs[install_key]
        if not install:
            continue
        runs = [run_one(sim_ticks, scene, args.ticks, install, mod_name) for _ in range(args.repeat)]
        runs.sort(key=lambda r: r["mean_ms"])
        kept = runs[len(runs) // 2]
        results[scene.stem] = kept
        print(f"{scene.stem:16} mean {kept['mean_ms']:.3f} ms  p95 {kept['p95_ms']:.3f}  first {kept['first_tick_ms']:.2f}"
              f"  load {kept['load_ms']:.0f} ms  allocs/tick {kept['steady_allocs_per_tick']:.1f}"
              f"  peak {kept['peak_rss_kib']} KiB  digest {kept['final_digest']}")
    Path(args.out).write_text(json.dumps({"ticks": args.ticks, "scenes": results}, indent=2, sort_keys=True))


def cmd_compare(args):
    base = json.loads(Path(args.base).read_text())["scenes"]
    new = json.loads(Path(args.new).read_text())["scenes"]
    failed = False
    for name in sorted(base.keys() & new.keys()):
        b, n = base[name], new[name]
        notes = []
        if b["final_digest"] != n["final_digest"]:
            notes.append("DIGEST CHANGED")
        for key, label in (("mean_ms", "mean"), ("steady_allocs_per_tick", "allocs/tick")):
            if b[key] > 0 and n[key] > b[key] * (1 + args.tolerance):
                notes.append(f"{label} worse")
        failed |= bool(notes)
        change = lambda k: (n[k] - b[k]) / b[k] * 100 if b[k] else 0.0
        print(f"{name:16} mean {b['mean_ms']:.3f} -> {n['mean_ms']:.3f} ms ({change('mean_ms'):+.1f}%)"
              f"  allocs/tick {b['steady_allocs_per_tick']:.1f} -> {n['steady_allocs_per_tick']:.1f}"
              f" ({change('steady_allocs_per_tick'):+.1f}%)  {' '.join(notes) or 'ok'}")
    sys.exit(1 if failed else 0)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--sim-ticks", default=str(ROOT / "target" / "release" / "examples" / "sim_ticks"))
    r.add_argument("--a1", default=os.environ.get("STA64_A1_ROOT"), help="Armada I install (or STA64_A1_ROOT)")
    r.add_argument("--a2", default=os.environ.get("STA64_A2_ROOT"), help="Armada II install (or STA64_A2_ROOT)")
    r.add_argument("--fo", default=os.environ.get("STA64_FO_ROOT"), help="Fleet Operations install (or STA64_FO_ROOT)")
    r.add_argument("--ticks", type=int, default=3000)
    r.add_argument("--repeat", type=int, default=3)
    r.add_argument("--out", required=True)
    c = sub.add_parser("compare")
    c.add_argument("base")
    c.add_argument("new")
    c.add_argument("--tolerance", type=float, default=0.10)
    args = p.parse_args()
    {"run": cmd_run, "compare": cmd_compare}[args.cmd](args)


if __name__ == "__main__":
    main()
