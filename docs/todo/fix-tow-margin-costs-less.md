# Ships that tow or cloak do not cut across a nebula from its margin (PR #3030)

## Follow-ups

- [ ] Known limit: a tow or a cloak that starts in the middle of a group move (the group move mode) may cross a nebula that ends it once. The followers keep the points stored when the move was ordered, and one that lies in such a nebula is flown to. Leaving those points out needs a mark that tells them from the points that file the group past a solid and from queued goals.
- [ ] A group move at warp to one place, with moves queued behind it to another and back to the first: followers pass the first place at warp, because the last point of their course near the destination counts as their place. It needs the same mark for queued goals.
- [ ] Which point of its course counts as a follower's place at the destination (the end of its warp in a group move) is judged by the distance of the slots from the leader, without the centre of the layout a formation from the content is moved by. With such a formation the place may not be found, and the warp then ends before each point.
