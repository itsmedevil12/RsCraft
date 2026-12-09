//! Window, input and the frame loop.
//!
//! Everything here is glue: it owns a window, turns keys and touches into
//! movement input, steps the [`Player`] on a fixed 20 TPS clock, interpolates
//! the camera between ticks, traces a targeting ray, and draws. A fly toggle
//! (the `F` key, or the on-screen Fly button) keeps a free camera for debugging.
//!
//! Block editing lives here because it is the join point of everything: it takes
//! the camera's targeting ray, edits the world, and asks [`ChunkMeshes`] to
//! re-mesh only the chunks the edit touched.
//!
//! Breaking is hold-to-break with the 1.8 time from `rscraft_items::break_ticks`;
//! the progress bar is drawn under the crosshair. Drops go straight into the
//! inventory and tools lose one durability point. `E`, or the touch grid button,
//! opens the inventory: 2×2 crafting by default and 3×3 when a crafting table is
//! targeted or nearby. Touch uses tap-to-pick-up and tap-to-place; the desktop
//! uses the same hotbar and screen but keeps its mouse look.

use crate::backend::{FrameView, RenderBackend};
use crate::break_progress::{BreakKey, BreakProgress};
use crate::camera::{FlyCamera, FlyInput};
use crate::chunkmeshes::ChunkMeshes;
use crate::collision::{WorldCollision, block_collision_boxes};
use crate::gpu::WgpuBackend;
use crate::inventory_ui::{InventoryLayout, InventoryScreen, draw_inventory};
use crate::lighting::{Baked, LightingPool, light_neighbourhood, snapshot};
use crate::loader::{Loader, Stage};
use crate::mesh::Mesh;
use crate::persistence::{PlayerSave, SaveGame};
use crate::rng::Rng;
use crate::shapes;
use crate::targeting::{self, REACH_CREATIVE, REACH_SURVIVAL};
use crate::textures::Textures;
use crate::touch::{TouchInput, TouchLayout, draw_hotbar};
use crate::ui::{DaylightSlider, Overlay};
use glam::{Mat4, Vec3, Vec4};
use rscraft_items::{
    Inventory, ItemId, ItemStack, block as item_block, block_state, break_ticks, roll_drops,
    wear_on_break,
};
use rscraft_light::LightEngine;
use rscraft_physics::{Input as MoveInput, Player};
use rscraft_world::flat::flat_world;
use rscraft_world::world::{ChunkPos, local};
use rscraft_world::{Block, CHUNK_HEIGHT};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause,
    TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

/// How much world is loaded: `radius` chunks each way.
const FLAT_RADIUS: i32 = 3;

/// Radians of look per pixel of mouse motion.
const SENSITIVITY: f32 = 0.0025;

/// Radians of look per pixel of finger drag.
const TOUCH_SENSITIVITY: f32 = 0.006;

/// A long stall must not teleport the camera.
const MAX_DT: f32 = 0.1;

/// Physics runs at exactly 20 ticks per second, like Java Edition.
const TICK_DT: f32 = 1.0 / 20.0;

/// Never simulate more than this many ticks in one frame.
const MAX_SUBSTEPS: u32 = 5;

/// Player eye height above the feet (1.8's `EntityPlayerSP`).
const EYE_HEIGHT: f64 = 1.62;

/// A starter inventory: tools in the first three hotbar slots, building blocks
/// next, and a few stacks in the main inventory so the crafting screen has
/// something to work with on the first run.
fn starting_inventory() -> Inventory {
    let mut inventory = Inventory::new();
    let hotbar = [
        ItemStack::new(ItemId::IRON_PICKAXE, 1),
        ItemStack::new(ItemId::IRON_AXE, 1),
        ItemStack::new(ItemId::IRON_SHOVEL, 1),
        ItemStack::new(ItemId::STONE, 64),
        ItemStack::new(ItemId::DIRT, 64),
        ItemStack::new(ItemId::GRASS, 64),
        // Granite is stone metadata 1, so placing it must keep the variant.
        ItemStack::with_meta(ItemId::STONE, 64, 1),
        ItemStack::new(ItemId::SLAB, 64),
        ItemStack::new(ItemId::STAIRS, 64),
    ];
    for (slot, stack) in hotbar.into_iter().enumerate() {
        inventory.set(slot, Some(stack));
    }
    for (slot, stack) in [
        ItemStack::new(ItemId::LOG, 16),
        ItemStack::new(ItemId::PLANKS, 32),
        ItemStack::new(ItemId::STICK, 16),
        ItemStack::new(ItemId::COBBLESTONE, 32),
        ItemStack::new(ItemId::IRON_INGOT, 16),
        ItemStack::new(ItemId::COAL, 16),
    ]
    .into_iter()
    .enumerate()
    {
        inventory.set(9 + slot, Some(stack));
    }
    inventory
}

/// Runs the frame loop on a desktop.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    crate::init_logging();
    let cache = rscraft_assets::default_cache_dir();
    run_with_event_loop(EventLoop::builder().build()?, cache)
}

/// Runs the frame loop on Android, associating the activity with the event loop.
#[cfg(target_os = "android")]
pub fn run_android(
    app: winit::platform::android::activity::AndroidApp,
) -> Result<(), Box<dyn std::error::Error>> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    crate::init_logging();
    // The jar goes into this app's private storage, never into the APK.
    let cache = cache_base_from(
        app.internal_data_path(),
        app.external_data_path(),
        std::env::temp_dir(),
    )
    .join("mc-cache");
    log::info!("asset cache: {}", cache.display());
    let mut builder = EventLoop::builder();
    builder.with_android_app(app);
    run_with_event_loop(builder.build()?, cache)
}

