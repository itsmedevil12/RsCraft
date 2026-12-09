//! The 1.8.9 screens rebuilt from the reference screenshots.
//!
//! Each screen builds a [`DrawList`] plus the [`Hit`] rectangles of its
//! controls. Input code maps a touch/mouse position through [`UiScale`] and
//! looks up the hit; no widget owns a GPU handle.

use crate::draw::{Color, DrawList};
use crate::scale::UiScale;
use crate::texture::TextureSet;
use crate::theme;
use crate::widgets::{ButtonState, ListRow, ListWidget, Rect, draw_button, draw_slider};
use std::collections::BTreeMap;

/// Every screen in the reference set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    SelectWorld,
    Multiplayer,
    Options,
    Video1,
    Video2,
    Controls,
    Sound,
    Chat,
    Skin,
    Language,
    ResourcePacks,
    Snooper,
}

impl Screen {
    pub const ALL: [Screen; 13] = [
        Screen::Title,
        Screen::SelectWorld,
        Screen::Multiplayer,
        Screen::Options,
        Screen::Video1,
        Screen::Video2,
        Screen::Controls,
        Screen::Sound,
        Screen::Chat,
        Screen::Skin,
        Screen::Language,
        Screen::ResourcePacks,
        Screen::Snooper,
    ];

    pub fn file_name(self) -> &'static str {
        match self {
            Screen::Title => "title",
            Screen::SelectWorld => "select-world",
            Screen::Multiplayer => "multiplayer",
            Screen::Options => "options",
            Screen::Video1 => "video-1",
            Screen::Video2 => "video-2",
            Screen::Controls => "controls",
            Screen::Sound => "sound",
            Screen::Chat => "chat",
            Screen::Skin => "skin",
            Screen::Language => "language",
            Screen::ResourcePacks => "resource-packs",
            Screen::Snooper => "snooper",
        }
    }
}

/// Mutable UI values a caller keeps between frames (selections, scrolls,
/// toggle states and slider values).
#[derive(Clone, Debug)]
pub struct UiState {
    /// Latest pointer position, in physical pixels.
    pub pointer: (f32, f32),
    pub pressed: bool,
    pub world_selected: Option<usize>,
    pub server_selected: Option<usize>,
    pub language_selected: Option<usize>,
    pub pack_selected: Option<usize>,
    /// Per-list scroll offsets, keyed by screen/list name.
    pub scrolls: BTreeMap<&'static str, f32>,
    /// Toggle overrides; missing keys fall back to each screen's default.
    pub toggles: BTreeMap<&'static str, bool>,
    /// Slider overrides in 0..=1.
    pub sliders: BTreeMap<&'static str, f32>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            pointer: (-1.0, -1.0),
            pressed: false,
            world_selected: Some(0),
            server_selected: None,
            language_selected: None,
            pack_selected: Some(0),
            scrolls: BTreeMap::new(),
            toggles: BTreeMap::new(),
            sliders: BTreeMap::new(),
        }
    }
}

impl UiState {
    pub fn scroll(&self, key: &'static str) -> f32 {
        self.scrolls.get(key).copied().unwrap_or(0.0)
    }

    pub fn set_scroll(&mut self, key: &'static str, value: f32) {
        self.scrolls.insert(key, value.max(0.0));
    }

    pub fn toggle(&self, key: &'static str, default: bool) -> bool {
        self.toggles.get(key).copied().unwrap_or(default)
    }

    pub fn set_toggle(&mut self, key: &'static str, value: bool) {
        self.toggles.insert(key, value);
    }

    pub fn slider(&self, key: &'static str, default: f32) -> f32 {
        self.sliders.get(key).copied().unwrap_or(default)
    }

    pub fn set_slider(&mut self, key: &'static str, value: f32) {
        self.sliders.insert(key, value.clamp(0.0, 1.0));
    }
}

/// One interactive rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub rect: Rect,
    pub enabled: bool,
}

/// The draw list and hit targets for one frame of a screen.
#[derive(Clone, Debug)]
pub struct ScreenOutput {
    pub list: DrawList,
    pub hits: Vec<Hit>,
    pub scale: UiScale,
}

impl ScreenOutput {
    /// The topmost hit at a physical pointer position.
    pub fn hit(&self, physical: (f32, f32)) -> Option<&Hit> {
        let (x, y) = self.scale.to_logical(physical.0, physical.1);
        self.hits.iter().rev().find(|hit| hit.rect.contains((x, y)))
    }

    pub fn hit_id(&self, physical: (f32, f32)) -> Option<&str> {
        self.hit(physical).map(|hit| hit.id.as_str())
    }
}

