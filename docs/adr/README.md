# Architecture decision records

One file per decision (or per set of decisions signed off together). An
accepted ADR is binding on agent and human work in the area it covers.
When an ADR is needed at all, and when a quick experiment is enough, is
stated in AGENTS.md, "Decisions: ADRs and experiments".

| ADR | Decides | Status | Date |
|---|---|---|---|
| [0001](0001-engine-choice.md) | Bevy for the client; simulation, formats and tools independent of it | accepted (foundational) | 2026-11-07 |
| [0002](0002-deterministic-simulation.md) | Deterministic simulation rules | accepted (foundational) | 2026-11-07 |
| [0003](0003-clean-room-content-policy.md) | No game content, converted content or research in the repository or a release | accepted | 2026-11-07, extended 2026-11-13; amended 2026-12-24 |
| [0004](0004-modding-v1.md) | Modding v1, D1 to D13 (formerly `docs/MODDING_DECISIONS.md`) | accepted | 2026-11-11, amended 2026-11-12 and 2026-12-24 |
| [0005](0005-network-after-net-01.md) | Network model after NET-01, N1 to N6 (formerly `docs/NET_DECISIONS.md`) | accepted | 2026-11-12 |
| [0006](0006-fo-profile-detection-order.md) | Profile detection order for Fleet Operations installs | accepted | 2026-11-12, amended 2026-12-03 and 2026-12-24 |
| [0007](0007-ui-text-and-icons.md) | UI text, markup and icon formats, T1 to T8 | accepted | 2026-11-13, accepted 2026-12-24 |
| [0008](0008-stock-hud-aspect.md) | Stock HUD on windows wider or narrower than its layout sheet, H1 to H7 | accepted | 2026-11-14, accepted 2026-12-24 |
| [0009](0009-sprite-colours-in-a-storage-buffer.md) | Sprite colour and fade in a storage buffer instead of per-node materials, S1 to S6 | accepted | 2026-11-20, S2 and S3 amended 2026-11-23, accepted 2026-12-24 |
| [0010](0010-save-and-load.md) | Save and load: compatibility, container, mission script state, scope of v1, mission saves by re-run, script save calls, mission-made overrides as sim state, V1 to V10 | accepted | 2026-11-27, extended 2026-12-15, accepted 2026-12-24 |
| [0011](0011-group-movement.md) | Group movement: formations per base game, pace by the slowest member, one route per group, G1 to G15 | accepted | 2026-11-27, amended and cut to its decisions 2026-12-25 |
| [0012](0012-vendored-patched-lua.md) | A vendored, patched Lua for reproducible mission scripts, L1 to L3 | accepted | 2026-11-27, accepted 2026-12-24 |
| [0013](0013-presentation-as-data.md) | Presentation is data (style keys, a presentation ODF, layout ODFs, no player look setting); Armada II Refit is a separate mod, P1 to P12; proposes amendments to 0004 D11, D12 and 0008 H5 | proposed | 2026-12-13 |
| [0014](0014-desktop-maintenance.md) | Desktop maintenance, updates from GitHub Releases, optional mod update metadata | accepted | 2026-12-14, amended and accepted 2026-12-24 |
| [0015](0015-enforced-simulation-determinism.md) | Enforcing ADR 0002 mechanically: clippy rules per simulation crate, constants as `Fixed`, a mission golden scenario, E1 to E7 | proposed | 2026-12-17 |
| [0016](0016-split-the-sta64-crate.md) | Splitting `sta64` into `sta64_shared`, `sta64_render`, `sta64_ui` and `sta64`, if a throwaway trial meets fixed numbers, K1 to K9 | accepted | 2026-12-17, amended and accepted 2026-12-24, K5, K6 and K8 amended 2026-12-25 |
| [0017](0017-simulation-state-and-profile-rules.md) | Rules per game in one place per subject, and a CI guard against new scattered game checks, R4 to R10 and R12 | accepted | 2026-12-17, cut to its rules half and accepted 2026-12-24, R10 amended after the client split |
| [0018](0018-client-engine-boundaries.md) | Client policy, Bevy adapters and incremental migration gates, B1 to B3 | proposed | 2026-12-21 |

ADR 0007 was merged as `0001-ui-text-and-icons.md` by mistake (PR #663) and
renumbered on 2026-11-14; its text is unchanged.

ADRs 0001 to 0006 were moved here on 2026-11-13 from the documents that held
them. The decision text was moved unchanged; only the form is new. Where the
source recorded no reason, alternative or approver, the ADR says "not
recorded" instead of supplying one.

## Rules

- **Numbers** are four digits, in order of decision date, never reused. A new
  ADR takes the next free number; check open pull requests for one already
  taken.
- **Decision ids inside an ADR** (D1 to D13, N1 to N6, T1 to T8, H1 to H7, V1 to V10, G1 to G15, L1 to L3, P1 to P12, E1 to E7, K1 to K9, R4 to R10 and R12, B1 to B3) are stable
  and are what issues, pull requests and code comments cite (`Implements D7`).
- **Status** is one of: proposed, accepted, superseded by ADR NNNN. A proposed
  ADR binds nothing. Merging the pull request that proposes or changes an ADR is
  the approval; no separate review, comment or follow-up commit is needed.
- **Changing an accepted ADR:** as the ADR itself says. Where it says nothing,
  through a pull request that edits it, states which decision changes and why,
  and leaves a dated amendment note
  under the decision (as D5 and D10 of ADR 0004 do). A decision that is
  replaced is marked "Superseded by ..." and kept.
- **Content rules of the repository apply** (ADR 0003): the rule, the data
  keys and the evidence grade in a line or two; no research write-ups,
  measurement tables or game content.

## Layout

```markdown
# ADR NNNN: <title>

- **Status:** proposed | accepted | superseded by ADR NNNN
- **Date:** YYYY-MM-DD
- **Deciders:** who decided, and the pull request whose merge accepts it
- **Relates to:** other ADRs, documents, WORKPLAN packages

## Context
## Decision
## Alternatives considered
## Consequences
## Open questions
```
