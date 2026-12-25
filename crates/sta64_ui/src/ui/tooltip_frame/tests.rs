//! The tooltip modes and the frame's layout, on authored numbers (no game's).
use super::*;

/// An authored frame sheet on a 1600 x 1200 canvas.
pub(crate) const FRAME_CFG: &str = "screenWidth = 1600\nscreenHeight = 1200\nframeLocation = 10 700 0 0\n\
    tooltipFrameBottomRect_0 = 0 0 100 10\ntooltipFrameBottomRect_1 = 100 0 100 10\n\
    tooltipFrameTopRect_0 = 0 0 100 10\ntooltipFrameTopRect_1 = 100 0 100 10\n\
    tooltipFrameLeftRect = 0 5 12 30\ntooltipFrameRightRect = 188 5 12 30\n";

fn keys(text: &str) -> Option<FrameKeys> {
    let (cfg, _) = sta_content::GuiCfg::parse("frame.cfg", text);
    FrameKeys::from_layout(&cfg.layout_auto())
}

fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_corners(Vec2::new(x, y), Vec2::new(x + w, y + h))
}

#[test]
fn the_help_button_steps_pointer_framed_off_and_round() {
    assert_eq!(TooltipMode::default(), TooltipMode::Pointer);
    assert_eq!(TooltipMode::Pointer.next(), TooltipMode::Framed);
    assert_eq!(TooltipMode::Framed.next(), TooltipMode::Off);
    assert_eq!(TooltipMode::Off.next(), TooltipMode::Pointer);
}

#[test]
fn only_the_armada_ii_engine_looks_follow_the_mode() {
    for look in [crate::shared::ui_profile::UiProfile::Armada2, crate::shared::ui_profile::UiProfile::FleetOps] {
        assert_eq!(mode_for(Some(&look), TooltipMode::Off), TooltipMode::Off);
    }
    for look in [Some(&crate::shared::ui_profile::UiProfile::Armada1), Some(&crate::shared::ui_profile::UiProfile::Lcars), None] {
        assert_eq!(mode_for(look, TooltipMode::Off), TooltipMode::Pointer, "{look:?}");
    }
}

#[test]
fn the_frame_needs_every_key_and_a_side_height() {
    let k = keys(FRAME_CFG).expect("all keys");
    assert_eq!(k.anchor, Vec2::new(10.0, 700.0));
    assert_eq!(k.left, r(0.0, 5.0, 12.0, 30.0));
    for missing in ["frameLocation", "tooltipFrameTopRect_1", "tooltipFrameRightRect"] {
        let text: String = FRAME_CFG.split('\n').filter(|l| !l.starts_with(missing)).collect::<Vec<_>>().join("\n");
        assert_eq!(keys(&text), None, "{missing}");
    }
    assert_eq!(keys(&FRAME_CFG.replace("tooltipFrameLeftRect = 0 5 12 30", "tooltipFrameLeftRect = 0 5 12 0")), None);
    // Keys are found whatever their case.
    assert!(keys(&FRAME_CFG.replace("frameLocation", "FRAMELOCATION")).is_some());
    // Another canvas is scaled into the virtual units.
    let half = keys(&FRAME_CFG.replace("screenWidth = 1600\nscreenHeight = 1200", "screenWidth = 800\nscreenHeight = 600")).unwrap();
    assert_eq!(half.anchor, Vec2::new(20.0, 1400.0));
    assert_eq!(half.left, r(0.0, 10.0, 24.0, 60.0));
}

#[test]
fn the_frame_grows_up_from_the_anchor_with_the_text() {
    let k = keys(FRAME_CFG).unwrap();
    // 40 units of text and the pad need two side pairs of 30.
    let s = frame_shape(&k, Vec2::new(150.0, 40.0), Vec2::ONE);
    let got: Vec<_> = s.pieces.iter().map(|p| (p.sprite, p.frame, p.rect)).collect();
    assert_eq!(
        got,
        [
            (BOTTOM, 0, r(10.0, 700.0, 100.0, 10.0)),
            (BOTTOM, 1, r(110.0, 700.0, 100.0, 10.0)),
            (LEFT, 0, r(10.0, 670.0, 12.0, 30.0)),
            (RIGHT, 0, r(198.0, 670.0, 12.0, 30.0)),
            (LEFT, 0, r(10.0, 640.0, 12.0, 30.0)),
            (RIGHT, 0, r(198.0, 640.0, 12.0, 30.0)),
            (TOP, 0, r(10.0, 630.0, 100.0, 10.0)),
            (TOP, 1, r(110.0, 630.0, 100.0, 10.0)),
        ]
    );
    assert_eq!(s.shade, r(10.0, 640.0, 188.0, 60.0));
    // The text: x past the left piece and the inset; its bottom 45 above the bottom piece's height over the
    // anchor, then the placement's step below the pointer.
    assert_eq!(s.text, Vec2::new(30.0, 661.0));
    // One more unit of text than a pair holds adds a pair; the top moves up with it.
    let three = frame_shape(&k, Vec2::new(150.0, 53.0), Vec2::ONE);
    assert_eq!(three.pieces.len(), 4 + 2 * 3);
    assert_eq!(three.shade, r(10.0, 610.0, 188.0, 90.0));
    assert_eq!(three.pieces.last().unwrap().rect.min.y, 600.0);
    // A single line still gets one pair.
    assert_eq!(frame_shape(&k, Vec2::new(10.0, 1.0), Vec2::ONE).pieces.len(), 6);
}