/// Build `screen` for a physical window size.
pub fn build(
    screen: Screen,
    set: &TextureSet,
    state: &UiState,
    physical: (f32, f32),
) -> ScreenOutput {
    let scale = UiScale::fit(physical.0, physical.1);
    let mut ctx = Ctx {
        list: DrawList::new(),
        set,
        state,
        w: scale.width,
        h: scale.height,
        pointer: scale.to_logical(state.pointer.0, state.pointer.1),
        hits: Vec::new(),
    };
    match screen {
        Screen::Title => title(&mut ctx),
        Screen::SelectWorld => select_world(&mut ctx),
        Screen::Multiplayer => multiplayer(&mut ctx),
        Screen::Options => options(&mut ctx),
        Screen::Video1 => video(&mut ctx, false),
        Screen::Video2 => video(&mut ctx, true),
        Screen::Controls => controls(&mut ctx),
        Screen::Sound => sound(&mut ctx),
        Screen::Chat => chat(&mut ctx),
        Screen::Skin => skin(&mut ctx),
        Screen::Language => language(&mut ctx),
        Screen::ResourcePacks => resource_packs(&mut ctx),
        Screen::Snooper => snooper(&mut ctx),
    }
    ScreenOutput {
        list: ctx.list,
        hits: ctx.hits,
        scale,
    }
}

struct Ctx<'a> {
    list: DrawList,
    set: &'a TextureSet,
    state: &'a UiState,
    w: f32,
    h: f32,
    pointer: (f32, f32),
    hits: Vec<Hit>,
}

