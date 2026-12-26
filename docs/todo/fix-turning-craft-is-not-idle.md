# A craft that turns into its station is not idle (fix/turning-craft-is-not-idle)

- [x] Armada II family: what the original's retreat check reads for a craft whose class has no shield system. The system starts switched off there too, so STA64 reads "lost to damage" and sends an undamaged idle craft home once; whether the original does is not read. (done: it reads neither the switch nor the hit points; see `docs/behaviour-changes/fix-no-shield-system-is-not-lost.md`)
