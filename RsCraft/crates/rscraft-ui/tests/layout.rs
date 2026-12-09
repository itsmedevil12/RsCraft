//! Layout and hit-testing without a GPU.

use rscraft_ui::screens::{Screen, UiState, build};
use rscraft_ui::texture::TextureSet;
use rscraft_ui::widgets::{Hotbar, ItemIcon, ListRow, ListWidget, Rect, ScrollArea, TapDrag};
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
            if screen != Screen::Hud {
                assert!(output.hits.len() >= 2, "{screen:?} has no controls");
            }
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

#[test]
fn the_video_screen_scrolls_to_the_last_option_with_done_fixed() {
    let set = fallback();
    let mut state = UiState::default();
    let size = (854.0, 480.0);
    let top = build(Screen::Video1, &set, &state, size);
    let done_y = top
        .hits
        .iter()
        .find(|hit| hit.id == "done")
        .expect("done")
        .rect
        .y;
    let visible = |output: &rscraft_ui::screens::ScreenOutput, id: &str| {
        output.hits.iter().any(|hit| hit.id == id)
    };
    assert!(
        visible(&top, "graphics"),
        "first option is visible at the top"
    );
    assert!(!visible(&top, "shadows"), "last option needs scrolling");

    state.set_scroll("video", 10_000.0);
    let bottom = build(Screen::Video1, &set, &state, size);
    assert!(visible(&bottom, "shadows"), "last option after scrolling");
    assert!(visible(&bottom, "done"), "done stays fixed");
    assert!(!visible(&bottom, "graphics"), "first option scrolled away");
    let done_after = bottom
        .hits
        .iter()
        .find(|hit| hit.id == "done")
        .expect("done")
        .rect
        .y;
    assert!((done_after - done_y).abs() < 0.01, "done did not move");

    // Every drawn row is wholly inside the list viewport.
    for hit in &bottom.hits {
        if hit.id != "done" {
            assert!(hit.rect.y >= 30.0 && hit.rect.bottom() <= bottom.scale.height - 32.0);
        }
    }
}

#[test]
fn scroll_drag_clamps_and_inertia_decays() {
    let max = 80.0;
    let mut area = ScrollArea::default();
    area.begin_drag();
    area.drag_by(1_000.0, max);
    assert_eq!(area.offset, 0.0);
    area.drag_by(-1_000.0, max);
    assert_eq!(area.offset, max);
    area.end_drag();
    assert_eq!(area.velocity, 0.0, "hitting the end stops inertia");

    let mut state = UiState::default();
    state.begin_drag("video");
    state.drag_scroll("video", -40.0, max);
    state.end_drag("video");
    let first = state.scroll("video");
    state.tick_scroll("video", max, 0.016);
    assert!(state.scroll("video") > first, "inertia keeps scrolling");
    for _ in 0..200 {
        state.tick_scroll("video", max, 0.016);
    }
    assert!(state.scroll("video") <= max);
    assert_eq!(state.velocities.get("video").copied(), Some(0.0));
}

#[test]
fn a_short_touch_is_a_tap_and_a_long_one_is_a_drag() {
    let mut gesture = TapDrag::default();
    gesture.down((10.0, 10.0));
    gesture.moved((12.0, 13.0));
    assert!(!gesture.is_drag());
    assert!(gesture.up(), "3.6 px is a tap");

    gesture.down((10.0, 10.0));
    gesture.moved((10.0, 4.0));
    gesture.moved((10.0, -14.0));
    assert!(gesture.is_drag());
    assert!(!gesture.up(), "24 px is a drag");
}

#[test]
fn hotbar_uses_the_189_pixel_geometry() {
    let hotbar = Hotbar::at_bottom(427.0, 240.0);
    assert!(
        (hotbar.rect.y - 218.0).abs() < 0.01,
        "flush with the bottom"
    );
    for index in 0..9 {
        let slot = hotbar.slot_rect(index);
        assert!((slot.x - (hotbar.rect.x + 3.0 + index as f32 * 20.0)).abs() < 0.01);
        assert!((slot.y - 221.0).abs() < 0.01);
        assert!((slot.w - 20.0).abs() < 0.01 && (slot.h - 20.0).abs() < 0.01);
    }
    let scale = UiScale::fit(854.0, 480.0);
    assert_eq!(scale.factor.fract(), 0.0, "one integer GUI scale");
    assert!((hotbar.rect.w - 182.0).abs() < 0.01);
}

