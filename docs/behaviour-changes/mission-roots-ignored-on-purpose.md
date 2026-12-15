# PR #2058: Roots loader calls that do nothing in the original are ignored on purpose

Evidence grade: read from the loader source / read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `entity.type`, `CargoShip.dropping`, `Explosion.soundPlayed` (Roots) | all | Counted as unsupported stub fields | Read nil, uncounted (a stored value still reads back) | Engine-internal or non-loader names the loader answers nil for |
| `Debug.debugDraw`, `createConsole`, `circle`, `connect`, `disconnect` (Roots) | all | Counted as unsupported stubs | Accepted, no effect, uncounted | Developer tooling and remote debugger; no network for mission Lua (D13) |
| `Debug.getKeyState` (Roots) | all | Counted stub | Answers false, uncounted | Raw OS key poll would desync multiplayer |
| fleet `ProcessFleetAI` (Armada II family) | all | Counted stub | Accepted, no effect, uncounted | The engine runs the fleet step per AI tick itself |
| fleet `GetFactory`, `GetDebugString` (Armada II family) | all | Counted stubs | Accepted, answer nothing, uncounted | Engine plumbing (save/load factory, debug text) |
| fleet `SplitDamage` (Armada II family) | all | Counted stub | Answers false, uncounted | The original's answer for a fleet with no ships |
| `Debug.<unknown key>` (Roots) | all | Read nil silently | Counted as unsupported | Calls to be bound later stay visible |
