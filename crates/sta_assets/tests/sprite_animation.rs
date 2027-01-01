//! Sprite table animations as `spr_anim` plays them, on tables written here.

use sta_assets::a2fmt::spr::SpriteTable;
use sta_assets::spr_anim::{self, Value};

/// A `v_offset` key is a whole number of texels of the reference *width*, as the engines scale it (read from the
/// executables, static): on a table twice as wide as high, 16 is a quarter, not a half.
#[test]
fn a_lone_vertical_offset_key_is_scaled_by_the_reference_width() {
    let table = SpriteTable::parse(b"sprite_table\n@referenceWidth=64\n@referenceHeight=32\n@animation drop\nv_offset 2 1 step\n@keyframes\n0 0\n0.5 16\n");
    let drop = table.animation("drop").unwrap();
    assert_eq!(spr_anim::value(drop, 0.75, spr_anim::LOOP), Some(Value::V(0.25)));
    assert_eq!(spr_anim::value(drop, 0.25, spr_anim::LOOP), Some(Value::V(0.0)));
}

/// A fade-out whose last key is a blank line stays at the colour it faded to, while it plays and after its end.
#[test]
fn a_fade_that_ends_on_a_blank_key_stays_where_it_ended() {
    let table = SpriteTable::parse(b"sprite_table\n@animation fade\ncolour 3 2 linear\n@keyframes\n0 (1,1,1)\n2 (0,0,0)\n\n");
    let fade = table.animation("fade").unwrap();
    assert_eq!(spr_anim::value(fade, 5.0, 0), Some(Value::Colour([0.0; 3])), "played once, after its end");
    let Some(Value::Colour(late)) = spr_anim::value(fade, 1.9, spr_anim::LOOP) else { panic!() };
    assert!(late.iter().all(|c| *c < 0.1), "{late:?}");
}
