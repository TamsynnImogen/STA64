//! Windowless tests of the widget kit: the dropdown, keyboard and mouse paths of
//! every widget, and the gallery in each UI profile. Clicks go through `kit_click` /
//! `click`, presses through `press`, keys through `kit_key`: the same functions the
//! pointer observers and the keyboard system call.

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::backend::HitData;
use bevy::picking::hover::HoverMap;
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;

use super::*;
use crate::app::configure_sets;
use crate::shared::ui_profile::UiProfile;
use crate::render::sprite_font::SpriteText;
use crate::ui::theme::{GalleryPlugin, GalleryRoot, ListSelected, Slider, SliderChanged, ThemePlugin, click, label};
use crate::shared::widgets::UiButton;

/// The clock stands still: Bevy drops messages after two fixed steps, and [`msgs`] counts them.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
    configure_sets(&mut app);
    app.add_plugins(ThemePlugin);
    app.update();
    app
}

fn msgs<M: Message>(app: &App) -> usize {
    app.world().resource::<Messages<M>>().len()
}

fn open_dropdown(app: &mut App, options: &[&str]) -> Entity {
    let theme = app.world().resource::<Theme>().clone();
    let e = app.world_mut().spawn(dropdown(&theme, options, 0, 200.0)).id();
    app.update();
    e
}

fn popup_rows(app: &mut App) -> Vec<(usize, Entity)> {
    let mut rows: Vec<_> = app.world_mut().query::<(Entity, &DropdownOption)>().iter(app.world()).map(|(e, o)| (o.0, e)).collect();
    rows.sort();
    rows
}

fn label_of(app: &App, e: Entity) -> String {
    let kids = app.world().get::<Children>(e).unwrap();
    kids.iter().find_map(|k| app.world().get::<SpriteText>(k)).map(|t| t.text.clone()).unwrap()
}

#[test]
fn dropdown_opens_selects_and_closes() {
    let mut app = app();
    let d = open_dropdown(&mut app, &["Federation", "Klingon", "Romulan"]);
    assert!(popup_rows(&mut app).is_empty());
    kit_click(app.world_mut(), d);
    app.update();
    let rows = popup_rows(&mut app);
    assert_eq!(rows.len(), 3);
    assert!(app.world().get::<Dropdown>(d).unwrap().open);
    // The list belongs to the field but is a root node, drawn above everything.
    let popup = app.world_mut().query_filtered::<Entity, With<DropdownPopup>>().single(app.world()).unwrap();
    assert_eq!(app.world().get::<DropdownPopup>(popup).unwrap().owner, d);
    assert!(app.world().get::<ChildOf>(popup).is_none());
    assert!(app.world().get::<GlobalZIndex>(popup).is_some());

    kit_click(app.world_mut(), rows[2].1);
    app.update();
    let dd = app.world().get::<Dropdown>(d).unwrap();
    assert_eq!((dd.selected, dd.open), (2, false));
    assert!(popup_rows(&mut app).is_empty(), "the list closes on a choice");
    assert_eq!(msgs::<DropdownChanged>(&app), 1);
    assert_eq!(label_of(&app, d), "Romulan");
}

#[test]
fn clicking_the_field_again_closes_without_a_change() {
    let mut app = app();
    let d = open_dropdown(&mut app, &["A", "B"]);
    kit_click(app.world_mut(), d);
    app.update();
    kit_click(app.world_mut(), d);
    app.update();
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
    assert!(popup_rows(&mut app).is_empty());
    assert_eq!(msgs::<DropdownChanged>(&app), 0);
}

#[test]
fn dropdown_closes_on_a_press_outside_and_stays_on_a_press_inside() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let other = app.world_mut().spawn(label(&theme, "elsewhere")).id();
    let d = open_dropdown(&mut app, &["A", "B"]);
    kit_click(app.world_mut(), d);
    app.update();
    let row = popup_rows(&mut app)[1].1;
    press(app.world_mut(), &[row]);
    assert!(app.world().get::<Dropdown>(d).unwrap().open, "a press on its own row is inside");
    press(app.world_mut(), &[other]);
    app.update();
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
    assert!(popup_rows(&mut app).is_empty());
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().selected, 0);
}

#[test]
fn outside_press_through_the_pointer_system() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let other = app.world_mut().spawn(label(&theme, "elsewhere")).id();
    let d = open_dropdown(&mut app, &["A", "B"]);
    kit_click(app.world_mut(), d);
    app.update();
    // The mouse is down over `other`.
    let camera = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<HoverMap>().insert(PointerId::Mouse, [(other, HitData::new(camera, 0.0, None, None))].into_iter().collect());
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
    app.update();
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
    assert_eq!(app.world().resource::<KitFocus>().0, None, "a press over nothing focusable clears focus");
}

#[test]
fn dropdown_keyboard() {
    let mut app = app();
    let d = open_dropdown(&mut app, &["A", "B", "C", "D"]);
    press(app.world_mut(), &[d]);
    assert_eq!(app.world().resource::<KitFocus>().0, Some(d));
    let key = |app: &mut App, k: KeyCode| {
        kit_key(app.world_mut(), KitKey::code(k));
        app.update();
    };
    // Closed: arrows change the choice.
    key(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().selected, 1);
    key(&mut app, KeyCode::ArrowUp);
    key(&mut app, KeyCode::ArrowUp);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().selected, 0);
    assert_eq!(msgs::<DropdownChanged>(&app), 2);
    // Enter opens; arrows move the highlight only; Escape closes unchanged.
    key(&mut app, KeyCode::Enter);
    assert!(app.world().get::<Dropdown>(d).unwrap().open);
    key(&mut app, KeyCode::ArrowDown);
    key(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().highlight, 2);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().selected, 0);
    key(&mut app, KeyCode::Escape);
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().selected, 0);
    // Open, End, Enter chooses the last row.
    key(&mut app, KeyCode::Space);
    key(&mut app, KeyCode::End);
    key(&mut app, KeyCode::Enter);
    let dd = app.world().get::<Dropdown>(d).unwrap();
    assert_eq!((dd.selected, dd.open), (3, false));
    assert_eq!(label_of(&app, d), "D");
}

