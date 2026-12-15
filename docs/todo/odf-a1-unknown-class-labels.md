# Armada I profile: unknown class labels create no object (PR #2070)

## Follow-ups

- [x] Armada I weapon, ordnance and explosion class labels: the general rule covers objects only (files STA64 classifies as units). Armada I looks weapon, ordnance and explosion labels up in registries of their own and creates nothing for a missing one; STA64 still classifies a weapon by `wpnName` or its weapon class list in every profile (read from the executable, static; the per-registry lists are not yet extracted in full). (accepted: weapon/ordnance class label lookup differs only for missing registry entries; edge)
