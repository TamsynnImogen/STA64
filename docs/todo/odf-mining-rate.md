# Follow-ups from `miningRate` live-shot tail behaviour

- [ ] A mining shot should keep the node it was fired at until its life ends; STA64's live shots credit from the freighter's current node (wrong after a redirect mid-shot) and are cut when the node is cleared by `drop_nodes` or a no-node dock run. Store the node per shot (new snapshot data).
