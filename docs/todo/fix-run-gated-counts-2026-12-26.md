# The gated runner counts what it really checked (PR #2956)

## Follow-ups

- [ ] Move the tests of the light crates that still read `STA64_TEST_INSTALL` and `STA64_TEST_MOD` to `sta_testkit`, or let them print a `SKIP:` line when it is unset: about 60 places return silently, which outside `tools/run-gated` counts as passed. Then the runner no longer has to set the two variables.
- [ ] Armada I and II: `installed_rule_matches_the_data` (`sta_sim`, officers of a queued order) runs on the Fleet Operations family only; pick a pair the officer limit decides on in the others too.
- [ ] Armada I: a check that the crew at the start comes from the header (`installed_personnel_enters_the_actual_shared_start_view` checks the race's crew and skips there).
- [ ] Fleet Operations 3.2.7 and Evolution: `every_playable_race_speaks_with_its_own_voices` runs on Roots only; it takes the race's name from the voice tags, which these two spell differently or leave out.
