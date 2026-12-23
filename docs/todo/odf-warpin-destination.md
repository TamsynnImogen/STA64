# warpIn destination: the weapon's last point (odf/warpin-destination)

## Follow-ups

- [ ] `warpIn`, computer owner with no point: the original sends the results to the computer side's most recently founded base site (height zero; a planet base site sits off the planet by its radius plus `PLANET_BASE_BUILD_BUFFER` at a random angle; Roots, executable, static). STA64's computer players keep no founded base site the simulation could read deterministically, so the results go to the owner. Needs a `sta_ai` seam: the computer side reports its latest founded base site into the simulation (a command or a sim-held record), then `replacement`'s `warp_goal` reads it.
- [ ] `warpIn`, the 3.x and Evolution hooks: the computer-owner step was read earlier as the side's target point and the point memory is inferred from the shared weapon trigger; re-read both hooks against the Roots reading.
- [ ] `warpIn`, a refused order at a point (weapon not ready, energy short in 3.x and Evolution): STA64 records the point once the order reaches the weapon; whether the original's trigger runs for an order the weapon then refuses is not read.
