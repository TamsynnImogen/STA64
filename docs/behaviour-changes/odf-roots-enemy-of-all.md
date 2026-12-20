# PR #2270: ODF: replacementEnemyOfAll, the enemy-of-all-unlike relation

Evidence grade: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementEnemyOfAll` (replacement weapon) | Fo3, FleetOps4, Fo4 | read and ignored: the new objects kept their seat's relations | each new object is an enemy of every player's object of another class, its own side's included, and not of its own class on any side, for automatic picks, answering an attacker, assists, automatic fire, the orders that pick their own targets and a guard's defence | every hook sets the engine's per-object enemy-of-all-unlike flag, which the engine's object relation reads before the team relation |