fn run_with_event_loop(
    event_loop: EventLoop<()>,
    cache_root: PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        state: None,
        cache_root,
        paused: false,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// Pick the Android storage root for the jar cache.
///
/// App-private internal storage is preferred; app-specific external storage is
/// the fallback (writable without a permission on modern Android).
/// `std::env::temp_dir()` is a last resort only, because it is usually not
/// writable by an app.
#[cfg(any(target_os = "android", test))]
fn cache_base_from(internal: Option<PathBuf>, external: Option<PathBuf>, temp: PathBuf) -> PathBuf {
    internal.or(external).unwrap_or(temp)
}

/// The keys the frame loop reads. Space/Ctrl/Shift are jump/sneak/sprint on foot
/// and up/down/boost in the air.
#[derive(Default, Clone, Copy)]
struct Keys {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    space: bool,
    ctrl: bool,
    shift: bool,
}

impl Keys {
    fn forward_axis(self) -> f32 {
        axis(self.forward, self.back)
    }

    fn strafe_axis(self) -> f32 {
        axis(self.right, self.left)
    }

    fn fly(self) -> FlyInput {
        FlyInput {
            forward: self.forward_axis(),
            strafe: self.strafe_axis(),
            up: axis(self.space, self.ctrl),
            boost: self.shift,
        }
    }

    fn set(&mut self, code: KeyCode, down: bool) -> Option<()> {
        match code {
            KeyCode::KeyW => self.forward = down,
            KeyCode::KeyS => self.back = down,
            KeyCode::KeyD => self.right = down,
            KeyCode::KeyA => self.left = down,
            KeyCode::Space => self.space = down,
            KeyCode::ControlLeft | KeyCode::ControlRight => self.ctrl = down,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift = down,
            _ => return None,
        }
        Some(())
    }
}

fn axis(positive: bool, negative: bool) -> f32 {
    f32::from(u8::from(positive)) - f32::from(u8::from(negative))
}

/// The physics yaw (degrees) that makes "forward" point where the camera looks.
fn mc_yaw_degrees(camera_yaw: f32) -> f32 {
    (std::f32::consts::PI - camera_yaw).to_degrees()
}

/// Convert a right-positive control axis (D, or a rightward stick) into
/// vanilla's `moveStrafing`, which is positive to the **left**.
fn physics_strafe(strafe: f32) -> f32 {
    -strafe
}

/// One-line summary of the light the mesh will draw with. A mean near 0 means
/// faces were not meshed against a lit engine; a full-sky count of 0 in daytime
/// is the same bug.
fn log_mesh_light(mesh: &Mesh, when: &str) {
    if mesh.vertices.is_empty() {
        return;
    }
    let mut sum = 0u64;
    let mut full = 0usize;
    let mut block_max = 0u8;
    let mut color = [0u64; 3];
    for v in &mesh.vertices {
        sum += u64::from(v.light[0]);
        if v.light[0] >= 15 {
            full += 1;
        }
        block_max = block_max.max(v.light[1]);
        for (sum, channel) in color.iter_mut().zip(&v.color[..3]) {
            *sum += u64::from(*channel);
        }
    }
    let n = mesh.vertices.len();
    log::info!(
        "light ({when}): {n} vertices, sky mean {:.1}, full-sky {full}, block max {block_max}, color mean ({:.0},{:.0},{:.0})",
        sum as f64 / n as f64,
        color[0] as f64 / n as f64,
        color[1] as f64 / n as f64,
        color[2] as f64 / n as f64
    );
}

struct State {
    window: Arc<Window>,
    backend: WgpuBackend,
    camera: FlyCamera,
    world: rscraft_world::World,
    player: Player,
    meshes: ChunkMeshes,
    flying: bool,
    keys: Keys,
    touch: TouchInput,
    layout: TouchLayout,
    overlay: Overlay,
    inventory: Inventory,
    break_progress: BreakProgress,
    /// Whether the desktop left mouse button is held.
    break_held: bool,
    screen: InventoryScreen,
    rng: Rng,
    /// Queued desktop mouse action, consumed on the next frame.
    pending_place: bool,
    last: Instant,
    grabbed: bool,
    accumulator: f32,
    prev_fly_button: bool,
    prev_craft_button: bool,
    prev_place_button: bool,
    /// Smoothed frames per second, for the counter.
    fps: f32,
    fps_log_timer: f32,
    /// Textures once the client jar has been baked; `None` means flat colours.
    textures: Option<Textures>,
    /// The background jar load, while it runs.
    loader: Option<Loader>,
    /// Latest loader stage, mirrored for the progress screen.
    load_stage: Stage,
    /// Why textures are unavailable, when the load failed.
    load_error: Option<String>,
    /// When the current loader started, for the watchdog.
    load_started: Instant,
    /// Seconds since startup, for the progress spinner.
    spinner: f32,
    /// The save folder, when it could be opened.
    save: Option<SaveGame>,
    /// A block changed since the last save.
    save_dirty: bool,
    /// Seconds to wait for more edits before autosaving.
    save_timer: f32,
    /// Sky and block light, updated incrementally after the initial bake.
    light: LightEngine,
    /// Two worker threads baking the initial chunk light.
    lighting: LightingPool,
    /// Chunks whose worker-baked light has been installed.
    lit: BTreeSet<ChunkPos>,
    /// Blocks edited in a chunk before its worker light arrived, replayed then.
    pending_edits: BTreeMap<ChunkPos, Vec<(i32, i32, i32)>>,
    /// Chunks whose mesh must be rebuilt because their light changed.
    light_dirty: BTreeSet<ChunkPos>,
    /// True once the first worker bake has finished, so edits can go straight
    /// to the incremental engine.
    initial_lighting_done: bool,
    /// An edit raced the initial bake; relight from the live world when idle.
    relight_when_idle: bool,
    /// Debug time of day: 1 noon, 0 night. Only scales sky light.
    daylight: f32,
    /// Where the debug slider is drawn and hit-tested.
    slider: DaylightSlider,
    /// The touch id currently dragging the slider, if any.
    slider_touch: Option<u64>,
}

impl State {
    /// The interpolated eye position.
    fn eye(&self, alpha: f32) -> Vec3 {
        let prev = self.player.prev_pos;
        let cur = self.player.pos;
        let a = f64::from(alpha);
        let x = prev.x + (cur.x - prev.x) * a;
        let y = prev.y + (cur.y - prev.y) * a;
        let z = prev.z + (cur.z - prev.z) * a;
        Vec3::new(x as f32, (y + EYE_HEIGHT) as f32, z as f32)
    }

    fn toggle_fly(&mut self) {
        self.flying = !self.flying;
        self.camera.pos = self.eye(0.0);
        self.accumulator = 0.0;
        log::info!("fly {}", if self.flying { "on" } else { "off" });
    }

    /// Re-meshes the chunks an edit at `(x, z)` affects and re-uploads the mesh.
    ///
    /// The whole 3x3 chunk neighbourhood is rebuilt, not just
    /// [`affected_chunks`]: one block edit can change light up to 15 blocks
    /// away, which reaches the diagonal chunks too.
    fn remesh_after_edit(&mut self, x: i32, z: i32) {
        let pos = ChunkPos::of(x, z);
        let mut dirty = light_neighbourhood(pos);
        dirty.retain(|cp| self.world.chunk(*cp).is_some());
        self.meshes
            .remesh_with_light(&self.world, &dirty, self.textures.as_ref(), &self.light);
        self.upload_mesh();
    }

    fn upload_mesh(&mut self) {
        let combined: Mesh = self.meshes.combined();
        if let Err(e) = self.backend.set_mesh(&combined) {
            log::error!("set_mesh: {e}");
        }
    }

    /// Start a fresh asset load after a failure, from the same cache root.
    fn retry_load(&mut self, cache_root: &Path) {
        self.load_error = None;
        self.load_stage = Stage::Preparing;
        self.load_started = Instant::now();
        self.loader = Some(Loader::start(cache_root.to_path_buf()));
        log::info!("retrying the asset load from {}", cache_root.display());
    }

    /// Keep the flat-colour fallback and hide the failure screen.
    fn dismiss_load_error(&mut self) {
        self.load_error = None;
    }

    /// Rebuilds the meshes queued by [`Self::poll_lighting`], once per frame.
    fn flush_light_dirty(&mut self) {
        if self.light_dirty.is_empty() {
            return;
        }
        let dirty: Vec<ChunkPos> = self.light_dirty.iter().copied().collect();
        self.light_dirty.clear();
        self.meshes
            .remesh_with_light(&self.world, &dirty, self.textures.as_ref(), &self.light);
        self.upload_mesh();
    }

    /// Installs finished worker lights and re-meshes what they changed.
    ///
    /// Runs once a frame. The workers baked a snapshot, so an edit made while
    /// they ran is not in their result: such edits are queued in
    /// `pending_edits` and replayed here, and an edit that raced the *first*
    /// bake triggers one live relight when the queue drains.
    fn poll_lighting(&mut self) {
        let mut installed = false;
        while let Some(outcome) = self.lighting.poll() {
            match outcome {
                Baked::Chunk(baked) => {
                    installed = true;
                    self.light
                        .install_chunk(&self.world, baked.pos, baked.light);
                    self.lit.insert(baked.pos);
                    if let Some(edits) = self.pending_edits.remove(&baked.pos) {
                        for (x, y, z) in edits {
                            self.light.on_block_changed(&self.world, x, y, z);
                        }
                    }
                    // A face samples light from the cell in front of it, which
                    // may be in a neighbour, so all nine chunks need work.
                    for cp in light_neighbourhood(baked.pos) {
                        if self.world.chunk(cp).is_some() {
                            self.light_dirty.insert(cp);
                        }
                    }
                }
                Baked::Failed(pos) => {
                    // The worker panicked or the chunk vanished. Count the job
                    // done and let the idle relight rebuild the light field.
                    log::warn!("lighting failed for {pos:?}; scheduling a full relight");
                    self.relight_when_idle = true;
                }
            }
        }
        if installed {
            self.flush_light_dirty();
        }

        if self.lighting.pending() == 0 {
            if self.relight_when_idle {
                // The snapshot the workers read predates an edit. The live
                // world is small and `relight_all` is fast; correctness wins.
                self.light.relight_all(&self.world);
                self.pending_edits.clear();
                self.relight_when_idle = false;
                for cp in self.meshes.positions() {
                    self.light_dirty.insert(cp);
                }
                self.flush_light_dirty();
            }
            if !self.initial_lighting_done {
                self.initial_lighting_done = true;
                log::info!(
                    "lighting ready: {} chunk(s) on {} worker thread(s)",
                    self.lit.len(),
                    self.lighting.threads()
                );
                log_mesh_light(&self.meshes.combined(), "initial");
            }
        }
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, block: Block) {
        if y < 0 || y >= CHUNK_HEIGHT as i32 {
            return;
        }
        let pos = ChunkPos::of(x, z);
        if let Some(chunk) = self.world.chunk_mut(pos) {
            chunk.set(local(x), y as usize, local(z), block);
            if self.initial_lighting_done {
                self.light.on_block_changed(&self.world, x, y, z);
            } else {
                // The worker bake does not have this edit; replay it when the
                // chunk's light arrives, and relight once if it raced the bake.
                self.pending_edits.entry(pos).or_default().push((x, y, z));
                self.relight_when_idle = true;
            }
            self.remesh_after_edit(x, z);
            // Debounce: keep playing, then write once the edits settle.
            self.save_dirty = true;
            self.save_timer = 2.0;
        }
    }

    /// Position and look, in the form the save file stores.
    fn player_save(&self) -> PlayerSave {
        PlayerSave {
            x: self.player.pos.x,
            y: self.player.pos.y,
            z: self.player.pos.z,
            yaw: self.player.yaw,
            pitch: self.camera.pitch,
        }
    }

    /// Write the world and the player now. Called by the autosave timer and on
    /// suspend/exit; the world is small, so this is a short synchronous write.
    fn save_now(&mut self) {
        let player = self.player_save();
        let Some(save) = self.save.as_mut() else {
            return;
        };
        match save.save(&self.world, player) {
            Ok(()) => {
                self.save_dirty = false;
                self.save_timer = 0.0;
            }
            Err(e) => log::error!("save failed: {e}"),
        }
    }

    /// The block the targeting ray currently points at.
    fn target(&self) -> Option<targeting::BlockHit> {
        let reach = if self.flying {
            REACH_CREATIVE
        } else {
            REACH_SURVIVAL
        };
        targeting::raycast(&self.world, self.camera.pos, self.camera.forward(), reach)
    }

    /// Hold-to-break, with the 1.8 break time for the targeted block and held
    /// stack. The caller passes the frame time; dropping to one call per frame
    /// keeps the clock independent of how often the button is polled.
    fn break_step(&mut self, dt: f32) {
        let target = self.target();
        let held = self.inventory.held();
        let key = target.map(|hit| {
            let block = self.world.get(hit.x, hit.y, hit.z);
            BreakKey::new(hit.x, hit.y, hit.z, block.raw(), held)
        });
        let ticks = target.and_then(|hit| {
            let block = self.world.get(hit.x, hit.y, hit.z);
            break_ticks(ItemId::new(block.id()), held.as_ref())
        });
        if self.break_progress.tick(key, ticks, dt) {
            if let Some(hit) = target {
                self.finish_break(hit);
            }
            self.break_progress.reset();
        }
    }

    /// Remove the block, put its drops straight into the inventory, and wear
    /// the held tool. Creative-style flight skips wear and item use.
    fn finish_break(&mut self, hit: targeting::BlockHit) {
        let block = self.world.get(hit.x, hit.y, hit.z);
        if block.is_air() {
            return;
        }
        let held = self.inventory.held();
        let mut rng = self.rng;
        let drops = roll_drops(ItemId::new(block.id()), block.meta(), held, || {
            rng.next_u32()
        });
        self.rng = rng;

        for drop in drops {
            let leftover = self.inventory.add(drop);
            if leftover > 0 {
                log::info!(
                    "inventory full: {} x{} left in the world",
                    drop.item(),
                    leftover
                );
            }
        }

        if !self.flying
            && let Some(mut held) = self.inventory.held()
            && let Some(facts) = item_block(ItemId::new(block.id()))
        {
            let slot = self.inventory.selected_slot() as usize;
            if wear_on_break(&mut held, facts) {
                self.inventory.set(slot, None);
            } else {
                self.inventory.set(slot, Some(held));
            }
        }

        self.set_block(hit.x, hit.y, hit.z, Block::AIR);
    }

    fn place_target(&mut self) {
        let Some(hit) = self.target() else {
            return;
        };
        let (ax, ay, az) = hit.adjacent();
        if ay < 0 || ay >= CHUNK_HEIGHT as i32 {
            return;
        }
        if !self.world.get(ax, ay, az).is_air() {
            return;
        }
        let Some(stack) = self.inventory.held() else {
            return;
        };
        let Ok(meta) = u8::try_from(stack.damage()) else {
            return;
        };
        let Some(state) = block_state(stack.item(), meta) else {
            return;
        };
        let block = Block::from_raw(state.raw());
        // Do not place a block inside the player.
        let player_box = self.player.bounding_box();
        for b in block_collision_boxes(block, ax, ay, az) {
            if b.intersects(&player_box) {
                return;
            }
        }
        self.set_block(ax, ay, az, block);
        if !self.flying {
            self.consume_held_one();
        }
    }

    fn consume_held_one(&mut self) {
        let slot = self.inventory.selected_slot() as usize;
        if let Some(stack) = self.inventory.get(slot) {
            if stack.count() <= 1 {
                self.inventory.set(slot, None);
            } else {
                self.inventory
                    .set(slot, Some(stack.with_count(stack.count() - 1)));
            }
        }
    }

    fn select_slot(&mut self, slot: usize) {
        if slot < 9 {
            self.inventory.select(slot as u8);
        }
    }

    /// Whether a crafting table is targeted or within a short reach of the
    /// player, which opens the 3×3 grid instead of the inventory's 2×2.
    fn crafting_table_in_reach(&self) -> bool {
        if let Some(hit) = self.target()
            && self.world.get(hit.x, hit.y, hit.z).id() == ItemId::CRAFTING_TABLE.get()
        {
            return true;
        }
        let px = self.player.pos.x.floor() as i32;
        let py = self.player.pos.y.floor() as i32;
        let pz = self.player.pos.z.floor() as i32;
        for dy in -2..=2 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    if self.world.get(px + dx, py + dy, pz + dz).id()
                        == ItemId::CRAFTING_TABLE.get()
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn toggle_screen(&mut self) {
        if self.screen.open {
            self.screen.close(&mut self.inventory);
            self.break_progress.reset();
        } else {
            let size = if self.crafting_table_in_reach() { 3 } else { 2 };
            self.screen.open(size);
            self.touch.cancel();
            self.keys = Keys::default();
            self.break_held = false;
            self.break_progress.reset();
        }
    }
}

#[derive(Default)]
pub struct App {
    state: Option<State>,
    /// Where the client jar is cached (desktop workspace cache or Android app dir).
    cache_root: PathBuf,
    /// True between `suspended` and `resumed`: no input, no redraws.
    paused: bool,
}

impl ApplicationHandler for App {
    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause == StartCause::Init {
            log::info!("stage: event loop init");
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        log::info!(
            "stage: resumed (state {})",
            if self.state.is_some() {
                "exists"
            } else {
                "none"
            }
        );
        if self.state.is_some() {
            // Android calls this again after a pause. The native window may be
            // new, so the surface is recreated instead of merely reconfigured.
            self.paused = false;
            event_loop.set_control_flow(ControlFlow::Poll);
            if let Some(state) = self.state.as_mut() {
                state.last = Instant::now();
                state.touch.cancel();
                state.keys = Keys::default();
                if let Err(e) = state.backend.recreate_surface() {
                    log::error!("recreate surface after resume: {e}");
                }
            }
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("RsCraft")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 720));
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                log::error!("rscraft: cannot create a window: {e}");
                event_loop.exit();
                return;
            }
        };
        log::info!("stage: window ready ({:?})", window.inner_size());
        log::info!("stage: creating the renderer");
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            WgpuBackend::new(window.clone(), event_loop.owned_display_handle())
        }));
        let mut backend = match started {
            Ok(Ok(backend)) => {
                log::info!("stage: renderer created");
                backend
            }
            Ok(Err(e)) => {
                log::error!("cannot start the renderer: {e}");
                event_loop.exit();
                return;
            }
            Err(_) => {
                log::error!("the renderer panicked while starting (see the panic above)");
                event_loop.exit();
                return;
            }
        };

        // Load the saved world over the flat one: a new save starts from the
        // same flat island, and every stored chunk replaces its flat version.
        let save_path = SaveGame::path_for(&self.cache_root);
        let mut world = flat_world(FLAT_RADIUS);
        let mut save = match SaveGame::open(&save_path) {
            Ok(save) => Some(save),
            Err(e) => {
                log::error!("save: cannot open {}: {e}", save_path.display());
                None
            }
        };
        if let Some(save) = save.as_mut() {
            match save.load_into(&mut world) {
                Ok(0) => log::info!("save: new world at {}", save_path.display()),
                Ok(n) => log::info!("save: loaded {n} chunk(s) from {}", save_path.display()),
                Err(e) => log::error!("save: load failed, starting flat: {e}"),
            }
        }
        let start = save
            .as_ref()
            .and_then(SaveGame::load_player)
            .unwrap_or_default();
        log::info!(
            "save: spawn at ({:.1}, {:.1}, {:.1})",
            start.x,
            start.y,
            start.z
        );

        let meshes = ChunkMeshes::build(&world);
        let mesh = meshes.combined();

        // Light the world on two worker threads. They read one shared snapshot,
        // so queueing every chunk costs one world clone; the results arrive over
        // the next frames and each one re-meshes its chunk and neighbours.
        let mut lighting = match LightingPool::new(2) {
            Ok(pool) => pool,
            Err(e) => {
                log::error!("light workers unavailable ({e}); lighting on the main thread");
                LightingPool::empty()
            }
        };
        let shared = snapshot(&world);
        let mut light_chunks: Vec<ChunkPos> = world
            .chunks()
            .map(|c| ChunkPos::new(c.x(), c.z()))
            .collect();
        light_chunks.sort();
        for pos in &light_chunks {
            lighting.request(shared.clone(), pos.x, pos.z);
        }
        log::info!(
            "lighting {} chunk(s) on {} worker thread(s)",
            light_chunks.len(),
            lighting.threads()
        );
        log::info!(
            "{} chunk(s), {} faces, {} vertices, {} indices, {} KiB of vertex data",
            world.len(),
            mesh.faces,
            mesh.vertices.len(),
            mesh.indices.len(),
            mesh.vertices.len() * crate::mesh::Vertex::SIZE / 1024,
        );
        if let Err(e) = backend.set_mesh(&mesh) {
            log::error!("rscraft: {e}");
            event_loop.exit();
            return;
        }

        let (width, height) = backend.size();
        let _ = backend.resize(width, height);

        let grabbed = !cfg!(target_os = "android")
            && window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                .is_ok();
        window.set_cursor_visible(!grabbed);

        let mut camera = FlyCamera::over_flat_world();
        let player = Player::new(start.x, start.y, start.z);
        camera.yaw = std::f32::consts::PI - start.yaw.to_radians();
        camera.pitch = start.pitch;
        camera.pos = Vec3::new(
            start.x as f32,
            (start.y + EYE_HEIGHT) as f32,
            start.z as f32,
        );
        let mut state = State {
            window,
            backend,
            camera,
            world,
            player,
            meshes,
            flying: false,
            keys: Keys::default(),
            touch: TouchInput::default(),
            layout: TouchLayout::new(width as f32, height as f32),
            overlay: Overlay::new(),
            inventory: starting_inventory(),
            break_progress: BreakProgress::default(),
            break_held: false,
            screen: InventoryScreen::default(),
            rng: Rng::from_time(),
            pending_place: false,
            last: Instant::now(),
            grabbed,
            accumulator: 0.0,
            prev_fly_button: false,
            prev_craft_button: false,
            prev_place_button: false,
            fps: 60.0,
            fps_log_timer: 0.0,
            textures: None,
            loader: Some(Loader::start(self.cache_root.clone())),
            load_stage: Stage::Preparing,
            load_error: None,
            load_started: Instant::now(),
            spinner: 0.0,
            light: LightEngine::new(),
            lighting,
            lit: BTreeSet::new(),
            pending_edits: BTreeMap::new(),
            light_dirty: BTreeSet::new(),
            initial_lighting_done: false,
            relight_when_idle: false,
            daylight: 1.0,
            slider: DaylightSlider::new(width as f32, height as f32),
            slider_touch: None,
            save,
            save_dirty: false,
            save_timer: 0.0,
        };
        if state.lighting.threads() == 0 {
            // No worker thread could start: light the (small) world once here
            // so the game is playable instead of dark.
            state.light.relight_all(&state.world);
            state.initial_lighting_done = true;
            state.meshes =
                ChunkMeshes::build_with_light(&state.world, state.textures.as_ref(), &state.light);
            state.upload_mesh();
            log::info!("lighting ready: main-thread fallback");
        }
        state.player.yaw = mc_yaw_degrees(state.camera.yaw);
        {
            let ctx = WorldCollision::new(&state.world);
            state.player.tick(&ctx, MoveInput::default());
        }
        state.camera.pos = state.eye(0.0);

        log::info!(
            "backend {} at {width}x{height}, input {}, pointer lock {}",
            state.backend.name(),
            if cfg!(target_os = "android") {
                "touch (stick, look, jump/sprint/sneak/fly, hold break, place, craft, hotbar)"
            } else {
                "keyboard + mouse (F fly, E inventory, 1-9/scroll hotbar, hold LMB break, RMB place)"
            },
            if grabbed { "on" } else { "off" }
        );
        log::info!(
            "asset cache {} (textures load in the background)",
            self.cache_root.display()
        );

        self.state = Some(state);
        log::info!("stage: state ready; waiting for the first redraw");
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let cache_root = self.cache_root.clone();
        let paused = self.paused;
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if let WindowEvent::CloseRequested = event {
            state.save_now();
            event_loop.exit();
            return;
        }
        // No input or redraw while the platform has us suspended.
        if paused {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Err(e) = state.backend.resize(size.width, size.height) {
                    log::error!("resize: {e}");
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let (w, h) = state.backend.size();
                let _ = state.backend.resize(w, h);
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state: key_state,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                if state.load_error.is_some() {
                    if key_state == ElementState::Pressed {
                        match code {
                            KeyCode::KeyR => state.retry_load(&cache_root),
                            KeyCode::Escape => state.dismiss_load_error(),
                            _ => {}
                        }
                    }
                    return;
                }
                if code == KeyCode::Escape {
                    if state.screen.open {
                        state.toggle_screen();
                    } else {
                        event_loop.exit();
                    }
                    return;
                }
                if code == KeyCode::KeyE {
                    if key_state == ElementState::Pressed {
                        state.toggle_screen();
                    }
                    return;
                }
                if code == KeyCode::KeyF {
                    if key_state == ElementState::Pressed && !state.screen.open {
                        state.toggle_fly();
                    }
                    return;
                }
                if key_state == ElementState::Pressed {
                    match code {
                        KeyCode::BracketLeft => {
                            state.daylight = (state.daylight - 0.05).max(0.0);
                        }
                        KeyCode::BracketRight => {
                            state.daylight = (state.daylight + 0.05).min(1.0);
                        }
                        _ => {}
                    }
                }
                if state.screen.open {
                    return;
                }
                if key_state == ElementState::Pressed {
                    match code {
                        KeyCode::Digit1 => state.select_slot(0),
                        KeyCode::Digit2 => state.select_slot(1),
                        KeyCode::Digit3 => state.select_slot(2),
                        KeyCode::Digit4 => state.select_slot(3),
                        KeyCode::Digit5 => state.select_slot(4),
                        KeyCode::Digit6 => state.select_slot(5),
                        KeyCode::Digit7 => state.select_slot(6),
                        KeyCode::Digit8 => state.select_slot(7),
                        KeyCode::Digit9 => state.select_slot(8),
                        _ => {}
                    }
                }
                state.keys.set(code, key_state == ElementState::Pressed);
            }
            WindowEvent::MouseInput {
                state: button_state,
                button,
                ..
            } => {
                if state.load_error.is_some() {
                    if button_state == ElementState::Pressed {
                        state.retry_load(&cache_root);
                    }
                    return;
                }
                if state.screen.open {
                    return;
                }
                match button {
                    MouseButton::Left => state.break_held = button_state == ElementState::Pressed,
                    MouseButton::Right if button_state == ElementState::Pressed => {
                        state.pending_place = true;
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let step = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y.signum() as i32,
                    MouseScrollDelta::PixelDelta(p) => p.y.signum() as i32,
                };
                if step != 0 {
                    let cur = state.inventory.selected_slot() as i32;
                    let next = (cur - step).rem_euclid(9);
                    state.select_slot(next as usize);
                }
            }
            WindowEvent::Touch(touch) => {
                let pos = (touch.location.x, touch.location.y);
                if state.load_error.is_some() {
                    if touch.phase == TouchPhase::Started {
                        let (w, h) = state.backend.size();
                        let (retry, dismiss) = load_failed_buttons((w as f32, h as f32));
                        if rect_contains(retry, pos) {
                            state.retry_load(&cache_root);
                        } else if rect_contains(dismiss, pos) {
                            state.dismiss_load_error();
                        }
                    }
                    return;
                }
                match touch.phase {
                    TouchPhase::Started => {
                        if !state.screen.open && state.slider.hit(pos) {
                            state.slider_touch = Some(touch.id);
                            state.daylight = state.slider.value_at(pos.0);
                        } else if state.screen.open {
                            let (w, h) = state.backend.size();
                            let layout =
                                InventoryLayout::new(w as f32, h as f32, state.screen.craft_size);
                            state.screen.tap(pos, &layout, &mut state.inventory);
                        } else if let Some(slot) = state.layout.hotbar_at(pos) {
                            // A tap on the hotbar selects a slot; anything else
                            // goes to the stick / look / button logic.
                            state.select_slot(slot);
                        } else {
                            state.touch.down(touch.id, pos, &state.layout);
                        }
                    }
                    TouchPhase::Moved => {
                        if state.slider_touch == Some(touch.id) {
                            state.daylight = state.slider.value_at(pos.0);
                        } else if !state.screen.open
                            && let Some((dx, dy)) =
                                state.touch.moved(touch.id, pos, TOUCH_SENSITIVITY)
                        {
                            state.camera.look(dx, dy);
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if state.slider_touch == Some(touch.id) {
                            state.slider_touch = None;
                        } else {
                            state.touch.up(touch.id);
                        }
                    }
                }
            }
            WindowEvent::TouchpadPressure { .. } => {}
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let frame_dt = (now - state.last).as_secs_f32().min(MAX_DT);
                state.last = now;
                if frame_dt > 0.0 {
                    let inst = 1.0 / frame_dt;
                    state.fps += (inst - state.fps) * 0.1;
                }
                state.fps_log_timer += frame_dt;
                if state.fps_log_timer >= 2.0 {
                    state.fps_log_timer = 0.0;
                    log::info!("fps {:.0}", state.fps);
                }

                let (width, height) = state.backend.size();
                state.layout = TouchLayout::new(width as f32, height as f32);
                state.slider = DaylightSlider::new(width as f32, height as f32);
                state.spinner += frame_dt;

                // A hung download must not keep the progress screen up
                // forever; after five minutes the retry screen takes over.
                if state.loader.is_some()
                    && state.load_started.elapsed() > std::time::Duration::from_secs(300)
                {
                    log::warn!("asset load timed out after 300 s");
                    state.load_error = Some("the asset download timed out".to_string());
                    state.loader = None;
                }

                // Install any light baked since the last frame. This can
                // re-mesh chunks, so it runs before the frame's draw setup.
                state.poll_lighting();

                // Autosave a couple of seconds after the last edit.
                if state.save_dirty {
                    state.save_timer -= frame_dt;
                    if state.save_timer <= 0.0 {
                        state.save_now();
                    }
                }

                // Finish the background asset load if it is done. The atlas is
                // uploaded and the world re-meshed once, then the loader is
                // dropped.
                let finished = state.loader.as_ref().and_then(|loader| loader.poll());
                if let Some(loader) = state.loader.as_ref() {
                    state.load_stage = loader.stage();
                }
                if let Some(result) = finished {
                    match result {
                        Ok(textures) => {
                            log::info!(
                                "textures: {}x{} atlas, slabs and stairs included",
                                textures.width(),
                                textures.height()
                            );
                            if let Err(e) = state.backend.set_atlas(
                                textures.width(),
                                textures.height(),
                                textures.pixels(),
                            ) {
                                log::error!("set_atlas: {e}");
                            }
                            state.textures = Some(textures);
                            state.meshes = ChunkMeshes::build_with_light(
                                &state.world,
                                state.textures.as_ref(),
                                &state.light,
                            );
                            let combined = state.meshes.combined();
                            log_mesh_light(&combined, "textured");
                            if let Err(e) = state.backend.set_mesh(&combined) {
                                log::error!("set_mesh: {e}");
                            }
                        }
                        Err(e) => {
                            log::warn!("textures unavailable, using flat colours: {e}");
                            state.load_error = Some(e);
                        }
                    }
                    state.loader = None;
                }

                // Screen and action buttons.
                let craft_button = state.touch.craft();
                if craft_button && !state.prev_craft_button {
                    state.toggle_screen();
                }
                state.prev_craft_button = craft_button;
                let screen_open = state.screen.open;

                if !screen_open {
                    let fly_button = state.touch.fly();
                    if fly_button && !state.prev_fly_button {
                        state.toggle_fly();
                    }
                    state.prev_fly_button = fly_button;

                    let breaking = state.break_held || state.touch.break_block();
                    if breaking {
                        state.break_step(frame_dt);
                    } else {
                        state.break_progress.reset();
                    }

                    let place_button = state.touch.place_block() || state.pending_place;
                    if place_button && !state.prev_place_button {
                        state.place_target();
                    }
                    state.prev_place_button = state.touch.place_block();
                    state.pending_place = false;
                } else {
                    state.break_progress.reset();
                    state.pending_place = false;
                }

                // Movement. The inventory screen pauses input, like 1.8's
                // single-player inventory.
                let (mut forward, mut strafe) = if screen_open {
                    (0.0, 0.0)
                } else {
                    (state.keys.forward_axis(), state.keys.strafe_axis())
                };
                if !screen_open && forward == 0.0 && strafe == 0.0 {
                    (forward, strafe) = state.touch.movement(&state.layout);
                }
                if state.flying && !screen_open {
                    let input = state.keys.fly();
                    let input = FlyInput {
                        forward,
                        strafe,
                        ..input
                    };
                    state.camera.fly(&input, frame_dt);
                } else {
                    let input = if screen_open {
                        MoveInput::default()
                    } else {
                        MoveInput {
                            forward,
                            // Vanilla `moveStrafing` is positive to the *left*;
                            // the keyboard and stick are positive to the right.
                            strafe: physics_strafe(strafe),
                            jump: state.keys.space || state.touch.jump(),
                            sneak: state.keys.ctrl || state.touch.sneak(),
                            sprint: state.keys.shift || state.touch.sprint(),
                        }
                    };
                    state.player.yaw = mc_yaw_degrees(state.camera.yaw);
                    state.accumulator += frame_dt;
                    let mut steps = 0;
                    while state.accumulator >= TICK_DT && steps < MAX_SUBSTEPS {
                        let ctx = WorldCollision::new(&state.world);
                        state.player.tick(&ctx, input);
                        state.accumulator -= TICK_DT;
                        steps += 1;
                    }
                    if steps == MAX_SUBSTEPS {
                        state.accumulator = state.accumulator.min(TICK_DT);
                    }
                    let alpha = (state.accumulator / TICK_DT).clamp(0.0, 1.0);
                    state.camera.pos = state.eye(alpha);
                }

                // UI: inventory screen, or controls + hotbar + targeting.
                state.overlay.clear();
                let pixel_screen = (width as f32, height as f32);
                let aspect = width as f32 / height.max(1) as f32;
                let view_proj = state.camera.view_proj(aspect);

                if screen_open {
                    let layout =
                        InventoryLayout::new(width as f32, height as f32, state.screen.craft_size);
                    draw_inventory(
                        &mut state.overlay,
                        pixel_screen,
                        &layout,
                        &state.screen,
                        &state.inventory,
                    );
                } else {
                    state.layout.overlay(&state.touch, &mut state.overlay);
                    draw_hotbar(&mut state.overlay, &state.layout, &state.inventory);

                    let target = state.target();
                    if let Some(hit) = target {
                        let block = state.world.get(hit.x, hit.y, hit.z);
                        draw_outline(
                            &mut state.overlay,
                            pixel_screen,
                            view_proj,
                            block,
                            hit.x,
                            hit.y,
                            hit.z,
                        );
                    }
                    draw_crosshair(&mut state.overlay, pixel_screen);
                    draw_break_progress(
                        &mut state.overlay,
                        pixel_screen,
                        state.break_progress.progress,
                    );
                }

                draw_fps(&mut state.overlay, pixel_screen, state.fps);
                state
                    .slider
                    .draw(&mut state.overlay, pixel_screen, state.daylight);

                // A first-run download (Android) or a cold bake shows a progress
                // screen over everything until the textures are ready. A failure
                // leaves a retry/dismiss screen instead of hiding silently.
                if state.load_error.is_some() {
                    draw_load_failed(&mut state.overlay, (width as f32, height as f32));
                } else if state.loader.is_some() {
                    draw_progress(
                        &mut state.overlay,
                        (width as f32, height as f32),
                        &state.load_stage,
                        state.spinner,
                    );
                }

                let view =
                    FrameView::new(view_proj, state.camera.pos).with_daylight(state.daylight);
                if let Err(e) = state.backend.render(&view, &state.overlay) {
                    log::error!("render: {e}");
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && state.grabbed
        {
            state
                .camera
                .look(dx as f32 * SENSITIVITY, dy as f32 * SENSITIVITY);
        }
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        log::info!("stage: suspended");
        // Stop redrawing and polling while the platform has us in the
        // background; `resumed` puts the loop back into `Poll`.
        self.paused = true;
        event_loop.set_control_flow(ControlFlow::Wait);
        if let Some(state) = self.state.as_mut() {
            // Android can kill a paused app; get the world on disk first.
            state.save_now();
            state.touch.cancel();
            state.keys = Keys::default();
            state.prev_fly_button = false;
            state.prev_craft_button = false;
            state.prev_place_button = false;
            state.break_held = false;
            state.slider_touch = None;
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = self.state.as_mut() {
            state.save_now();
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if self.paused {
            return;
        }
        if let Some(state) = self.state.as_mut() {
            let size = state.window.inner_size();
            if (size.width, size.height) != state.backend.size() {
                if let Err(e) = state.backend.resize(size.width, size.height) {
                    log::error!("resize: {e}");
                }
            }
            state.window.request_redraw();
        }
    }
}

/// A small crosshair at screen centre, so the targeting ray has a visible
/// origin without a font.
fn draw_crosshair(out: &mut Overlay, screen: (f32, f32)) {
    let (cx, cy) = (screen.0 * 0.5, screen.1 * 0.5);
    let arm = (screen.0.min(screen.1) * 0.012).clamp(5.0, 14.0);
    let t = 2.0;
    for color in [[0, 0, 0, 180], [245, 245, 250, 220]] {
        out.rect(screen, cx - arm, cy, cx + arm, cy + t, color);
        out.rect(screen, cx, cy - arm, cx + t, cy + arm, color);
    }
}

/// The break-progress bar under the crosshair. The bar is proportional to the
/// 1.8 break time; the block outline stays visible until the break completes.
fn draw_break_progress(out: &mut Overlay, screen: (f32, f32), progress: f32) {
    if progress <= 0.0 {
        return;
    }
    let progress = progress.clamp(0.0, 1.0);
    let w = (screen.0 * 0.16).clamp(64.0, 240.0);
    let h = (screen.1 * 0.012).clamp(6.0, 14.0);
    let x = (screen.0 - w) * 0.5;
    let y = screen.1 * 0.58;
    out.rect(
        screen,
        x - 2.0,
        y - 2.0,
        x + w + 2.0,
        y + h + 2.0,
        [0, 0, 0, 170],
    );
    out.rect(screen, x, y, x + w, y + h, [40, 40, 48, 220]);
    out.rect(screen, x, y, x + w * progress, y + h, [235, 220, 120, 245]);
}

/// Draws the wireframe outline of the targeted block's shape boxes, projecting
/// world corners to NDC with `view_proj`.
fn draw_outline(
    out: &mut Overlay,
    screen: (f32, f32),
    view_proj: Mat4,
    block: Block,
    x: i32,
    y: i32,
    z: i32,
) {
    let (boxes, n) = shapes::world_boxes(block, x, y, z);
    let thickness = 4.0 * 2.0 / screen.0.min(screen.1).max(1.0);
    let color = [0, 0, 0, 210];
    for b in &boxes[..n] {
        let mut ndc = [[0.0f32; 2]; 8];
        let mut visible = true;
        for (i, slot) in ndc.iter_mut().enumerate() {
            let bx = i & 1;
            let by = (i >> 1) & 1;
            let bz = (i >> 2) & 1;
            let px = if bx == 1 { b[3] } else { b[0] };
            let py = if by == 1 { b[4] } else { b[1] };
            let pz = if bz == 1 { b[5] } else { b[2] };
            let clip = view_proj * Vec4::new(px as f32, py as f32, pz as f32, 1.0);
            if clip.w <= 1e-4 {
                visible = false;
                break;
            }
            *slot = [clip.x / clip.w, clip.y / clip.w];
        }
        if !visible {
            continue;
        }
        // The 12 edges: connect the corners that differ in one bit.
        for i in 0..8usize {
            for bit in [1usize, 2, 4] {
                let j = i ^ bit;
                if j > i {
                    out.line_ndc(ndc[i], ndc[j], thickness, color);
                }
            }
        }
    }
}

/// Draws the FPS number in the top-left with a translucent backdrop.
fn draw_fps(out: &mut Overlay, screen: (f32, f32), fps: f32) {
    let h = (screen.1 * 0.035).clamp(16.0, 44.0);
    let x = 12.0;
    let y = 12.0;
    // Backdrop sized generously for up to three digits.
    out.rect(
        screen,
        x - 6.0,
        y - 6.0,
        x + h * 3.1,
        y + h + 6.0,
        [0, 0, 0, 90],
    );
    out.number(screen, x, y, h, fps.max(0.0) as u32, [235, 240, 255, 235]);
}

/// Draws the texture-loading progress screen: a dim backdrop, an accent bar, a
/// progress bar and the percentage as seven-segment digits (there is no font).
///
/// Android shows this on first run while the client jar streams into app
/// storage; any platform shows it while the atlas bakes.
fn draw_progress(out: &mut Overlay, screen: (f32, f32), stage: &Stage, seconds: f32) {
    let (w, h) = screen;
    out.rect(screen, 0.0, 0.0, w, h, [10, 12, 18, 235]);

    // Accent bar standing in for a title.
    let accent_w = (w * 0.10).max(40.0);
    let accent_h = (h * 0.008).max(3.0);
    out.rect(
        screen,
        (w - accent_w) * 0.5,
        h * 0.40,
        (w + accent_w) * 0.5,
        h * 0.40 + accent_h,
        [110, 200, 130, 230],
    );

    let bar_w = (w * 0.56).max(120.0);
    let bar_h = (h * 0.020).max(6.0);
    let bx = (w - bar_w) * 0.5;
    let by = h * 0.56;
    out.rect(
        screen,
        bx - 3.0,
        by - 3.0,
        bx + bar_w + 3.0,
        by + bar_h + 3.0,
        [255, 255, 255, 40],
    );
    let fraction = stage.fraction();
    if fraction > 0.0 {
        out.rect(
            screen,
            bx,
            by,
            bx + bar_w * fraction,
            by + bar_h,
            [110, 200, 130, 255],
        );
    }

    // Percentage above the bar.
    let digits_h = (h * 0.055).max(14.0);
    let percent = (fraction * 100.0).round().clamp(0.0, 100.0) as u32;
    out.number(
        screen,
        w * 0.5 - digits_h * 0.75,
        by - digits_h - h * 0.02,
        digits_h,
        percent,
        [235, 240, 255, 235],
    );

    // Eight squares orbiting while there is work left.
    if !matches!(stage, Stage::Ready) {
        let cx = w * 0.5;
        let cy = by + bar_h + h * 0.08;
        let radius = (h * 0.045).max(10.0);
        let size = (h * 0.008).max(2.0);
        let angle = seconds * 2.4;
        for i in 0..8 {
            let a = angle + i as f32 / 8.0 * std::f32::consts::TAU;
            let x = cx + a.cos() * radius;
            let y = cy + a.sin() * radius * 0.6;
            let alpha = (60 + i * 24).min(255) as u8;
            out.rect(
                screen,
                x - size,
                y - size,
                x + size,
                y + size,
                [180, 195, 215, alpha],
            );
        }
    }
}

/// Retry and dismiss button rectangles for the load-failure screen.
fn load_failed_buttons(screen: (f32, f32)) -> ([f32; 4], [f32; 4]) {
    let (w, h) = screen;
    let bw = (w * 0.18).clamp(96.0, 240.0);
    let bh = (h * 0.075).clamp(34.0, 72.0);
    let cx = w * 0.5;
    let y = h * 0.60;
    (
        [cx - bw - bw * 0.08, y, cx - bw * 0.08, y + bh],
        [cx + bw * 0.08, y, cx + bw + bw * 0.08, y + bh],
    )
}

/// Pixel hit test for a button rectangle.
fn rect_contains(r: [f32; 4], p: (f64, f64)) -> bool {
    let (x, y) = (p.0 as f32, p.1 as f32);
    x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
}

/// The asset-load failure screen: retry or keep playing with flat colours.
/// There is no font, so the two buttons are symbolic (plus = retry, cross =
/// dismiss).
fn draw_load_failed(out: &mut Overlay, screen: (f32, f32)) {
    let (w, h) = screen;
    out.rect(screen, 0.0, 0.0, w, h, [14, 10, 12, 235]);

    let accent_w = (w * 0.10).max(40.0);
    let accent_h = (h * 0.008).max(3.0);
    out.rect(
        screen,
        (w - accent_w) * 0.5,
        h * 0.36,
        (w + accent_w) * 0.5,
        h * 0.36 + accent_h,
        [220, 70, 70, 235],
    );

    let (retry, dismiss) = load_failed_buttons(screen);
    out.rect(
        screen,
        retry[0],
        retry[1],
        retry[2],
        retry[3],
        [70, 150, 90, 255],
    );
    out.rect(
        screen,
        dismiss[0],
        dismiss[1],
        dismiss[2],
        dismiss[3],
        [90, 90, 100, 255],
    );

    let (rx, ry) = ((retry[0] + retry[2]) * 0.5, (retry[1] + retry[3]) * 0.5);
    let r = (retry[3] - retry[1]) * 0.22;
    out.rect(
        screen,
        rx - r,
        ry - 2.0,
        rx + r,
        ry + 2.0,
        [240, 245, 240, 240],
    );
    out.rect(
        screen,
        rx - 2.0,
        ry - r,
        rx + 2.0,
        ry + r,
        [240, 245, 240, 240],
    );

    let (dx, dy) = (
        (dismiss[0] + dismiss[2]) * 0.5,
        (dismiss[1] + dismiss[3]) * 0.5,
    );
    let d = (dismiss[3] - dismiss[1]) * 0.18;
    out.rect(
        screen,
        dx - d,
        dy - 2.0,
        dx + d,
        dy + 2.0,
        [225, 225, 230, 230],
    );
    out.rect(
        screen,
        dx - 2.0,
        dy - d,
        dx + 2.0,
        dy + d,
        [225, 225, 230, 230],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_physics::TICKS_PER_SECOND;

    #[test]
    fn the_physics_yaw_faces_where_the_camera_looks() {
        assert!((mc_yaw_degrees(0.0) - 180.0).abs() < 1e-4);
        let yaw = mc_yaw_degrees(std::f32::consts::FRAC_PI_2);
        assert!((yaw - 90.0).abs() < 1e-3, "{yaw}");
    }

    #[test]
    fn twenty_ticks_per_second_is_the_tick_length() {
        assert!((TICK_DT * TICKS_PER_SECOND as f32 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_starter_hotbar_is_inventory_backed_and_keeps_granite() {
        let inventory = starting_inventory();
        assert_eq!(
            inventory.get(0).map(ItemStack::item),
            Some(ItemId::IRON_PICKAXE)
        );
        assert_eq!(inventory.get(4).map(ItemStack::item), Some(ItemId::DIRT));
        assert_eq!(
            inventory.get(6),
            Some(ItemStack::with_meta(ItemId::STONE, 64, 1))
        );
        assert_eq!(
            inventory.get(6).and_then(crate::inventory_ui::stack_block),
            Some(Block::new(1, 1))
        );
        assert_eq!(inventory.selected_slot(), 0);
    }

    #[test]
    fn the_cache_base_prefers_internal_then_external_then_temp() {
        let internal = PathBuf::from("/data/user/0/dev.rscraft.play/files");
        let external = PathBuf::from("/storage/emulated/0/Android/data/dev.rscraft.play/files");
        let temp = PathBuf::from("/tmp");
        assert_eq!(
            cache_base_from(Some(internal.clone()), Some(external.clone()), temp.clone()),
            internal
        );
        assert_eq!(
            cache_base_from(None, Some(external.clone()), temp.clone()),
            external
        );
        assert_eq!(cache_base_from(None, None, temp.clone()), temp);
    }

    #[test]
    fn moving_right_is_negative_vanilla_strafing() {
        // D or a rightward stick is +1 here but must be -1 for the physics.
        assert_eq!(physics_strafe(1.0), -1.0);
        assert_eq!(physics_strafe(-0.5), 0.5);
        assert_eq!(physics_strafe(0.0), 0.0);
    }
}
