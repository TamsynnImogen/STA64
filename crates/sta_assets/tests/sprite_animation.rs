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