/// The windowless app has no layout pass: open `d` in a window `win_h` high with its field
/// (200 x 30) at `field_top`, laid out by hand. One logical pixel is one physical pixel.
fn open_at(app: &mut App, d: Entity, field_top: f32, win_h: u32) -> Entity {
    use bevy::ui::UiGlobalTransform;
    use bevy::window::{PrimaryWindow, WindowResolution};
    app.world_mut().spawn((Window { resolution: WindowResolution::new(800, win_h), ..default() }, PrimaryWindow));
    app.world_mut().entity_mut(d).insert((
        ComputedNode { size: Vec2::new(200.0, 30.0), ..ComputedNode::DEFAULT },
        UiGlobalTransform::from_xy(200.0, field_top + 15.0),
        InheritedVisibility::VISIBLE,
    ));
    press(app.world_mut(), &[d]);
    kit_click(app.world_mut(), d);
    app.update();
    let popup = popup_entity(app);
    app.world_mut().get_mut::<ComputedNode>(popup).unwrap().size = Vec2::ONE;
    app.update();
    assert_eq!(app.world().get::<Visibility>(popup), Some(&Visibility::Inherited));
    popup
}

fn popup_entity(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<DropdownPopup>>().single(app.world()).unwrap()
}

/// The list's top and bottom edge, logical px.
fn popup_span(app: &App, popup: Entity) -> (f32, f32) {
    let node = app.world().get::<Node>(popup).unwrap();
    let (Val::Px(top), Val::Px(height)) = (node.top, node.height) else { panic!("not placed") };
    (top, top + height)
}

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("Row {i}")).collect()
}

fn scroll_bar(app: &mut App) -> Option<Entity> {
    app.world_mut().query_filtered::<Entity, With<super::dropdown::DropdownScrollBar>>().iter(app.world()).next()
}

#[test]
fn an_open_list_shows_every_option_that_fits_the_window() {
    // Field near the top, near the bottom, and in the middle of a window too low for the
    // list on either side of it.
    for (count, field_top, win_h) in [(9, 100.0, 1080), (10, 1000.0, 1080), (23, 500.0, 1080)] {
        let mut app = app();
        let names = names(count);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let d = open_dropdown(&mut app, &refs);
        let popup = open_at(&mut app, d, field_top, win_h);
        let row_h = app.world().get::<ScrollArea>(popup).unwrap().row_h;
        assert!(row_h * count as f32 + 6.0 <= win_h as f32, "the case is meant to fit");
        assert_eq!(popup_rows(&mut app).len(), count);
        let (top, bottom) = popup_span(&app, popup);
        assert_eq!(bottom - top, row_h * count as f32 + 2.0, "every row is in view");
        assert!(top >= 0.0 && bottom <= win_h as f32, "{count} rows at {field_top}: {top}..{bottom}");
        let area = *app.world().get::<ScrollArea>(popup).unwrap();
        assert_eq!((area.rows, area.max_offset()), (count, 0.0));
        assert!(scroll_bar(&mut app).is_none(), "nothing to scroll");
        // What is under the list gets no press: nothing in it lets the pointer through.
        for e in std::iter::once(popup).chain(popup_rows(&mut app).into_iter().map(|(_, row)| row)) {
            assert!(app.world().get::<bevy::picking::Pickable>(e).is_none_or(|p| p.should_block_lower));
        }
    }
}

#[test]
fn row_text_is_light_on_dark_row_art_and_dark_on_light_art() {
    let mut app = app();
    app.init_resource::<Assets<Image>>();
    let art = |app: &mut App, rgb: [u8; 3]| {
        // The transparent half is white: it does not count.
        let pixels = [[rgb[0], rgb[1], rgb[2], 255], [255, 255, 255, 0]].concat();
        app.world_mut().resource_mut::<Assets<Image>>().add(Image::new(
            bevy::render::render_resource::Extent3d { width: 2, height: 1, depth_or_array_layers: 1 },
            bevy::render::render_resource::TextureDimension::D2, pixels,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, default()))
    };
    let d = open_dropdown(&mut app, &["One", "Two"]);
    kit_click(app.world_mut(), d);
    app.update();
    let theme = crate::ui::theme::Theme::from(UiProfile::Armada2);
    app.insert_resource(theme.clone());
    assert_ne!(theme.kit_text_on, theme.text_on, "the stock skins have a light and a dark ink");
    for (row, highlighted, want) in [([10, 15, 25], [170, 175, 185], [theme.text_on, theme.kit_text_on]), ([110, 115, 130], [50, 85, 130], [theme.kit_text_on, theme.text_on])] {
        let skin = super::dropdown::DropdownSkin { row: Some(art(&mut app, row)), highlighted_row: Some(art(&mut app, highlighted)), ..default() };
        app.world_mut().entity_mut(d).insert(skin);
        app.update();
        app.update();
        let highlight = app.world().get::<Dropdown>(d).unwrap().highlight;
        let rows = popup_rows(&mut app);
        assert_eq!(rows.len(), 2);
        for (i, e) in rows {
            let ink = app.world().get::<Children>(e).unwrap().iter().find_map(|k| app.world().get::<SpriteText>(k)).unwrap().color;
            assert_eq!(ink, want[usize::from(i != highlight)], "row {i} on {row:?}, highlighted {highlighted:?}");
        }
    }
}

