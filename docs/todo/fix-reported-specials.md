# Probes, called ships and the shortage voice

## Needs your check

- [?] [Roots] Use a probe special: a probe leaves the ship's stern, flies straight ahead and lifts the fog on its way; it is drawn and the launcher is heard.
- [?] [FO3 FO4 Roots] Call ships with a replacement weapon that goes through a hidden helper: they belong to you and have the race of the station that called them (voices, crew colour, assimilation), not their own class's. Read from the hooks, static; not compared with a running original.
- [?] [A2 FO3 FO4 Roots] Queue a ship you cannot pay: the shortage is said once, and once more for each further order.

## Follow-ups

- [ ] [A2 FO3 FO4 Roots] A released probe flies along its launcher node's own direction in the original; STA64 reads the nodes' places only and takes the ship's front (INTERIM, `release_probe` in `sta_sim` `specials/probe.rs`).
- [ ] [A2 FO3 FO4 Roots] A special `minelayer` releases any ordnance class in the original; STA64 knows mines and probes.
- [ ] [A1] The Armada I executable has the probe ordnance and the mine launcher too; what they do there is not read.
- [ ] [A2 FO3 FO4 Roots] How long a computer line waits for its turn is STA64's own (`EventGate::WAIT_LIMIT`); the original drops an ordinary line after a shorter wait and keeps an important one (read from the executable, static).