impl Ctx<'_> {
    fn background(&mut self) {
        if let Some(tex) = self.set.background {
            let tile = 32.0;
            let rows = (self.h / tile).ceil() as i32;
            let cols = (self.w / tile).ceil() as i32;
            for row in 0..rows {
                for col in 0..cols {
                    self.list.quad(
                        tex,
                        col as f32 * tile,
                        row as f32 * tile,
                        tile,
                        tile,
                        [0.0, 0.0, 1.0, 1.0],
                        Color::WHITE,
                    );
                }
            }
        } else {
            self.list.rect(0.0, 0.0, self.w, self.h, theme::DIRT);
            // A subtle deterministic pattern so flat fallback still reads as
            // a background rather than a void.
            let mut seed = 0x1234_5678u32;
            for row in 0..(self.h / 16.0).ceil() as i32 {
                for col in 0..(self.w / 16.0).ceil() as i32 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let shade = ((seed >> 24) & 7) as u8;
                    let color = Color::rgba(20 + shade * 3, 14 + shade * 2, 10 + shade, 120);
                    self.list
                        .rect(col as f32 * 16.0, row as f32 * 16.0, 16.0, 16.0, color);
                }
            }
        }
    }

    fn title(&mut self, text: &str) {
        self.text_center(8.0, text, theme::TEXT);
    }

    fn text_center(&mut self, y: f32, text: &str, color: Color) {
        let width = self.set.font.width(text, 1.0);
        self.list.text((self.w - width) * 0.5, y, text, color);
    }

    fn right_text(&mut self, y: f32, text: &str, color: Color) {
        let width = self.set.font.width(text, 1.0);
        self.list.text(self.w - width - 4.0, y, text, color);
    }

    fn text(&mut self, x: f32, y: f32, text: &str, color: Color) {
        self.list.text(x, y, text, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn button(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        enabled: bool,
    ) {
        let rect = Rect::new(x, y, w, h);
        let state = ButtonState::for_pointer(rect, self.pointer, enabled);
        draw_button(&mut self.list, self.set, rect, label, state);
        self.hits.push(Hit {
            id: id.to_owned(),
            rect,
            enabled,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn toggle(&mut self, id: &'static str, x: f32, y: f32, w: f32, h: f32, label: &str, on: bool) {
        let text = format!("{label}: {}", if on { "ON" } else { "OFF" });
        self.button(id, x, y, w, h, &text, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn slider(
        &mut self,
        id: &'static str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        value: f32,
    ) {
        let rect = Rect::new(x, y, w, h);
        let state = ButtonState::for_pointer(rect, self.pointer, true);
        draw_slider(&mut self.list, self.set, rect, label, value, state);
        self.hits.push(Hit {
            id: id.to_owned(),
            rect,
            enabled: true,
        });
    }

    fn list(
        &mut self,
        key: &'static str,
        rect: Rect,
        row_height: f32,
        rows: Vec<ListRow>,
        selected: Option<usize>,
        id_prefix: &'static str,
    ) -> ListWidget {
        let mut widget = ListWidget::new(rect, row_height, rows);
        widget.scroll = self.state.scroll(key).min(widget.max_scroll());
        widget.selected = selected;
        widget.draw(&mut self.list, self.set, self.pointer);
        for index in widget.visible_range() {
            if let Some(row) = widget.row_rect(index) {
                let clipped = Rect::new(
                    row.x,
                    row.y.max(rect.y),
                    row.w,
                    (row.bottom().min(rect.bottom()) - row.y.max(rect.y)).max(0.0),
                );
                if clipped.h > 0.0 {
                    self.hits.push(Hit {
                        id: format!("{id_prefix}{index}"),
                        rect: clipped,
                        enabled: true,
                    });
                }
            }
        }
        widget
    }

    fn wrapped(&mut self, x: f32, y: f32, max_width: f32, text: &str, color: Color) -> f32 {
        let mut line = String::new();
        let mut cursor = y;
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if self.set.font.width(&candidate, 1.0) > max_width && !line.is_empty() {
                self.list.text(x, cursor, &line, color);
                cursor += self.set.font.line_height() + 1.0;
                line = word.to_owned();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            self.list.text(x, cursor, &line, color);
            cursor += self.set.font.line_height() + 1.0;
        }
        cursor
    }

    fn panel(&mut self, rect: Rect) {
        self.list.rect(rect.x, rect.y, rect.w, rect.h, theme::PANEL);
        self.list
            .rect(rect.x, rect.y, rect.w, 1.0, theme::PANEL_BORDER);
        self.list.rect(
            rect.x,
            rect.bottom() - 1.0,
            rect.w,
            1.0,
            theme::PANEL_BORDER,
        );
    }
}

fn two_columns(w: f32) -> (f32, f32) {
    // 150-wide columns with the reference's 7px gutter.
    let total = 307.0;
    let left = (w - total) * 0.5;
    (left, left + 157.0)
}

fn centered(w: f32, button_width: f32) -> f32 {
    (w - button_width) * 0.5
}

fn sample_worlds() -> Vec<ListRow> {
    let mut rows = Vec::new();
    for (name, folder, date, color) in [
        (
            "Survival World",
            "survival",
            "2 days ago",
            Color::rgb(0x6A, 0x8A, 0x4A),
        ),
        (
            "Creative Build",
            "creative",
            "Last played: 1 week ago",
            Color::rgb(0x8A, 0x7A, 0x5A),
        ),
        (
            "Redstone Lab",
            "redstone",
            "Last played: 3 weeks ago",
            Color::rgb(0x8A, 0x5A, 0x5A),
        ),
        (
            "Flat Test",
            "flat",
            "Last played: 2 months ago",
            Color::rgb(0x5A, 0x7A, 0x8A),
        ),
    ] {
        let mut row = ListRow::new(name);
        row.subtitle = Some(format!("{folder}  {date}"));
        row.icon_color = color;
        rows.push(row);
    }
    rows
}

fn sample_servers() -> Vec<ListRow> {
    let mut rows = Vec::new();
    for (name, motd, players, ping) in [
        ("Local Test Server", "A flat world for testing", "1/8", 5),
        ("Creative Sandbox", "Build anything", "12/40", 4),
        ("Survival Friends", "Whitelist only", "3/10", 3),
        ("LAN World", "Scanning...", "?", 1),
    ] {
        let mut row = ListRow::new(name);
        row.subtitle = Some(motd.to_owned());
        row.right = Some(players.to_owned());
        row.icon_color = Color::rgb(0x55, 0x66, 0x77);
        row.ping = Some(ping);
        rows.push(row);
    }
    rows
}

fn title(ctx: &mut Ctx<'_>) {
    if let Some(panorama) = ctx.set.panorama {
        ctx.list.quad(
            panorama,
            0.0,
            0.0,
            ctx.w,
            ctx.h,
            [0.0, 0.0, 1.0, 1.0],
            Color::WHITE,
        );
        ctx.list
            .rect(0.0, 0.0, ctx.w, ctx.h, Color::rgba(0, 0, 0, 70));
    } else {
        ctx.background();
    }

    if let Some(logo) = ctx.set.logo {
        // 1.8's `title/minecraft.png` holds the logo in two 155x44 strips:
        // left at v=0 and right at v=45.
        let width = 274.0;
        let height = 44.0;
        let x = (ctx.w - width) * 0.5;
        let half = width * 0.5;
        ctx.list.quad(
            logo,
            x,
            27.0,
            half,
            height,
            [0.0, 0.0, 155.0 / 256.0, 44.0 / 256.0],
            Color::WHITE,
        );
        ctx.list.quad(
            logo,
            x + half,
            27.0,
            half,
            height,
            [0.0, 45.0 / 256.0, 155.0 / 256.0, 89.0 / 256.0],
            Color::WHITE,
        );
    } else {
        let text = "RSCRAFT";
        let width = ctx.set.font.width(text, 4.0);
        ctx.list.text_with(
            (ctx.w - width) * 0.5,
            42.0,
            text,
            Color::rgb(0xDD, 0xDD, 0xDD),
            4.0,
            0.0,
            true,
        );
    }

    let splash = "Now with 100% more Rust!";
    ctx.list.text_with(
        ctx.w * 0.60,
        62.0,
        splash,
        theme::TEXT_YELLOW,
        1.0,
        -20.0,
        true,
    );

    let x = centered(ctx.w, 200.0);
    ctx.button("singleplayer", x, 110.0, 200.0, 20.0, "Singleplayer", true);
    ctx.button("multiplayer", x, 132.0, 200.0, 20.0, "Multiplayer", true);
    ctx.button("realms", x, 157.0, 200.0, 20.0, "Minecraft Realms", true);

    let lang_x = ctx.w * 0.5 - 124.0;
    ctx.button("language", lang_x, 193.0, 20.0, 20.0, "", true);
    // A small globe, drawn with two colours because the jar ships no icon for
    // this button (the fallback has no pixels either).
    ctx.list.rect(
        lang_x + 4.0,
        197.0,
        12.0,
        12.0,
        Color::rgb(0x4A, 0x86, 0xC8),
    );
    ctx.list
        .rect(lang_x + 6.0, 199.0, 4.0, 3.0, Color::rgb(0x5C, 0xB8, 0x5C));
    ctx.list
        .rect(lang_x + 11.0, 202.0, 3.0, 4.0, Color::rgb(0x5C, 0xB8, 0x5C));
    ctx.list
        .rect(lang_x + 7.0, 206.0, 2.0, 2.0, Color::rgb(0x5C, 0xB8, 0x5C));
    ctx.button(
        "options",
        lang_x + 29.0,
        193.0,
        94.0,
        20.0,
        "Options...",
        true,
    );
    ctx.button("quit", lang_x + 126.0, 193.0, 94.0, 20.0, "Quit Game", true);

    ctx.text(4.0, ctx.h - 12.0, "RsCraft 0.1", theme::TEXT);
    ctx.right_text(ctx.h - 12.0, "Not affiliated with Mojang", theme::TEXT);
}

fn select_world(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Select World");
    let list = ctx.list(
        "worlds",
        Rect::new(4.0, 30.0, ctx.w - 8.0, 144.0),
        36.0,
        sample_worlds(),
        ctx.state.world_selected,
        "world:",
    );
    let selected = list.selected;
    let _ = list;

    let (left, right) = two_columns(ctx.w);
    ctx.button(
        "play",
        left,
        188.0,
        150.0,
        20.0,
        "Play Selected World",
        selected.is_some(),
    );
    ctx.button(
        "create",
        right,
        188.0,
        150.0,
        20.0,
        "Create New World",
        true,
    );
    let small = 72.0;
    let start = (ctx.w - (4.0 * small + 3.0 * 5.0)) * 0.5;
    for (i, label) in ["Rename", "Delete", "Re-Create", "Cancel"]
        .iter()
        .enumerate()
    {
        let enabled = i == 3 || selected.is_some();
        ctx.button(
            match i {
                0 => "rename",
                1 => "delete",
                2 => "recreate",
                _ => "cancel",
            },
            start + i as f32 * (small + 5.0),
            212.0,
            small,
            20.0,
            label,
            enabled,
        );
    }
}

fn multiplayer(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Play Multiplayer");
    ctx.list(
        "servers",
        Rect::new(0.0, 30.0, ctx.w, 146.0),
        36.0,
        sample_servers(),
        ctx.state.server_selected,
        "server:",
    );

    let width = 100.0;
    let start = (ctx.w - (3.0 * width + 2.0 * 5.0)) * 0.5;
    for (i, label) in ["Join Server", "Direct Connect", "Add server"]
        .iter()
        .enumerate()
    {
        ctx.button(
            match i {
                0 => "join",
                1 => "direct",
                _ => "add",
            },
            start + i as f32 * (width + 5.0),
            188.0,
            width,
            20.0,
            label,
            i != 0 || ctx.state.server_selected.is_some(),
        );
    }
    let small = 72.0;
    let start = (ctx.w - (4.0 * small + 3.0 * 5.0)) * 0.5;
    for (i, label) in ["Edit", "Delete", "Refresh", "Cancel"].iter().enumerate() {
        let enabled = i == 2 || i == 3 || ctx.state.server_selected.is_some();
        ctx.button(
            match i {
                0 => "edit",
                1 => "delete",
                2 => "refresh",
                _ => "cancel",
            },
            start + i as f32 * (small + 5.0),
            212.0,
            small,
            20.0,
            label,
            enabled,
        );
    }
}

fn options(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Options");
    let (left, right) = two_columns(ctx.w);
    ctx.slider("fov", left, 28.0, 150.0, 20.0, "FOV: Normal", 0.5);
    ctx.toggle(
        "realms",
        right,
        28.0,
        150.0,
        20.0,
        "Realms Notifications",
        true,
    );

    let rows = [
        (
            "skin",
            "Skin Customization...",
            "super-secret",
            "Super Secret Settings...",
        ),
        (
            "sound",
            "Music & Sounds...",
            "broadcast",
            "Broadcast Settings...",
        ),
        ("video", "Video Settings...", "controls", "Controls..."),
        ("language", "Language...", "chat", "Chat Settings..."),
        (
            "packs",
            "Resource Packs...",
            "snooper",
            "Snooper Settings...",
        ),
    ];
    for (i, (lid, llabel, rid, rlabel)) in rows.iter().enumerate() {
        let y = 54.0 + i as f32 * 24.0;
        ctx.button(lid, left, y, 150.0, 20.0, llabel, true);
        ctx.button(rid, right, y, 150.0, 20.0, rlabel, true);
    }
    ctx.button(
        "done",
        centered(ctx.w, 200.0),
        ctx.h - 28.0,
        200.0,
        20.0,
        "Done",
        true,
    );
}

fn video(ctx: &mut Ctx<'_>, page2: bool) {
    ctx.background();
    ctx.title("Video Settings");
    let (left, right) = two_columns(ctx.w);
    let y = |row: usize| 38.0 + row as f32 * 24.0;
    if !page2 {
        ctx.button("graphics", left, y(0), 150.0, 20.0, "Graphics: Fancy", true);
        ctx.button(
            "smooth",
            left,
            y(1),
            150.0,
            20.0,
            "Smooth Lighting: Maximum",
            true,
        );
        ctx.button(
            "anaglyph",
            left,
            y(2),
            150.0,
            20.0,
            "3D Anaglyph: OFF",
            true,
        );
        ctx.button("guiscale", left, y(3), 150.0, 20.0, "GUI Scale: Auto", true);
        ctx.button("clouds", left, y(4), 150.0, 20.0, "Clouds: Fancy", true);
        ctx.button(
            "fullscreen",
            left,
            y(5),
            150.0,
            20.0,
            "Fullscreen: OFF",
            true,
        );
        ctx.slider("mipmap", left, y(6), 150.0, 20.0, "Mipmap Levels: 4", 1.0);

        ctx.slider(
            "render",
            right,
            y(0),
            150.0,
            20.0,
            "Render Distance: 12 chunks",
            0.75,
        );
        ctx.slider(
            "fps",
            right,
            y(1),
            150.0,
            20.0,
            "Max Framerate: 120 fps",
            0.5,
        );
        ctx.button(
            "bobbing",
            right,
            y(2),
            150.0,
            20.0,
            "View Bobbing: ON",
            true,
        );
        ctx.slider(
            "brightness",
            right,
            y(3),
            150.0,
            20.0,
            "Brightness: Moody",
            0.2,
        );
        ctx.button(
            "particles",
            right,
            y(4),
            150.0,
            20.0,
            "Particles: All",
            true,
        );
        ctx.button("vsync", right, y(5), 150.0, 20.0, "Use VSync: ON", true);
        ctx.button(
            "alt",
            right,
            y(6),
            150.0,
            20.0,
            "Alternate Blocks: ON",
            true,
        );
    } else {
        ctx.button(
            "smooth",
            left,
            y(0),
            150.0,
            20.0,
            "Smooth Lighting: Maximum",
            true,
        );
        ctx.button(
            "anaglyph",
            left,
            y(1),
            150.0,
            20.0,
            "3D Anaglyph: OFF",
            true,
        );
        ctx.button("guiscale", left, y(2), 150.0, 20.0, "GUI Scale: Auto", true);
        ctx.button("clouds", left, y(3), 150.0, 20.0, "Clouds: Fancy", true);
        ctx.button(
            "fullscreen",
            left,
            y(4),
            150.0,
            20.0,
            "Fullscreen: OFF",
            true,
        );
        ctx.slider("mipmap", left, y(5), 150.0, 20.0, "Mipmap Levels: 4", 1.0);
        ctx.button("vbo", left, y(6), 150.0, 20.0, "Use VBOs: OFF", true);

        ctx.slider(
            "fps",
            right,
            y(0),
            150.0,
            20.0,
            "Max Framerate: 120 fps",
            0.5,
        );
        ctx.button(
            "bobbing",
            right,
            y(1),
            150.0,
            20.0,
            "View Bobbing: ON",
            true,
        );
        ctx.slider(
            "brightness",
            right,
            y(2),
            150.0,
            20.0,
            "Brightness: Moody",
            0.2,
        );
        ctx.button(
            "particles",
            right,
            y(3),
            150.0,
            20.0,
            "Particles: All",
            true,
        );
        ctx.button("vsync", right, y(4), 150.0, 20.0, "Use VSync: ON", true);
        ctx.button(
            "alt",
            right,
            y(5),
            150.0,
            20.0,
            "Alternate Blocks: ON",
            true,
        );
        ctx.button(
            "shadows",
            right,
            y(6),
            150.0,
            20.0,
            "Entity Shadows: ON",
            true,
        );
    }
    ctx.button(
        "done",
        centered(ctx.w, 200.0),
        ctx.h - 28.0,
        200.0,
        20.0,
        "Done",
        true,
    );
}

const BINDINGS: &[(&str, &str, bool)] = &[
    ("Gameplay", "", true),
    ("Attack/Destroy", "Button 1", false),
    ("Drop Item", "Q", false),
    ("Pick Block", "Button 3", false),
    ("Use Item/Place Block", "Button 2", false),
    ("Inventory", "", true),
    ("Hotbar Slot 1", "1", false),
    ("Hotbar Slot 2", "2", false),
    ("Hotbar Slot 3", "3", false),
    ("Hotbar Slot 4", "4", false),
    ("Hotbar Slot 5", "5", false),
    ("Movement", "", true),
    ("Walk Forward", "W", false),
    ("Walk Backwards", "S", false),
    ("Strafe Left", "A", false),
    ("Strafe Right", "D", false),
    ("Jump", "Space", false),
    ("Sneak", "Left Shift", false),
    ("Sprint", "Left Control", false),
];

fn controls(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Controls");
    let (left, right) = two_columns(ctx.w);
    ctx.button("invert", left, 28.0, 150.0, 20.0, "Invert Mouse: OFF", true);
    ctx.slider(
        "sensitivity",
        right,
        28.0,
        150.0,
        20.0,
        "Sensitivity: 100%",
        1.0,
    );
    ctx.button(
        "touch",
        left,
        44.0,
        150.0,
        20.0,
        "Touchscreen Mode: OFF",
        true,
    );

    let panel = Rect::new(40.0, 62.0, ctx.w - 80.0, 140.0);
    let placeholder: Vec<ListRow> = BINDINGS
        .iter()
        .map(|(label, _, _)| ListRow::new(*label))
        .collect();
    let widget = {
        let mut w = ListWidget::new(panel, 22.0, placeholder);
        w.scroll = ctx.state.scroll("controls").min(w.max_scroll());
        w
    };
    ctx.panel(panel);
    let font_height = ctx.set.font.line_height();
    for index in widget.visible_range() {
        let Some(row) = widget.row_rect(index) else {
            continue;
        };
        if row.bottom() < panel.y || row.y > panel.bottom() {
            continue;
        }
        if row.bottom() > panel.bottom() {
            continue;
        }
        let (label, key, header) = BINDINGS[index];
        if header {
            let width = ctx.set.font.width(label, 1.0);
            ctx.list.text(
                row.x + (row.w - width) * 0.5,
                row.y + 4.0,
                label,
                theme::TEXT_GRAY,
            );
            continue;
        }
        ctx.list.text(row.x + 12.0, row.y + 4.0, label, theme::TEXT);
        let key_rect = Rect::new(row.x + row.w - 180.0, row.y, 70.0, 20.0);
        let reset_rect = Rect::new(row.x + row.w - 100.0, row.y, 52.0, 20.0);
        let key_state = ButtonState::for_pointer(key_rect, ctx.pointer, true);
        draw_button(&mut ctx.list, ctx.set, key_rect, key, key_state);
        ctx.hits.push(Hit {
            id: format!("key:{index}"),
            rect: key_rect,
            enabled: true,
        });
        let reset_state = ButtonState::for_pointer(reset_rect, ctx.pointer, true);
        draw_button(&mut ctx.list, ctx.set, reset_rect, "Reset", reset_state);
        ctx.hits.push(Hit {
            id: format!("reset:{index}"),
            rect: reset_rect,
            enabled: true,
        });
        let _ = font_height;
    }
    if let Some(thumb) = widget.thumb() {
        ctx.list.rect(
            widget.track().x,
            widget.track().y,
            widget.track().w,
            widget.track().h,
            Color::rgba(0, 0, 0, 120),
        );
        ctx.list.rect(
            thumb.x,
            thumb.y,
            thumb.w,
            thumb.h,
            Color::rgba(200, 200, 200, 220),
        );
    }

    ctx.button("done", left, ctx.h - 32.0, 150.0, 20.0, "Done", true);
    ctx.button(
        "reset-keys",
        right,
        ctx.h - 32.0,
        150.0,
        20.0,
        "Reset keys",
        true,
    );
}

fn sound(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Music & Sound Options");
    ctx.slider(
        "master",
        centered(ctx.w, 300.0),
        30.0,
        300.0,
        20.0,
        "Master Volume: 100%",
        1.0,
    );
    let (left, right) = two_columns(ctx.w);
    let rows = [
        (
            "music",
            "Music: 100%",
            "jukebox",
            "Jukebox/Noteblocks: 100%",
        ),
        ("weather", "Weather: 100%", "blocks", "Blocks: 100%"),
        (
            "hostile",
            "Hostile Creatures: 100%",
            "friendly",
            "Friendly Creatures: 100%",
        ),
        (
            "players",
            "Players: 100%",
            "ambient",
            "Ambient/Environment: 100%",
        ),
    ];
    for (i, (lid, llabel, rid, rlabel)) in rows.iter().enumerate() {
        let y = 58.0 + i as f32 * 24.0;
        ctx.slider(lid, left, y, 150.0, 20.0, llabel, 1.0);
        ctx.slider(rid, right, y, 150.0, 20.0, rlabel, 1.0);
    }
    ctx.button(
        "done",
        centered(ctx.w, 200.0),
        ctx.h - 28.0,
        200.0,
        20.0,
        "Done",
        true,
    );
}

fn chat(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Chat Settings...");
    let (left, right) = two_columns(ctx.w);
    let rows: [(f32, &str, bool, f32); 5] = [
        (0.0, "Chat: Shown", false, 0.0),
        (1.0, "Colors: ON", false, 0.0),
        (2.0, "Web Links: ON", false, 0.0),
        (3.0, "Opacity: 100%", true, 1.0),
        (4.0, "Scale: 100%", true, 1.0),
    ];
    for (i, (_, llabel, is_slider, value)) in rows.iter().enumerate() {
        let y = 32.0 + i as f32 * 24.0;
        if *is_slider {
            ctx.slider(
                match i {
                    3 => "opacity",
                    _ => "scale",
                },
                left,
                y,
                150.0,
                20.0,
                llabel,
                *value,
            );
        } else {
            ctx.button(
                match i {
                    0 => "chat",
                    1 => "colors",
                    _ => "weblinks",
                },
                left,
                y,
                150.0,
                20.0,
                llabel,
                true,
            );
        }
    }
    let right_rows = [
        ("prompt", "Prompt on Links: ON", false, 0.0),
        ("fheight", "Focused Height: 180px", true, 1.0),
        ("uheight", "Unfocused Height: 90px", true, 0.3),
        ("width", "Width: 320px", true, 1.0),
        ("reduced", "Reduced Debug Info: OFF", false, 0.0),
    ];
    for (i, (id, label, is_slider, value)) in right_rows.iter().enumerate() {
        let y = 32.0 + i as f32 * 24.0;
        if *is_slider {
            ctx.slider(id, right, y, 150.0, 20.0, label, *value);
        } else {
            ctx.button(id, right, y, 150.0, 20.0, label, true);
        }
    }
    ctx.button(
        "done",
        centered(ctx.w, 200.0),
        162.0,
        200.0,
        20.0,
        "Done",
        true,
    );
}

fn skin(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Skin Customization");
    let (left, right) = two_columns(ctx.w);
    for (i, label) in [
        "Cape: ON",
        "Left Sleeve: ON",
        "Left Pants Leg: ON",
        "Hat: ON",
    ]
    .iter()
    .enumerate()
    {
        ctx.button(
            match i {
                0 => "cape",
                1 => "left-sleeve",
                2 => "left-pants",
                _ => "hat",
            },
            left,
            34.0 + i as f32 * 24.0,
            150.0,
            20.0,
            label,
            true,
        );
    }
    for (i, label) in ["Jacket: ON", "Right Sleeve: ON", "Right Pants Leg: ON"]
        .iter()
        .enumerate()
    {
        ctx.button(
            match i {
                0 => "jacket",
                1 => "right-sleeve",
                _ => "right-pants",
            },
            right,
            34.0 + i as f32 * 24.0,
            150.0,
            20.0,
            label,
            true,
        );
    }
    ctx.button(
        "done",
        centered(ctx.w, 200.0),
        142.0,
        200.0,
        20.0,
        "Done",
        true,
    );
}

const LANGUAGES: &[&str] = &[
    "Afrikaans (Suid-Afrika)",
    "العربية (المغرب)",
    "Asturianu (Asturies)",
    "Azərbaycanca (Azərbaycan)",
    "Български (България)",
    "Català (Catalunya)",
    "Čeština (Česko)",
    "Cymraeg (Cymru)",
    "Dansk (Danmark)",
    "Deutsch (Deutschland)",
    "English (US)",
    "Español (España)",
    "Français (France)",
    "Italiano (Italia)",
    "Nederlands (Nederland)",
    "Português (Brasil)",
];

fn language(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Language...");
    let panel = Rect::new(0.0, 32.0, ctx.w, 148.0);
    let rows: Vec<ListRow> = LANGUAGES.iter().map(|l| ListRow::new(*l)).collect();
    let mut widget = ListWidget::new(panel, 20.0, rows);
    widget.scroll = ctx.state.scroll("language").min(widget.max_scroll());
    widget.selected = ctx.state.language_selected;
    ctx.panel(panel);
    for index in widget.visible_range() {
        let Some(row) = widget.row_rect(index) else {
            continue;
        };
        if row.bottom() < panel.y || row.y > panel.bottom() {
            continue;
        }
        if row.bottom() > panel.bottom() {
            continue;
        }
        let text = LANGUAGES[index];
        let width = ctx.set.font.width(text, 1.0);
        ctx.list.text(
            row.x + (row.w - width) * 0.5,
            row.y + 4.0,
            text,
            theme::TEXT,
        );
        if widget.selected == Some(index) {
            ctx.list
                .rect(row.x + 4.0, row.y, row.w - 8.0, 1.0, theme::SELECTED);
            ctx.list.rect(
                row.x + 4.0,
                row.bottom() - 1.0,
                row.w - 8.0,
                1.0,
                theme::SELECTED,
            );
        }
        ctx.hits.push(Hit {
            id: format!("lang:{index}"),
            rect: row,
            enabled: true,
        });
    }
    if let Some(thumb) = widget.thumb() {
        ctx.list.rect(
            widget.track().x,
            widget.track().y,
            widget.track().w,
            widget.track().h,
            Color::rgba(0, 0, 0, 120),
        );
        ctx.list.rect(
            thumb.x,
            thumb.y,
            thumb.w,
            thumb.h,
            Color::rgba(200, 200, 200, 220),
        );
    }
    let caption = "Language translations may not be 100% accurate";
    let width = ctx.set.font.width(caption, 1.0);
    ctx.list
        .text((ctx.w - width) * 0.5, 184.0, caption, theme::TEXT_GRAY);
    let (left, right) = two_columns(ctx.w);
    ctx.button(
        "unicode",
        left,
        200.0,
        150.0,
        20.0,
        "Force Unicode Font: OFF",
        true,
    );
    ctx.button("done", right, 200.0, 150.0, 20.0, "Done", true);
}

fn resource_packs(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Select Resource Packs");
    let margin = 9.0;
    let gap = 11.0;
    let panel_w = ((ctx.w - margin * 2.0 - gap) * 0.5).max(120.0);
    let left = Rect::new(margin, 32.0, panel_w, 156.0);
    let right = Rect::new(margin + panel_w + gap, 32.0, panel_w, 156.0);
    ctx.panel(left);
    ctx.panel(right);
    ctx.list.text(
        left.x + 5.0,
        left.y + 4.0,
        "Available Resource Packs",
        theme::TEXT,
    );
    ctx.list.rect(
        left.x + 5.0,
        left.y + 14.0,
        ctx.set.font.width("Available Resource Packs", 1.0),
        1.0,
        theme::TEXT,
    );
    ctx.list.text(
        right.x + 5.0,
        right.y + 4.0,
        "Selected Resource Packs",
        theme::TEXT,
    );
    ctx.list.rect(
        right.x + 5.0,
        right.y + 14.0,
        ctx.set.font.width("Selected Resource Packs", 1.0),
        1.0,
        theme::TEXT,
    );

    let mut pack = ListRow::new("Default");
    pack.subtitle = Some("The default look of Minecraft".to_owned());
    pack.icon_color = Color::rgb(0x6A, 0x8A, 0x4A);
    let mut widget = ListWidget::new(
        Rect::new(right.x + 2.0, right.y + 18.0, right.w - 4.0, right.h - 20.0),
        36.0,
        vec![pack],
    );
    widget.selected = ctx.state.pack_selected;
    widget.draw(&mut ctx.list, ctx.set, ctx.pointer);
    for index in widget.visible_range() {
        if let Some(row) = widget.row_rect(index) {
            ctx.hits.push(Hit {
                id: format!("pack:{index}"),
                rect: row,
                enabled: true,
            });
        }
    }
    ctx.button(
        "open-folder",
        left.x + (left.w - 150.0) * 0.5,
        196.0,
        150.0,
        20.0,
        "Open resource pack folder",
        true,
    );
    ctx.button(
        "done",
        right.x + (right.w - 150.0) * 0.5,
        196.0,
        150.0,
        20.0,
        "Done",
        true,
    );
    ctx.list.text(
        left.x + 5.0,
        220.0,
        "(Place resource pack files here)",
        theme::TEXT_GRAY,
    );
}

const SPECS: &[(&str, &str)] = &[
    ("client_brand", "vanilla"),
    ("cpu_cores", "4"),
    ("current_action", "singleplayer"),
    ("display_frequency", "0"),
    ("display_type", "windowed"),
    ("endianess", "little"),
    ("fps", "31"),
    ("gl_caps[ARB_arrays_of_arrays]", "false"),
    ("gl_caps[ARB_base_instance]", "false"),
    ("gl_caps[ARB_blend_func_extended]", "false"),
    ("gl_caps[ARB_clear_buffer_object]", "false"),
    ("gl_caps[ARB_color_buffer_float]", "true"),
    ("gl_caps[ARB_copy_buffer]", "true"),
    ("gl_caps[ARB_draw_buffers_blend]", "false"),
    ("gl_caps[ARB_draw_elements_base_vertex]", "true"),
    ("gl_caps[ARB_draw_instanced]", "true"),
    ("gl_caps[ARB_framebuffer_object]", "true"),
    ("gl_caps[ARB_instanced_arrays]", "true"),
    ("gl_caps[ARB_map_buffer_range]", "true"),
    ("gl_caps[ARB_multisample]", "true"),
];

fn snooper(ctx: &mut Ctx<'_>) {
    ctx.background();
    ctx.title("Machine Specs Collection");
    let paragraph = "We want to collect information about your machine to help improve \
        Minecraft by knowing what we can support and where the biggest problems are. All of \
        this information is completely anonymous and viewable below.";
    let end = ctx.wrapped(20.0, 24.0, ctx.w - 40.0, paragraph, theme::TEXT_GRAY);
    let panel = Rect::new(10.0, (end + 6.0).max(56.0), ctx.w - 20.0, 140.0);
    ctx.panel(panel);
    let mut widget = ListWidget::new(
        panel.inset(1.0, 1.0),
        14.0,
        vec![ListRow::new(""); SPECS.len()],
    );
    widget.scroll = ctx.state.scroll("snooper").min(widget.max_scroll());
    let first = (widget.scroll / 14.0).floor() as usize;
    for (i, (key, value)) in SPECS.iter().enumerate().skip(first) {
        let y = panel.y + (i as f32 * 14.0 - widget.scroll);
        if y + 14.0 > panel.bottom() {
            break;
        }
        ctx.list
            .text(panel.x + 6.0, y + 2.0, format!("C {key}"), theme::TEXT);
        ctx.list.text(panel.x + 220.0, y + 2.0, *value, theme::TEXT);
    }
    if let Some(thumb) = widget.thumb() {
        ctx.list.rect(
            widget.track().x,
            widget.track().y,
            widget.track().w,
            widget.track().h,
            Color::rgba(0, 0, 0, 120),
        );
        ctx.list.rect(
            thumb.x,
            thumb.y,
            thumb.w,
            thumb.h,
            Color::rgba(200, 200, 200, 220),
        );
    }
    let (left, right) = two_columns(ctx.w);
    ctx.button(
        "snooper-toggle",
        left,
        ctx.h - 32.0,
        150.0,
        20.0,
        "Allow Snooper: ON",
        true,
    );
    ctx.button("done", right, ctx.h - 32.0, 150.0, 20.0, "Done", true);
}