#[test]
fn a_list_taller_than_the_window_scrolls_and_shows_a_bar() {
    let mut app = app();
    let names = names(60);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let d = open_dropdown(&mut app, &refs);
    app.world_mut().get_mut::<Dropdown>(d).unwrap().selected = 40;
    let popup = open_at(&mut app, d, 100.0, 600);
    let area = *app.world().get::<ScrollArea>(popup).unwrap();
    assert!(area.rows > 1 && area.rows < 60);
    let (top, bottom) = popup_span(&app, popup);
    assert!(top >= 0.0 && bottom <= 600.0);
    let offset = |app: &App| app.world().get::<ScrollPosition>(popup).unwrap().0.y;
    let in_view = |app: &App, row: usize| {
        let y = row as f32 * area.row_h;
        y >= offset(app) && y + area.row_h <= offset(app) + area.rows as f32 * area.row_h
    };
    assert!(in_view(&app, 40), "the selected row is in view when the list opens");
    let bar = scroll_bar(&mut app).expect("a list that scrolls shows a bar");
    let thumb = app.world().get::<Children>(bar).unwrap()[0];
    let thumb_top = |app: &App| match app.world().get::<Node>(thumb).unwrap().top {
        Val::Px(y) => y,
        other => panic!("not px: {other:?}"),
    };
    // Keyboard: the ends, and a page is what the list shows.
    let key = |app: &mut App, k: KeyCode| {
        kit_key(app.world_mut(), KitKey::code(k));
        app.update();
    };
    key(&mut app, KeyCode::End);
    assert_eq!(offset(&app), area.max_offset());
    let low = thumb_top(&app);
    key(&mut app, KeyCode::Home);
    assert_eq!((offset(&app), thumb_top(&app)), (0.0, 0.0));
    assert!(low > 0.0, "the thumb follows the list");
    key(&mut app, KeyCode::PageDown);
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().highlight, area.rows);
    assert!(in_view(&app, area.rows));
    // Pressing the bar's lower end moves the list there and leaves it open.
    use bevy::picking::events::{Pointer, PointerOut, PointerPress};
    use bevy::picking::pointer::{Location, PointerButton};
    let pointer = || Pointer::new(
        PointerId::Mouse,
        Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::ZERO },
    );
    let cursor = |app: &mut App, x: f32, y: f32| {
        app.world_mut().get_mut::<bevy::ui::RelativeCursorPosition>(bar).unwrap().normalized = Some(Vec2::new(x, y));
        app.update();
    };
    press(app.world_mut(), &[bar]);
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.press(MouseButton::Left);
    mouse.clear_just_pressed(MouseButton::Left);
    app.world_mut().trigger(PointerPress { entity: bar, pointer: pointer(), button: PointerButton::Primary, hit: HitData::new(bar, 0.0, None, None), count: 1 });
    cursor(&mut app, 0.0, 0.5);
    assert_eq!(offset(&app), area.max_offset());
    assert!(app.world().get::<Dropdown>(d).unwrap().open);
    // The drag goes on beside the bar, over a row, until the button is released.
    app.world_mut().trigger(PointerOut { entity: bar, pointer: pointer(), hit: HitData::new(bar, 0.0, None, None) });
    let row = popup_rows(&mut app)[50].1;
    *app.world_mut().get_mut::<WidgetState>(row).unwrap() = crate::shared::widgets::WidgetState::Hovered;
    let highlight = app.world().get::<Dropdown>(d).unwrap().highlight;
    cursor(&mut app, -8.0, -0.5);
    assert_eq!(offset(&app), 0.0, "still dragging");
    assert_eq!(app.world().get::<Dropdown>(d).unwrap().highlight, highlight);
    app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(MouseButton::Left);
    *app.world_mut().get_mut::<WidgetState>(row).unwrap() = crate::shared::widgets::WidgetState::Normal;
    cursor(&mut app, -8.0, 0.5);
    assert_eq!(offset(&app), 0.0, "released");
    // A larger window shows all of it again, without the bar.
    app.world_mut().query::<&mut Window>().single_mut(app.world_mut()).unwrap().resolution.set(800.0, 4000.0);
    app.update();
    app.update();
    assert_eq!(app.world().get::<ScrollArea>(popup).unwrap().rows, 60);
    assert_eq!(offset(&app), 0.0);
    assert!(scroll_bar(&mut app).is_none());
}

#[test]
fn a_resting_pointer_does_not_take_the_highlight() {
    use bevy::picking::pointer::{Location, PointerLocation};
    let mut app = app();
    let at = |x: f32| {
        PointerLocation::new(Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::new(x, 0.0) })
    };
    // The picking plugin's index of pointers, which a spawned pointer enters itself in.
    app.init_resource::<bevy::picking::pointer::PointerMap>();
    let pointer = app.world_mut().spawn((PointerId::Mouse, at(10.0))).id();
    let d = open_dropdown(&mut app, &["A", "B", "C"]);
    press(app.world_mut(), &[d]);
    kit_click(app.world_mut(), d);
    app.update();
    let row = popup_rows(&mut app)[2].1;
    // The list opened under the pointer.
    *app.world_mut().get_mut::<WidgetState>(row).unwrap() = crate::shared::widgets::WidgetState::Hovered;
    app.update();
    let highlight = |app: &App| app.world().get::<Dropdown>(d).unwrap().highlight;
    assert_eq!(highlight(&app), 0);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowDown));
    app.update();
    assert_eq!(highlight(&app), 1);
    app.world_mut().entity_mut(pointer).insert(at(11.0));
    app.update();
    assert_eq!(highlight(&app), 2, "moving the pointer hands it the highlight");
}

#[test]
fn tab_walks_focus_in_tree_order_and_back() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let (c, d, t) = {
        let root = app.world_mut().spawn(Node::default()).id();
        let c = app.world_mut().spawn((checkbox(&theme, "c", false), ChildOf(root))).id();
        let d = app.world_mut().spawn((dropdown(&theme, &["a"], 0, 100.0), ChildOf(root))).id();
        let t = app.world_mut().spawn((text_field(&theme, "", "", 100.0, 8, TextFilter::Any), ChildOf(root))).id();
        (c, d, t)
    };
    app.update();
    let focus = |app: &App| app.world().resource::<KitFocus>().0;
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert_eq!(focus(&app), Some(c));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert_eq!(focus(&app), Some(d));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert_eq!(focus(&app), Some(t));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert_eq!(focus(&app), Some(c), "wraps");
    kit_key(app.world_mut(), KitKey { code: KeyCode::Tab, text: None, shift: true });
    assert_eq!(focus(&app), Some(t), "Shift+Tab goes back");
    // The focus ring follows.
    app.update();
    assert!(app.world().get::<Outline>(t).is_some());
    assert!(app.world().get::<Outline>(c).is_none());
}