fn hit_ids(output: &rscraft_ui::screens::ScreenOutput) -> Vec<String> {
    output.hits.iter().map(|hit| hit.id.clone()).collect()
}

#[test]
fn escape_menu_matches_the_189_rows_and_disables_lan() {
    let set = jar_or_fallback();
    let state = UiState::default();
    let output = build(Screen::Escape, &set, &state, (854.0, 480.0));
    for id in [
        "back",
        "achievements",
        "statistics",
        "options",
        "lan",
        "save_quit",
    ] {
        assert!(hit_ids(&output).contains(&(id.to_owned())), "{id}");
    }
    let lan = output.hits.iter().find(|hit| hit.id == "lan").unwrap();
    assert!(!lan.enabled, "Open to LAN is greyed out");
    let back = output.hits.iter().find(|hit| hit.id == "back").unwrap();
    let achievements = output
        .hits
        .iter()
        .find(|hit| hit.id == "achievements")
        .unwrap();
    let statistics = output
        .hits
        .iter()
        .find(|hit| hit.id == "statistics")
        .unwrap();
    assert!((back.rect.w - 200.0).abs() < 0.01);
    assert!((achievements.rect.w - 98.0).abs() < 0.01);
    assert!((statistics.rect.x - (achievements.rect.right() + 4.0)).abs() < 0.01);
    assert!(achievements.rect.y > back.rect.bottom());
    let options = output.hits.iter().find(|hit| hit.id == "options").unwrap();
    assert!(options.rect.y > achievements.rect.bottom() + 20.0);
}

#[test]
fn survival_inventory_has_vanilla_slots_and_no_offhand() {
    let set = jar_or_fallback();
    let state = UiState::default();
    let output = build(Screen::SurvivalInventory, &set, &state, (854.0, 480.0));
    let ids = hit_ids(&output);
    for index in 0..4 {
        assert!(ids.contains(&format!("inv_armor_{index}")));
    }
    for index in 0..4 {
        assert!(ids.contains(&format!("inv_craft_{index}")));
    }
    assert_eq!(
        ids.iter().filter(|id| id.starts_with("inv_main_")).count(),
        27
    );
    assert_eq!(
        ids.iter()
            .filter(|id| id.starts_with("inv_hotbar_"))
            .count(),
        9
    );
    assert!(ids.contains(&"inv_result".to_owned()));
    assert!(!ids.iter().any(|id| id.contains("offhand")));
    // The hotbar row sits below the main grid.
    let main = output
        .hits
        .iter()
        .find(|hit| hit.id == "inv_main_26")
        .unwrap();
    let hotbar = output
        .hits
        .iter()
        .find(|hit| hit.id == "inv_hotbar_0")
        .unwrap();
    assert!(hotbar.rect.y > main.rect.y);
}

#[test]
fn creative_inventory_is_data_driven_and_has_a_9x5_grid() {
    let set = jar_or_fallback();
    let state = UiState::default();
    assert_eq!(rscraft_ui::content::TABS[0].title, "Building Blocks");
    assert!(rscraft_ui::content::tab_items(0).len() >= 20);
    for index in 0..rscraft_ui::content::TABS.len() {
        assert!(
            !rscraft_ui::content::tab_items(index).is_empty(),
            "tab {index} has no items"
        );
    }
    let output = build(Screen::CreativeInventory, &set, &state, (854.0, 480.0));
    let ids = hit_ids(&output);
    for index in 0..rscraft_ui::content::TABS.len() {
        assert!(ids.contains(&format!("tab_{index}")), "tab {index}");
    }
    assert_eq!(
        ids.iter()
            .filter(|id| id.starts_with("creative_hotbar_"))
            .count(),
        9
    );
    assert!(rscraft_ui::content::tab_items(0).len() > 45, "full list");
    assert_eq!(
        ids.iter()
            .filter(|id| id.starts_with("creative_") && !id.contains("hotbar"))
            .count(),
        45,
        "only the 9x5 viewport is hit-testable"
    );
    assert!(!ids.contains(&"creative_45".to_owned()));
}

