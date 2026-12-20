# PR #2366: Testbed: restore flight in five legacy-profile scenarios

Evidence grade: Guide p. 354, Physics Configuration. The Armada II reader in sta_content/src/unit.rs and synthetic simulation tests establish the fixture requirement. Visual comparison pending.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Testbed child physics and combatSpeed | AssetVersions 20000 and 40000 | inherited Native flight files immobilised constructors | inherit motion settings and add smooth flight and positive combat speeds in the five affected children | allow the research, AI and production scenarios to move craft without changing stock rules |