/// A screen that is redrawn in the frame the kit paints it: the redraw's commands are applied before the
/// kit's, with no sync point between, so the kit's command finds its widget gone. The order is forced here;
/// in the program it happens when a redraw is not ordered against the kit (a room redrawn by a remote change).
#[test]
fn painting_the_focus_ring_survives_a_widget_removed_in_the_same_frame() {
    #[derive(Resource, Default)]
    struct Redraw(Option<Entity>);
    fn redraw(mut commands: Commands, mut redraw: ResMut<Redraw>) {
        if let Some(root) = redraw.0.take() {
            commands.entity(root).despawn();
        }
    }
    let mut app = App::new();
    // As the client tests: a failed command is a failed test.
    app.set_error_handler(bevy::ecs::error::panic)
        .add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO))
        .init_resource::<Redraw>();
    configure_sets(&mut app);
    app.add_plugins(ThemePlugin)
        .add_systems(Update, redraw.in_set(crate::app::GameSet::Ui).after(super::text_field::sync).before_ignore_deferred(super::focus::paint_focus));
    app.update();
    let theme = app.world().resource::<Theme>().clone();
    let root = app.world_mut().spawn(Node::default()).id();
    let field = app.world_mut().spawn((text_field(&theme, "", "", 100.0, 8, TextFilter::Any), ChildOf(root))).id();
    app.update();
    // The field takes the focus and its screen is redrawn in one frame.
    app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
    app.world_mut().resource_mut::<Redraw>().0 = Some(root);
    app.update();
    assert!(app.world().get_entity(field).is_err(), "the field went with its screen");
    // A field that stays is still painted.
    let root = app.world_mut().spawn(Node::default()).id();
    let field = app.world_mut().spawn((text_field(&theme, "", "", 100.0, 8, TextFilter::Any), ChildOf(root))).id();
    app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
    app.update();
    assert!(app.world().get::<Outline>(field).is_some());
}

#[test]
fn tab_closes_an_open_dropdown() {
    let mut app = app();
    let d = open_dropdown(&mut app, &["A", "B"]);
    press(app.world_mut(), &[d]);
    kit_click(app.world_mut(), d);
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
}

#[test]
fn text_field_edits_with_the_keyboard() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let f = app.world_mut().spawn(text_field(&theme, "", "Name", 200.0, 5, TextFilter::Any)).id();
    app.update();
    assert_eq!(label_of(&app, f), "Name", "an empty unfocused field shows its placeholder");
    press(app.world_mut(), &[f]);
    for s in ["a", "b"] {
        kit_key(app.world_mut(), KitKey::typed(s));
    }
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "ab");
    app.update();
    assert_eq!(label_of(&app, f), "ab|", "the focused field shows its caret");
    kit_key(app.world_mut(), KitKey::code(KeyCode::Backspace));
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    kit_key(app.world_mut(), KitKey::typed("X"));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "Xa");
    kit_key(app.world_mut(), KitKey::code(KeyCode::End));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Home));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Delete));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "a");
    // The length limit holds.
    kit_key(app.world_mut(), KitKey::typed("bcdefgh"));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text.chars().count(), 5);
    assert_eq!(msgs::<TextChanged>(&app), 6);
    // Enter submits and leaves the field.
    kit_key(app.world_mut(), KitKey::code(KeyCode::Enter));
    assert_eq!(msgs::<TextSubmitted>(&app), 1);
    assert_eq!(app.world().resource::<KitFocus>().0, None);
    app.update();
    assert!(!label_of(&app, f).contains('|'));
}

#[test]
fn text_field_filters_what_it_takes() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let f = app.world_mut().spawn(text_field(&theme, "12ab", "", 200.0, 8, TextFilter::Digits)).id();
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "12", "the initial text is filtered too");
    press(app.world_mut(), &[f]);
    kit_key(app.world_mut(), KitKey::typed("x7y"));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "127");
    kit_key(app.world_mut(), KitKey::code(KeyCode::Escape));
    assert_eq!(app.world().resource::<KitFocus>().0, None);
    assert_eq!(msgs::<TextSubmitted>(&app), 0);
}

#[test]
fn text_field_handles_multibyte_characters() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let f = app.world_mut().spawn(text_field(&theme, "", "", 200.0, 8, TextFilter::Any)).id();
    press(app.world_mut(), &[f]);
    kit_key(app.world_mut(), KitKey::typed("\u{e9}\u{e8}"));
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    kit_key(app.world_mut(), KitKey::code(KeyCode::Backspace));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "\u{e8}");
}

#[test]
fn checkbox_toggles_by_click_and_by_space() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let c = app.world_mut().spawn(checkbox(&theme, "Sound", false)).id();
    app.update();
    kit_click(app.world_mut(), c);
    assert!(app.world().get::<Checkbox>(c).unwrap().on);
    press(app.world_mut(), &[c]);
    kit_key(app.world_mut(), KitKey::code(KeyCode::Space));
    assert!(!app.world().get::<Checkbox>(c).unwrap().on);
    assert_eq!(msgs::<CheckboxChanged>(&app), 2);
    // The mark follows the value.
    kit_click(app.world_mut(), c);
    app.update();
    let frame = app.world().get::<Children>(c).unwrap()[0];
    let mark = app.world().get::<Children>(frame).unwrap()[0];
    assert_eq!(app.world().get::<BackgroundColor>(mark).unwrap().0, theme.accent);
}

#[test]
fn a_disabled_checkbox_does_not_toggle() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let c = app.world_mut().spawn(checkbox(&theme, "Locked", false)).id();
    app.world_mut().entity_mut(c).insert(crate::shared::widgets::WidgetState::Disabled);
    kit_click(app.world_mut(), c);
    assert!(!app.world().get::<Checkbox>(c).unwrap().on);
}

#[test]
fn tabs_show_one_panel_and_answer_clicks_and_arrows() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let bar = app.world_mut().spawn(tab_bar(&theme, &["A", "B", "C"], 0)).id();
    let panels: Vec<Entity> = (0..3).map(|i| app.world_mut().spawn(tab_panel(bar, i)).id()).collect();
    app.update();
    let shown = |app: &App| panels.iter().map(|p| app.world().get::<Node>(*p).unwrap().display == Display::Flex).collect::<Vec<_>>();
    assert_eq!(shown(&app), [true, false, false]);
    let tabs: Vec<Entity> = app.world().get::<Children>(bar).unwrap().iter().collect();
    kit_click(app.world_mut(), tabs[2]);
    app.update();
    assert_eq!(app.world().get::<TabBar>(bar).unwrap().selected, 2);
    assert_eq!(shown(&app), [false, false, true]);
    press(app.world_mut(), &[bar]);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    app.update();
    assert_eq!(shown(&app), [false, true, false]);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    assert_eq!(app.world().get::<TabBar>(bar).unwrap().selected, 0);
    assert_eq!(msgs::<TabChanged>(&app), 3);
    // The selected tab is in the "on" colour.
    app.update();
    assert_eq!(app.world().get::<BackgroundColor>(tabs[0]).unwrap().0, theme.button_on);
    assert_eq!(app.world().get::<BackgroundColor>(tabs[1]).unwrap().0, theme.button);
}

