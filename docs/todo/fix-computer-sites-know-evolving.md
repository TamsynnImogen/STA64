# Computer players and craft that turn into stations (fix/computer-sites-know-evolving)

- [ ] A craft that is turning into a station changes its owner only by boarding (`combat/boarding.rs` takes its build queue first). A mission script's or a special weapon's change of owner is refused, because `production/transfer.rs` lets only stations and yards carry a queue over. What the originals do with such a craft is not read.
