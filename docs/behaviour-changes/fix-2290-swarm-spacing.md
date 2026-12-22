# PR #2452: Keep ambient craft apart through visits, returns and construction

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `swarm#Separation` and scaled member sizes | Armada II family, Native | A short list of neighbours influenced steering. Stopped members could occupy the same position | All pairs in the definition share the correction, with three passes through 16 members, two through 64, then one | A2FOSwarmSystem reduces the pass count as groups grow |
| `AvoidHost`, `HostClearance`, radius and speed | Same | Hull checks assumed an origin-centred host and could lose the approach direction | Use the model centre, slide at first contact and sample each new leg's speed. Only roaming stays within the outer limit | The extension tests the motion segment against scaled bounds, including the endpoint before starting a dwell |
| Interaction, return and point capacity | Same | A return released immediately. A held member could snap back onto a shared point | Reserve through approach and dwell. Carry the separated member by the point's motion. Release on loss or departure, then roam | The two kinds of point have independent occupancy and different waits |
| Incomplete hosts | Same | Traffic inherited visibility before the host was finished | Start hidden, then inherit visibility at completion | Use the existing construction decoration lifecycle and follow the host under shroud |