#[test]
fn scroll_list_keyboard_selects_and_scrolls() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let names: Vec<String> = (0..12).map(|i| format!("Map {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let l = app.world_mut().spawn(scroll_list(&theme, &refs, None, 4)).id();
    app.update();
    press(app.world_mut(), &[l]);
    let key = |app: &mut App, k: KeyCode| kit_key(app.world_mut(), KitKey::code(k));
    key(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().get::<crate::ui::theme::List>(l).unwrap().selected, Some(0));
    for _ in 0..5 {
        key(&mut app, KeyCode::ArrowDown);
    }
    assert_eq!(app.world().get::<crate::ui::theme::List>(l).unwrap().selected, Some(5));
    let row_h = theme.list_row_h;
    // Row 5 is the last of a 4-row view that starts at row 2.
    assert_eq!(app.world().get::<ScrollPosition>(l).unwrap().0.y, 2.0 * row_h);
    key(&mut app, KeyCode::End);
    assert_eq!(app.world().get::<crate::ui::theme::List>(l).unwrap().selected, Some(11));
    assert_eq!(app.world().get::<ScrollPosition>(l).unwrap().0.y, 8.0 * row_h);
    key(&mut app, KeyCode::Home);
    assert_eq!(app.world().get::<ScrollPosition>(l).unwrap().0.y, 0.0);
    key(&mut app, KeyCode::PageDown);
    assert_eq!(app.world().get::<crate::ui::theme::List>(l).unwrap().selected, Some(4));
    assert_eq!(msgs::<ListSelected>(&app), 9);
    // Clicking a row selects it through the LCARS kit's click.
    let rows: Vec<Entity> = app.world().get::<Children>(l).unwrap().iter().collect();
    click(app.world_mut(), rows[9]);
    assert_eq!(app.world().get::<crate::ui::theme::List>(l).unwrap().selected, Some(9));
}

#[test]
fn the_wheel_scrolls_the_list_under_the_pointer() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let names: Vec<String> = (0..10).map(|i| format!("Map {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let l = app.world_mut().spawn(scroll_list(&theme, &refs, None, 3)).id();
    app.update();
    let row = app.world().get::<Children>(l).unwrap()[0];
    let camera = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<HoverMap>().insert(PointerId::Mouse, [(row, HitData::new(camera, 0.0, None, None))].into_iter().collect());
    let window = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(MouseWheel { unit: MouseScrollUnit::Line, x: 0.0, y: -1.0, window, phase: bevy::input::touch::TouchPhase::Moved });
    app.update();
    assert_eq!(app.world().get::<ScrollPosition>(l).unwrap().0.y, 3.0 * theme.list_row_h, "one wheel line is three rows");
    // Never past the end.
    for _ in 0..10 {
        app.world_mut().write_message(MouseWheel { unit: MouseScrollUnit::Line, x: 0.0, y: -1.0, window, phase: bevy::input::touch::TouchPhase::Moved });
        app.update();
    }
    assert_eq!(app.world().get::<ScrollPosition>(l).unwrap().0.y, 7.0 * theme.list_row_h);
}

#[test]
fn focusable_sliders_and_buttons_answer_the_keyboard() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let s = app.world_mut().spawn(slider_focusable(&theme, 200.0, 0.0, 100.0, 50.0, 10.0)).id();
    let b = app.world_mut().spawn(focusable(crate::ui::theme::button(&theme, "Go", 100.0))).id();
    press(app.world_mut(), &[s]);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowRight));
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowRight));
    assert_eq!(app.world().get::<Slider>(s).unwrap().value, 70.0);
    kit_key(app.world_mut(), KitKey::code(KeyCode::Home));
    assert_eq!(app.world().get::<Slider>(s).unwrap().value, 0.0);
    kit_key(app.world_mut(), KitKey::code(KeyCode::ArrowLeft));
    assert_eq!(app.world().get::<Slider>(s).unwrap().value, 0.0, "clamped");
    assert_eq!(msgs::<SliderChanged>(&app), 3);
    press(app.world_mut(), &[b]);
    kit_key(app.world_mut(), KitKey::code(KeyCode::Enter));
    assert_eq!(msgs::<crate::ui::theme::ButtonClicked>(&app), 1);
    // A disabled button is skipped by Tab and ignores keys.
    let off = app.world_mut().spawn(focusable(crate::ui::theme::disabled_button(&theme, "No", 100.0))).id();
    assert!(!focus_order(app.world_mut()).contains(&off));
    let _ = UiButton;
}

#[test]
fn font_roles_follow_the_theme_sizes() {
    use crate::render::sprite_font::FontRole::*;
    let t = Theme::default();
    assert_eq!(font_role(&t, t.micro_size), Small);
    assert_eq!(font_role(&t, t.small_size), Small);
    assert_eq!(font_role(&t, t.text_size), Medium);
    assert_eq!(font_role(&t, t.title_size), Large);
    assert_eq!(font_role(&t, t.display_size), VeryLarge);
}

fn gallery(profile: UiProfile) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    configure_sets(&mut app);
    app.insert_resource(profile).insert_resource(crate::ui::theme::Theme::from(profile));
    app.add_plugins(GalleryPlugin);
    app.update();
    app
}

fn count<C: Component>(app: &mut App) -> usize {
    app.world_mut().query_filtered::<(), With<C>>().iter(app.world()).count()
}