#[test]
fn block_icons_are_isometric_and_cached() {
    let set = jar_or_fallback();
    if !matches!(set.source, rscraft_ui::texture::Source::Jar(_)) {
        return;
    }
    let stone = rscraft_items::item::ItemId::STONE;
    let stick = rscraft_items::item::ItemId::STICK;
    let block = set.item_icon(stone, 0, false).expect("stone icon");
    assert_eq!(
        block,
        set.item_icon(stone, 0, false).expect("cached"),
        "built once"
    );
    let stick_icon = set.item_icon(stick, 0, false).expect("stick icon");
    // An enchanted icon has a different baked texture than the plain one.
    let enchanted = rscraft_items::item::ItemId::new(403);
    let plain = set.item_icon(enchanted, 0, false).expect("book");
    let shiny = set.item_icon(enchanted, 0, true).expect("glint book");
    assert_ne!(plain, shiny);
    assert_ne!(block, stick_icon);
    let texture = set.get(block).expect("icon texture");
    assert_eq!(texture.width, 32);
    let alpha = |x: u32, y: u32| texture.pixels[((y * 32 + x) * 4 + 3) as usize];
    // An isometric cube leaves the four corners transparent.
    for (x, y) in [(0, 0), (31, 0), (0, 31), (31, 31)] {
        assert_eq!(alpha(x, y), 0, "corner {x},{y} is opaque");
    }
    assert!(alpha(16, 16) > 0, "icon centre is empty");
}

#[test]
fn hud_draws_bars_crosshair_and_item_name() {
    let set = jar_or_fallback();
    let state = UiState::default();
    let output = build(Screen::Hud, &set, &state, (854.0, 480.0));
    assert!(output.list.commands.iter().any(|command| matches!(
        command,
        rscraft_ui::DrawCommand::Text { text, .. } if text == "Birch Wood Planks"
    )));
    let mut quiet = UiState::default();
    quiet.hud.name_alpha = 0.0;
    let without = build(Screen::Hud, &set, &quiet, (854.0, 480.0));
    assert!(!without.list.commands.iter().any(|command| matches!(
        command,
        rscraft_ui::DrawCommand::Text { text, .. } if text == "Birch Wood Planks"
    )));
    // Hearts, hunger and XP use the icons texture.
    let icons = set.hud_icons.expect("icons.png");
    let quads = output
        .list
        .commands
        .iter()
        .filter(|command| matches!(command, rscraft_ui::DrawCommand::Quad { texture, .. } if *texture == icons))
        .count();
    assert!(quads >= 23, "only {quads} HUD sprites");
}

#[test]
fn phone_hit_areas_are_at_least_48_dp() {
    let set = jar_or_fallback();
    let state = UiState::default();
    for size in [(1080.0, 2340.0), (2340.0, 1080.0)] {
        for screen in [
            Screen::Escape,
            Screen::SurvivalInventory,
            Screen::CreativeInventory,
        ] {
            let output = build(screen, &set, &state, size);
            let factor = output.scale.factor;
            for hit in &output.hits {
                assert!(
                    hit.rect.w * factor >= 48.0 - 0.01 && hit.rect.h * factor >= 48.0 - 0.01,
                    "{screen:?} {} is {}x{} dp",
                    hit.id,
                    hit.rect.w * factor,
                    hit.rect.h * factor
                );
            }
        }
    }
}

#[test]
fn every_creative_entry_has_a_rendered_icon() {
    let set = jar_or_fallback();
    if !matches!(set.source, rscraft_ui::texture::Source::Jar(_)) {
        return;
    }
    let mut missing = Vec::new();
    for index in 0..rscraft_ui::content::TABS.len() {
        for entry in rscraft_ui::content::tab_items(index) {
            let Some(icon) = set.item_icon(entry.item, entry.damage, false) else {
                missing.push(format!("{:?}:{} no texture", entry.item, entry.damage));
                continue;
            };
            let texture = set.get(icon).expect("icon");
            if !texture.pixels.chunks(4).any(|px| px[3] > 0) {
                missing.push(format!("{:?}:{} transparent", entry.item, entry.damage));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "{} icons missing: {:?}",
        missing.len(),
        &missing[..missing.len().min(10)]
    );
}
