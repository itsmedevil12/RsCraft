//! Layout and hit-testing without a GPU.

use rscraft_ui::screens::{Screen, UiState, build};
use rscraft_ui::texture::TextureSet;
use rscraft_ui::widgets::{Hotbar, ItemIcon, ListRow, ListWidget, Rect};
use rscraft_ui::{Color, UiScale};

fn fallback() -> TextureSet {
    TextureSet::fallback()
}

fn jar_or_fallback() -> TextureSet {
    TextureSet::cached_jar_path()
        .and_then(|path| TextureSet::from_jar(path).ok())
        .unwrap_or_else(TextureSet::fallback)
}

#[test]
fn every_screen_builds_at_three_sizes_and_hits_stay_on_screen() {
    let set = fallback();
    let state = UiState::default();
    for size in [(854.0, 480.0), (2340.0, 1080.0), (1080.0, 2340.0)] {
        for screen in Screen::ALL {
            let output = build(screen, &set, &state, size);
            assert!(!output.list.is_empty(), "{screen:?} drew nothing");
            assert!(output.hits.len() >= 2, "{screen:?} has no controls");
            for hit in &output.hits {
                assert!(
                    hit.rect.x >= 0.0
                        && hit.rect.y >= 0.0
                        && hit.rect.right() <= output.scale.width + 0.01
                        && hit.rect.bottom() <= output.scale.height + 0.01,
                    "{screen:?} {:?} {:?} outside {:?}",
                    hit.id,
                    hit.rect,
                    output.scale
                );
                assert!(!hit.id.is_empty());
            }
        }
    }
}

#[test]
fn the_jar_and_the_fallback_produce_the_same_controls() {
    let fallback = build(
        Screen::Title,
        &fallback(),
        &UiState::default(),
        (854.0, 480.0),
    );
    let jar = build(
        Screen::Title,
        &jar_or_fallback(),
        &UiState::default(),
        (854.0, 480.0),
    );
    let ids: Vec<_> = fallback.hits.iter().map(|h| h.id.as_str()).collect();
    let jar_ids: Vec<_> = jar.hits.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(ids, jar_ids);
}

#[test]
fn title_buttons_are_centered_and_hit_through_the_scale() {
    let set = fallback();
    let state = UiState::default();
    let output = build(Screen::Title, &set, &state, (854.0, 480.0));
    assert_eq!(output.scale.factor, 2.0);
    let single = output
        .hits
        .iter()
        .find(|h| h.id == "singleplayer")
        .expect("singleplayer");
    assert!((single.rect.w - 200.0).abs() < 0.01);
    assert!((single.rect.center().0 - output.scale.width * 0.5).abs() < 0.01);

    let physical = (
        single.rect.center().0 * output.scale.factor,
        single.rect.center().1 * output.scale.factor,
    );
    assert_eq!(output.hit_id(physical), Some("singleplayer"));
    // Above the button is a different hit (or none), never singleplayer.
    let above = (physical.0, physical.1 - 30.0);
    assert_ne!(output.hit_id(above), Some("singleplayer"));
}

#[test]
fn a_world_row_is_hit_at_its_row_position() {
    let set = fallback();
    let state = UiState::default();
    let output = build(Screen::SelectWorld, &set, &state, (854.0, 480.0));
    // Logical (10, 70) is in the second row (rows start at y = 30, height 36).
    let physical = (10.0 * 2.0, 70.0 * 2.0);
    assert_eq!(output.hit_id(physical), Some("world:1"));
}

#[test]
fn a_language_row_is_hit_and_selection_does_not_move_it() {
    let set = fallback();
    let state = UiState {
        language_selected: Some(2),
        ..UiState::default()
    };
    let output = build(Screen::Language, &set, &state, (854.0, 480.0));
    let physical = (213.0 * 2.0, 36.0 * 2.0);
    let id = output.hit_id(physical).expect("a language row");
    assert!(id.starts_with("lang:"), "{id}");
}

#[test]
fn list_scrolling_clamps_and_changes_the_hit_row() {
    let mut list = ListWidget::new(
        Rect::new(0.0, 0.0, 100.0, 40.0),
        20.0,
        (0..10).map(|i| ListRow::new(format!("row {i}"))).collect(),
    );
    assert_eq!(list.hit((5.0, 5.0)), Some(0));
    list.scroll_by(20.0);
    assert_eq!(list.hit((5.0, 5.0)), Some(1));
    list.scroll_by(-1000.0);
    assert_eq!(list.scroll, 0.0);
    list.scroll_by(1000.0);
    assert_eq!(list.scroll, list.max_scroll());
}

#[test]
fn the_hotbar_is_centered_and_hit_testable_on_a_phone() {
    let scale = UiScale::fit(2340.0, 1080.0);
    let hotbar = Hotbar::at_bottom(scale.width, scale.height);
    assert!((hotbar.rect.center().0 - scale.width * 0.5).abs() < 0.01);
    assert_eq!(hotbar.hit(hotbar.slot_rect(8).center()), Some(8));
    let state = UiState {
        pointer: (
            hotbar.slot_rect(3).center().0 * scale.factor,
            hotbar.slot_rect(3).center().1 * scale.factor,
        ),
        ..UiState::default()
    };
    assert_eq!(
        scale.to_logical(state.pointer.0, state.pointer.1),
        hotbar.slot_rect(3).center()
    );
}

#[test]
fn item_icons_can_be_drawn_without_a_jar() {
    let set = fallback();
    let mut hotbar = Hotbar::at_bottom(427.0, 240.0);
    hotbar.selected = 1;
    hotbar.items[0] = Some(ItemIcon::colored(Color::rgb(120, 120, 120), Some(64)));
    hotbar.items[1] = Some(ItemIcon::colored(Color::rgb(110, 80, 50), None));
    let mut list = rscraft_ui::DrawList::new();
    hotbar.draw(&mut list, &set);
    assert!(list.len() >= 5, "hotbar frame plus slots: {}", list.len());
}

#[test]
fn text_measurement_and_ellipsis_work_with_the_fallback_font() {
    let set = fallback();
    let width = set.font.width("Hello", 1.0);
    assert!(width > 20.0);
    let clipped = set.font.ellipsize("A very long button label", 60.0, 1.0);
    assert!(set.font.width(&clipped, 1.0) <= 60.0);
    assert!(clipped.ends_with("..."));
}