#[test]
fn the_gallery_shows_every_widget_in_every_profile() {
    for profile in [UiProfile::Lcars, UiProfile::Armada2, UiProfile::FleetOps] {
        let mut app = gallery(profile);
        assert_eq!(count::<GalleryRoot>(&mut app), 1, "{profile:?}");
        assert_eq!(count::<Dropdown>(&mut app), 1, "{profile:?}");
        assert_eq!(count::<Checkbox>(&mut app), 2, "{profile:?}");
        assert_eq!(count::<TextField>(&mut app), 1, "{profile:?}");
        assert_eq!(count::<TabBar>(&mut app), 2, "{profile:?}");
        assert_eq!(count::<TabPanel>(&mut app), 3, "{profile:?}");
        assert_eq!(count::<ScrollArea>(&mut app), 1, "{profile:?}");
        assert_eq!(count::<Slider>(&mut app), 1, "{profile:?}");
        assert_eq!(count::<UiButton>(&mut app), 2, "{profile:?}");
        // The widgets wear the profile's theme.
        let theme = app.world().resource::<Theme>().clone();
        let field = app.world_mut().query_filtered::<&BackgroundColor, With<TextField>>().single(app.world()).unwrap().0;
        assert_eq!(field, theme.track, "{profile:?}");
        let dd = app.world_mut().query_filtered::<&BackgroundColor, With<Dropdown>>().single(app.world()).unwrap().0;
        assert_eq!(dd, theme.button, "{profile:?}");
    }
    assert_ne!(crate::ui::theme::Theme::from(UiProfile::Lcars).track, crate::ui::theme::Theme::from(UiProfile::Armada2).track);
}

#[test]
fn the_profile_tabs_rebuild_the_gallery_in_the_other_skin() {
    let mut app = gallery(UiProfile::Lcars);
    let lcars_track = app.world().resource::<Theme>().track;
    let bar = app.world_mut().query_filtered::<Entity, With<crate::ui::theme::GalleryProfileBar>>().single(app.world()).unwrap();
    let tabs: Vec<Entity> = app.world().get::<Children>(bar).unwrap().iter().collect();
    kit_click(app.world_mut(), tabs[1]);
    app.update();
    app.update();
    assert_eq!(*app.world().resource::<UiProfile>(), UiProfile::Armada2);
    assert_ne!(app.world().resource::<Theme>().track, lcars_track);
    assert_eq!(count::<GalleryRoot>(&mut app), 1, "the old gallery is replaced, not added to");
    let field = app.world_mut().query_filtered::<&BackgroundColor, With<TextField>>().single(app.world()).unwrap().0;
    assert_eq!(field, crate::ui::theme::Theme::from(UiProfile::Armada2).track);
    // The new bar shows the new profile as selected.
    let bar = app.world_mut().query_filtered::<&TabBar, With<crate::ui::theme::GalleryProfileBar>>().single(app.world()).unwrap();
    assert_eq!(bar.selected, 1);
}

#[test]
fn stock_labels_are_light_on_the_dark_pills() {
    for profile in [UiProfile::Armada2, UiProfile::FleetOps] {
        let t = crate::ui::theme::Theme::from(profile);
        let lum = |c: Color| {
            let c = c.to_srgba();
            0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue
        };
        assert!(lum(t.kit_text_on) - lum(t.button) > 0.4, "{profile:?}: pill label contrast");
        assert!(lum(t.text) - lum(t.track) > 0.4, "{profile:?}: field text contrast");
    }
}

#[test]
fn a_real_click_on_a_row_chooses_and_does_not_reopen_the_list() {
    use bevy::picking::events::PointerClick;
    use bevy::picking::pointer::{Location, PointerButton};
    let mut app = app();
    let d = open_dropdown(&mut app, &["A", "B", "C"]);
    kit_click(app.world_mut(), d);
    app.update();
    let row = popup_rows(&mut app)[1].1;
    // The event bubbles row -> list -> field, as the picking backend sends it.
    let camera = app.world_mut().spawn_empty().id();
    app.world_mut().trigger(PointerClick {
        entity: row,
        pointer: bevy::picking::events::Pointer::new(
            PointerId::Mouse,
            Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::ZERO },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0.0, None, None),
        duration: std::time::Duration::ZERO,
        count: 1,
    });
    app.update();
    let dd = app.world().get::<Dropdown>(d).unwrap();
    assert_eq!((dd.selected, dd.open), (1, false), "chosen, and still closed");
    assert!(popup_rows(&mut app).is_empty());
}

#[test]
fn focus_on_a_hidden_panel_is_dropped_and_the_next_tab_is_not_lost() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let bar = app.world_mut().spawn(tab_bar(&theme, &["A", "B"], 0)).id();
    let panel = app.world_mut().spawn(tab_panel(bar, 0)).id();
    let f = app.world_mut().spawn((text_field(&theme, "", "", 100.0, 8, TextFilter::Any), ChildOf(panel))).id();
    let other = app.world_mut().spawn(checkbox(&theme, "x", false)).id();
    app.update();
    press(app.world_mut(), &[f]);
    assert_eq!(app.world().resource::<KitFocus>().0, Some(f));
    let tabs: Vec<Entity> = app.world().get::<Children>(bar).unwrap().iter().collect();
    kit_click(app.world_mut(), tabs[1]);
    app.update();
    // The panel is hidden: typing goes nowhere and Tab moves on at once.
    kit_key(app.world_mut(), KitKey::typed("z"));
    assert_eq!(app.world().get::<TextField>(f).unwrap().text, "");
    assert_eq!(app.world().resource::<KitFocus>().0, None);
    kit_key(app.world_mut(), KitKey::code(KeyCode::Tab));
    assert!(app.world().resource::<KitFocus>().0.is_some());
    let _ = other;
}

#[test]
fn a_disabled_widget_does_not_take_focus_and_scopes_confine_tab() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let off = app.world_mut().spawn(checkbox(&theme, "off", false)).id();
    app.world_mut().entity_mut(off).insert(crate::shared::widgets::WidgetState::Disabled);
    press(app.world_mut(), &[off]);
    assert_eq!(app.world().resource::<KitFocus>().0, None);
    // A modal scope: Tab walks only inside it.
    let behind = app.world_mut().spawn(checkbox(&theme, "behind", false)).id();
    let modal = app.world_mut().spawn((Node::default(), FocusScope)).id();
    let inside = app.world_mut().spawn((checkbox(&theme, "inside", false), ChildOf(modal))).id();
    app.update();
    assert_eq!(focus_order(app.world_mut()), vec![inside]);
    let _ = behind;
}

#[test]
fn the_kit_reports_when_it_wants_the_keyboard_or_the_wheel() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let f = app.world_mut().spawn(text_field(&theme, "", "", 100.0, 8, TextFilter::Any)).id();
    app.update();
    assert_eq!(*app.world().resource::<KitCapture>(), KitCapture::default());
    press(app.world_mut(), &[f]);
    app.update();
    assert!(app.world().resource::<KitCapture>().keyboard);
    let l = app.world_mut().spawn(scroll_list(&theme, &["a", "b"], None, 2)).id();
    let camera = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<HoverMap>().insert(PointerId::Mouse, [(l, HitData::new(camera, 0.0, None, None))].into_iter().collect());
    app.update();
    assert!(app.world().resource::<KitCapture>().pointer);
}

