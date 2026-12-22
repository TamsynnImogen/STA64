# Follow-ups from the map-depth pitch pair on the client and AI side

- [?] [A2 FO3 FO4 Roots] The mission start camera's look height (`StartCamera::look_y`, the middle of the plain pair read from the header) is not known to follow the map depth; the executable's terrain bounds do, but the start camera's source of that height was not traced. Left on the plain pair.
- [?] [A2 FO3 FO4 Roots] `StartCamera::from_cfg` and `OverviewCfg::height_bounds` keep Armada I's 0 and 80 where the header omits the plain pair (look height, Armada I and STA64's own content); the Armada II family's own default there is not applied to the start camera.
