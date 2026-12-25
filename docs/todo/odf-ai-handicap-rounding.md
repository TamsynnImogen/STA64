# AI handicap rounding: follow-ups

## Follow-ups

- [ ] Fleet Operations hooks' recycle time of a computer team's craft: the hooks multiply the recycle seconds, the AI build-time slider and the level's speed handicap in an x87 register and store a single once; STA64 scales its fixed-point recycle ticks by the exact slider-handicap product instead, which can differ by a tick. Move the hook recycle base to single-precision seconds and round it with `sta_content::build_time::extended_product`.