#[test]
fn an_open_list_is_rebuilt_when_the_option_texts_change() {
    let mut app = app();
    let d = open_dropdown(&mut app, &["A", "B"]);
    kit_click(app.world_mut(), d);
    app.update();
    app.world_mut().get_mut::<Dropdown>(d).unwrap().options = vec!["X".into(), "Y".into()];
    app.update();
    app.update();
    let row = popup_rows(&mut app)[0].1;
    let kid = app.world().get::<Children>(row).unwrap().iter().find_map(|k| app.world().get::<SpriteText>(k)).unwrap();
    assert_eq!(kid.text, "X");
}

#[test]
fn a_locked_hud_style_label_still_dims() {
    // Labels that are plain `Text` (the HUD's command cells) are dimmed by the shared painter.
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let cell = app.world_mut().spawn((crate::shared::widgets::WidgetState::Disabled, BackgroundColor(Color::NONE), Node::default())).id();
    let lab = app.world_mut().spawn((crate::ui::theme::ButtonText, Text::new("X"), TextColor(theme.text_on), ChildOf(cell))).id();
    app.update();
    assert_eq!(app.world().get::<TextColor>(lab).unwrap().0, theme.text_off);
}

/// The stock HUD reads these tokens and the shared painter's output for plain-`Text`
/// labels: this PR must not move them (values as on main).
#[test]
fn hud_visible_tokens_and_painter_output_are_unchanged() {
    let c = Color::srgb_u8;
    for profile in [UiProfile::Armada2, UiProfile::FleetOps] {
        let t = crate::ui::theme::Theme::from(profile);
        assert_eq!(t.text_on, c(8, 15, 19), "{profile:?}");
        assert_eq!(t.text, c(222, 232, 237), "{profile:?}");
        assert_eq!(t.text_dim, c(151, 170, 179), "{profile:?}");
        assert_eq!(t.text_off, c(95, 112, 122), "{profile:?}");
        assert_eq!(t.panel, c(10, 17, 23), "{profile:?}");
        assert_eq!(t.button, c(45, 63, 74), "{profile:?}");
        assert_eq!(t.button_hot, c(68, 91, 104), "{profile:?}");
        assert_eq!((t.text_size, t.small_size, t.micro_size, t.heading_size), (20.0, 17.0, 14.0, 22.0));
    }
    let l = Theme::default();
    assert_eq!(l.text_on, Color::srgb_u8(0, 0, 0));
    // The kit's own token is the only thing the stock skins add; LCARS keeps its look.
    assert_eq!(l.kit_text_on, l.text_on);
    assert_ne!(crate::ui::theme::Theme::from(UiProfile::Armada2).kit_text_on, crate::ui::theme::Theme::from(UiProfile::Armada2).text_on);

    // The shared painter still colours plain-Text button labels (the HUD's) text_on, or
    // text_off when the cell is disabled.
    let mut app = app();
    app.insert_resource(crate::ui::theme::Theme::from(UiProfile::Armada2));
    let theme = app.world().resource::<Theme>().clone();
    let cell = |app: &mut App, state| {
        let cell = app.world_mut().spawn((state, BackgroundColor(Color::NONE), Node::default())).id();
        app.world_mut().spawn((crate::ui::theme::ButtonText, Text::new("X"), TextColor(Color::WHITE), ChildOf(cell))).id()
    };
    let on = cell(&mut app, crate::shared::widgets::WidgetState::Normal);
    let off = cell(&mut app, crate::shared::widgets::WidgetState::Disabled);
    app.update();
    assert_eq!(app.world().get::<TextColor>(on).unwrap().0, theme.text_on);
    assert_eq!(app.world().get::<TextColor>(off).unwrap().0, theme.text_off);
}

/// HUD labels that are plain sprite text keep `text_on`; the kit's styled labels read on the
/// skin's pills; a toggle that is on keeps the dark label.
#[test]
fn label_colours_split_between_the_hud_and_the_kit() {
    use crate::render::sprite_font::{SpriteTextStyle, sprite_text};
    let mut app = app();
    app.insert_resource(crate::ui::theme::Theme::from(UiProfile::Armada2));
    let theme = app.world().resource::<Theme>().clone();
    let tile = app.world_mut().spawn((crate::shared::widgets::WidgetState::Normal, BackgroundColor(Color::NONE), Node::default())).id();
    let hud = app.world_mut().spawn((crate::ui::theme::ButtonText, sprite_text("A", 12.0, Color::WHITE), ChildOf(tile))).id();
    let pill = app.world_mut().spawn((crate::shared::widgets::WidgetState::Normal, BackgroundColor(Color::NONE), Node::default())).id();
    let kit = app.world_mut().spawn((crate::ui::theme::ButtonText, sprite_text("B", 12.0, Color::WHITE), SpriteTextStyle::default(), ChildOf(pill))).id();
    let on = app.world_mut().spawn((crate::shared::widgets::WidgetState::Normal, crate::ui::theme::Toggle { on: true }, BackgroundColor(Color::NONE), Node::default())).id();
    let lit = app.world_mut().spawn((crate::ui::theme::ButtonText, sprite_text("C", 12.0, Color::WHITE), SpriteTextStyle::default(), ChildOf(on))).id();
    // A HUD grid caption is styled (centred, wrapped) but stays `text_on`, like the tiles.
    let cell = app.world_mut().spawn((crate::shared::widgets::WidgetState::Normal, BackgroundColor(Color::NONE), Node::default())).id();
    let caption = app
        .world_mut()
        .spawn((
            crate::ui::theme::ButtonText,
            crate::render::gui_sprites::GuiButtonLabel,
            sprite_text("D", 12.0, Color::WHITE),
            SpriteTextStyle::default().centered().wrapped(52.0),
            ChildOf(cell),
        ))
        .id();
    app.update();
    let colour = |app: &App, e: Entity| app.world().get::<SpriteText>(e).unwrap().color;
    assert_eq!(colour(&app, caption), theme.text_on);
    assert_eq!(colour(&app, hud), theme.text_on);
    assert_eq!(colour(&app, kit), theme.kit_text_on);
    assert_eq!(colour(&app, lit), theme.text_on);
}

