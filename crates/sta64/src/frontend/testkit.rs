//! What more than one of the front end's test modules uses.

/// Two sides; the second may not play Capture the Flag.
pub(crate) fn races_barring_one() -> sta_content::Races {
    sta_content::Races::load_with_profile(sta_content::Profile::Sta2Classic, &mut |name, version| {
        let text = match name.trim_end_matches(".odf") {
            "races" => "numberOfRaces=2\nrace0=free\nrace1=barred",
            "free" => "name=free\ninstantActionSlot=0",
            "barred" => "name=barred\ninstantActionSlot=1\ncanPlayCaptureTheFlag=0",
            _ => return None,
        };
        (version == 0).then(|| text.into())
    }).0
}
