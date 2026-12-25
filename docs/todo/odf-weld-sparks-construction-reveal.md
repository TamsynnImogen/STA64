# Welding sparks and construction reveal follow each game (PR #2038)

## Needs your check

- [?] Construction reveal: the order and pace of a station's and a yard ship's faces against the original in stock Armada II and Fleet Operations (delay, first faces, the sparks along them); bench checklist #1772.
- [?] Construction reveal, Armada I: the renderer's use of the face limit is inferred from the shared effect code, not traced; bench checklist #1772.
- [?] Construction reveal, Fleet Operations hooks: whether the hooks' replacement of the bump-mapped mesh path still honours the face limit is not traced (it matters only for meshes on that path); bench checklist #1772.
- [?] Spark size, Armada I: Bench (#1772), Armada I: compare weld spark size on a unit whose selection radius and model sphere differ, to tell whether sparks follow the plain model sphere or a fitted ellipsoid.

## Follow-ups

- [x] Construction reveal: the elapsed time is STA64's progress times the definition's build time; the original passes the producer's own build time, which build-speed modifiers may change. (done in #2522: `render/construction.rs` `sync_reveal` takes the producer's own duration once the weld or yard row names the build, the definition's time before that)
- [ ] Construction reveal: sprites, emitters and lights of a model under construction stay hidden until it completes; the original draws them with the revealed hull once any face shows.
- [x] Construction reveal: STA64 shows the level of detail with the most faces, the original's reveal counts its first level; they differ only in a model whose first level is not its richest. (accepted: Differs only for unusual model detail levels)
- [x] Worker bees under the face-limit reveal aim at the centres of the latest revealed faces (STA64's own); the original picks a random face among the revealed ones (the first few before any is revealed). (accepted: Original picks random face so exact match impossible)
- [ ] Deconstruction (recycling) runs the reveal backwards from the whole model in the original; STA64 does not draw it.