/// A dropdown whose field sits inside a scrolling, clipping container (a settings
/// page): returns (container, field).
fn dropdown_in_scrolling_page(app: &mut App, options: &[&str]) -> (Entity, Entity) {
    let theme = app.world().resource::<Theme>().clone();
    let page = app
        .world_mut()
        .spawn(Node { width: Val::Px(300.0), height: Val::Px(60.0), overflow: Overflow::scroll_y(), flex_direction: FlexDirection::Column, ..default() })
        .id();
    let d = app.world_mut().spawn((dropdown(&theme, options, 0, 200.0), ChildOf(page))).id();
    app.update();
    (page, d)
}

#[test]
fn an_open_list_is_not_inside_a_clipping_ancestor() {
    let mut app = app();
    let (page, d) = dropdown_in_scrolling_page(&mut app, &["A", "B", "C"]);
    kit_click(app.world_mut(), d);
    app.update();
    let popup = app.world_mut().query_filtered::<Entity, With<DropdownPopup>>().single(app.world()).unwrap();
    // No parent at all, so nothing above it can clip it; the field's page does clip.
    assert!(app.world().get::<ChildOf>(popup).is_none());
    assert_ne!(app.world().get::<Node>(page).unwrap().overflow, Overflow::visible());
    assert_eq!(app.world().get::<DropdownPopup>(popup).unwrap().owner, d);
    // Its rows are still its own, so a press on one is "inside" the field.
    let row = popup_rows(&mut app)[1].1;
    assert_eq!(popup_of(app.world(), row), Some(d));
    // Closing removes it with the rows.
    kit_click(app.world_mut(), d);
    app.update();
    assert!(app.world_mut().query_filtered::<Entity, With<DropdownPopup>>().iter(app.world()).next().is_none());
    // A field removed while open takes its list with it.
    kit_click(app.world_mut(), d);
    app.update();
    app.world_mut().entity_mut(d).despawn();
    app.update();
    assert!(app.world_mut().query_filtered::<Entity, With<DropdownPopup>>().iter(app.world()).next().is_none());
}

#[test]
fn outside_press_closes_a_list_of_a_field_in_a_scrolling_page() {
    let mut app = app();
    let theme = app.world().resource::<Theme>().clone();
    let other = app.world_mut().spawn(label(&theme, "elsewhere")).id();
    let (page, d) = dropdown_in_scrolling_page(&mut app, &["A", "B"]);
    kit_click(app.world_mut(), d);
    app.update();
    let row = popup_rows(&mut app)[0].1;
    press(app.world_mut(), &[row]);
    assert!(app.world().get::<Dropdown>(d).unwrap().open, "a press on a row is inside");
    assert_eq!(app.world().resource::<KitFocus>().0, Some(d), "a press on a row keeps the field focused");
    press(app.world_mut(), &[page]);
    app.update();
    assert!(!app.world().get::<Dropdown>(d).unwrap().open, "a press on the page (not the field) is outside");
    kit_click(app.world_mut(), d);
    app.update();
    press(app.world_mut(), &[other]);
    app.update();
    assert!(!app.world().get::<Dropdown>(d).unwrap().open);
    assert!(popup_rows(&mut app).is_empty());
}

#[test]
fn a_row_click_selects_exactly_once_for_a_field_in_a_scrolling_page() {
    use bevy::picking::events::PointerClick;
    use bevy::picking::pointer::{Location, PointerButton};
    let mut app = app();
    let (_page, d) = dropdown_in_scrolling_page(&mut app, &["A", "B", "C"]);
    kit_click(app.world_mut(), d);
    app.update();
    let row = popup_rows(&mut app)[2].1;
    let camera = app.world_mut().spawn_empty().id();
    app.world_mut().trigger(PointerClick {
        entity: row,
        pointer: bevy::picking::events::Pointer::new(
            PointerId::Mouse,
            Location { target: bevy::camera::NormalizedRenderTarget::None { width: 1, height: 1 }, position: Vec2::ZERO },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0.0, None, None),
        duration: std::time::Duration::ZERO,
        count: 1,
    });
    app.update();
    let dd = app.world().get::<Dropdown>(d).unwrap();
    assert_eq!((dd.selected, dd.open), (2, false));
    assert_eq!(msgs::<DropdownChanged>(&app), 1, "one change, no reopen");
    assert!(popup_rows(&mut app).is_empty());
}

#[test]
fn list_placement_follows_the_field_at_every_scale_and_flips_near_the_bottom() {
    // Field 100..140 physical px tall, list 160 px, window 1440 px high.
    for inv in [1.0, 1.0 / 1.25, 1.0 / 1.333, 0.5] {
        let (l, t, w) = popup_place(40.0, 100.0, 140.0, 200.0, 160.0, 1440.0, inv);
        assert!((l - (40.0 * inv - 1.0)).abs() < 1e-3 && (w - (200.0 * inv + 2.0)).abs() < 1e-3);
        assert!(t > 140.0 * inv, "below the field at inverse scale {inv}");
        // Near the bottom it goes above, ending before the field starts.
        let (_, t, _) = popup_place(40.0, 1350.0, 1390.0, 200.0, 160.0, 1440.0, inv);
        assert!(t + 160.0 * inv < 1350.0 * inv, "above the field at inverse scale {inv}");
        // With no room either way it moves up over the field and ends inside the window.
        let (_, t, _) = popup_place(40.0, 700.0, 740.0, 200.0, 1400.0, 1440.0, inv);
        assert!(t >= 0.0 && t + 1400.0 * inv < 1440.0 * inv, "over the field at inverse scale {inv}");
    }
}

/// A list grows for an entry longer than its field, moves left at the window's right edge and never
/// grows past the window; entries that fit leave it at the field.
#[test]
fn a_list_is_as_wide_as_its_longest_entry() {
    use super::widen;
    assert_eq!(widen(40.0, 100.0, 80.0, 800.0), (40.0, 100.0));
    assert_eq!(widen(40.0, 100.0, 160.0, 800.0), (40.0, 160.0));
    assert_eq!(widen(690.0, 100.0, 160.0, 800.0), (640.0, 160.0));
    assert_eq!(widen(690.0, 100.0, 900.0, 800.0), (0.0, 800.0));
}
