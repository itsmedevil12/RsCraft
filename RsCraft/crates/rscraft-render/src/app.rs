//! Window, input and the frame loop.
//!
//! Everything here is glue: it owns a window, turns keys and touches into
//! movement input, steps the [`Player`] on a fixed 20 TPS clock, interpolates
//! the camera between ticks for smooth rendering, and draws. A fly toggle
//! (the `F` key, or the on-screen Fly button) keeps the old free camera around
//! for debugging.
//!
//! The split of responsibilities mirrors vanilla: the physics owns position and
//! collision, the camera owns only yaw/pitch and the eye. Movement input goes to
//! the physics while walking; while flying it goes straight to the camera.

use crate::backend::{FrameView, RenderBackend};
use crate::camera::{FlyCamera, FlyInput};
use crate::collision::WorldCollision;
use crate::gpu::WgpuBackend;
use crate::mesh::mesh_world;
use crate::touch::{TouchInput, TouchLayout};
use crate::ui::Overlay;
use glam::Vec3;
use rscraft_physics::{Input as MoveInput, Player};
use rscraft_world::World as VoxelWorld;
use rscraft_world::flat::flat_world;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

/// How much world is loaded: `radius` chunks each way.
const FLAT_RADIUS: i32 = 3;

/// Radians of look per pixel of mouse motion.
const SENSITIVITY: f32 = 0.0025;

/// Radians of look per pixel of finger drag. A drag has far fewer pixels than
/// a mouse slide, so it is turned up.
const TOUCH_SENSITIVITY: f32 = 0.006;

/// A long stall (a breakpoint, a window drag, the app being backgrounded) must
/// not teleport the camera.
const MAX_DT: f32 = 0.1;

/// Physics runs at exactly 20 ticks per second, like Java Edition.
const TICK_DT: f32 = 1.0 / 20.0;

/// Never simulate more than this many ticks in one frame, so a huge stall
/// cannot spiral.
const MAX_SUBSTEPS: u32 = 5;

/// Player eye height above the feet, in blocks (1.8's `EntityPlayerSP`).
const EYE_HEIGHT: f64 = 1.62;

/// Where the player starts: on the flat surface, near the south rim looking
/// north across it. The flat world's grass top is at y = 6.
const SPAWN: (f64, f64, f64) = (7.5, 6.0, 40.5);

/// Runs the frame loop on a desktop.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    crate::init_logging();
    run_with_event_loop(EventLoop::builder().build()?)
}

/// Runs the frame loop on Android, associating the activity with the event loop.
#[cfg(target_os = "android")]
pub fn run_android(
    app: winit::platform::android::activity::AndroidApp,
) -> Result<(), Box<dyn std::error::Error>> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    crate::init_logging();
    let mut builder = EventLoop::builder();
    builder.with_android_app(app);
    run_with_event_loop(builder.build()?)
}

fn run_with_event_loop(event_loop: EventLoop<()>) -> Result<(), Box<dyn std::error::Error>> {
    // Poll, not Wait: the camera moves every frame, so there is always a frame
    // worth drawing.
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// The keys the frame loop reads. Their meaning depends on the fly toggle:
/// Space/Ctrl/Shift are jump/sneak/sprint on foot and up/down/boost in the air.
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

    /// The fly camera input these keys stand for.
    fn fly(self) -> FlyInput {
        FlyInput {
            forward: self.forward_axis(),
            strafe: self.strafe_axis(),
            up: axis(self.space, self.ctrl),
            boost: self.shift,
        }
    }

    /// Sets the key, returning what it maps to, or `None`.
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
///
/// The camera's yaw is 0 toward -Z and grows counter-clockwise; Java's yaw is 0
/// toward +Z and grows clockwise. The two are related by `java = π − camera`.
fn mc_yaw_degrees(camera_yaw: f32) -> f32 {
    (std::f32::consts::PI - camera_yaw).to_degrees()
}

struct State {
    window: Arc<Window>,
    backend: WgpuBackend,
    camera: FlyCamera,
    world: VoxelWorld,
    player: Player,
    flying: bool,
    keys: Keys,
    touch: TouchInput,
    /// Touch controls hit-test and draw in physical window pixels.
    layout: TouchLayout,
    /// Rebuilt each frame; reused so the controls cost no allocation.
    overlay: Overlay,
    last: Instant,
    grabbed: bool,
    /// Fractional ticks left over from the last frame.
    accumulator: f32,
    /// Last frame's Fly-button state, to detect the press edge.
    prev_fly_button: bool,
}

impl State {
    /// The eye position for the current (interpolated) player state.
    fn eye(&self, alpha: f32) -> Vec3 {
        let prev = self.player.prev_pos;
        let cur = self.player.pos;
        let a = f64::from(alpha);
        let x = prev.x + (cur.x - prev.x) * a;
        let y = prev.y + (cur.y - prev.y) * a;
        let z = prev.z + (cur.z - prev.z) * a;
        Vec3::new(x as f32, (y + EYE_HEIGHT) as f32, z as f32)
    }

    /// Toggles the fly camera, snapping the camera to the player's eye so the
    /// switch never teleports the view. The player keeps its own position.
    fn toggle_fly(&mut self) {
        self.flying = !self.flying;
        self.camera.pos = self.eye(0.0);
        self.accumulator = 0.0;
        log::info!("fly {}", if self.flying { "on" } else { "off" });
    }
}

#[derive(Default)]
pub struct App {
    state: Option<State>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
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
        // wgpu startup runs inside `catch_unwind`: on Android a panic that
        // reached the framework would abort the process with nothing in
        // logcat, which is indistinguishable from "it closed instantly".
        let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            WgpuBackend::new(window.clone(), event_loop.owned_display_handle())
        }));
        let mut backend = match started {
            Ok(Ok(backend)) => backend,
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

        let world = flat_world(FLAT_RADIUS);
        let mesh = mesh_world(&world);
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

        // Pointer lock is what makes mouse look usable. A phone has no cursor,
        // so only try it where it means something.
        let grabbed = !cfg!(target_os = "android")
            && window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                .is_ok();
        window.set_cursor_visible(!grabbed);

        let mut camera = FlyCamera::over_flat_world();
        let player = Player::new(SPAWN.0, SPAWN.1, SPAWN.2);
        camera.pos = Vec3::new(
            SPAWN.0 as f32,
            (SPAWN.1 + EYE_HEIGHT) as f32,
            SPAWN.2 as f32,
        );
        let mut state = State {
            window,
            backend,
            camera,
            world,
            player,
            flying: false,
            keys: Keys::default(),
            touch: TouchInput::default(),
            layout: TouchLayout::new(width as f32, height as f32),
            overlay: Overlay::new(),
            last: Instant::now(),
            grabbed,
            accumulator: 0.0,
            prev_fly_button: false,
        };
        // One physics tick so the player is grounded before the first frame.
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
                "touch (left stick, right look, jump/sprint/sneak/fly buttons)"
            } else {
                "keyboard + mouse (F toggles fly)"
            },
            if grabbed { "on" } else { "off" }
        );

        self.state = Some(state);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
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
                if code == KeyCode::Escape {
                    event_loop.exit();
                    return;
                }
                if code == KeyCode::KeyF {
                    if key_state == ElementState::Pressed {
                        state.toggle_fly();
                    }
                    return;
                }
                state.keys.set(code, key_state == ElementState::Pressed);
            }
            // Touch. `width` is the touch surface in physical pixels, which is
            // what `location` is in too.
            WindowEvent::Touch(touch) => {
                let pos = (touch.location.x, touch.location.y);
                match touch.phase {
                    TouchPhase::Started => state.touch.down(touch.id, pos, &state.layout),
                    TouchPhase::Moved => {
                        if let Some((dx, dy)) = state.touch.moved(touch.id, pos, TOUCH_SENSITIVITY)
                        {
                            state.camera.look(dx, dy);
                        }
                    }
                    TouchPhase::Ended | TouchPhase::Cancelled => state.touch.up(touch.id),
                }
            }
            WindowEvent::TouchpadPressure { .. } => {}
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let frame_dt = (now - state.last).as_secs_f32().min(MAX_DT);
                state.last = now;

                let (width, height) = state.backend.size();
                state.layout = TouchLayout::new(width as f32, height as f32);

                // Fly toggle from the on-screen button (rising edge only).
                let fly_button = state.touch.fly();
                if fly_button && !state.prev_fly_button {
                    state.toggle_fly();
                }
                state.prev_fly_button = fly_button;

                // Movement input: the keyboard wins where it is used.
                let (mut forward, mut strafe) =
                    (state.keys.forward_axis(), state.keys.strafe_axis());
                if forward == 0.0 && strafe == 0.0 {
                    (forward, strafe) = state.touch.movement(&state.layout);
                }

                if state.flying {
                    let input = state.keys.fly();
                    let input = FlyInput {
                        forward,
                        strafe,
                        ..input
                    };
                    state.camera.fly(&input, frame_dt);
                } else {
                    let input = MoveInput {
                        forward,
                        strafe,
                        jump: state.keys.space || state.touch.jump(),
                        sneak: state.keys.ctrl || state.touch.sneak(),
                        sprint: state.keys.shift || state.touch.sprint(),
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
                        // Drop the backlog; do not try to catch up forever.
                        state.accumulator = state.accumulator.min(TICK_DT);
                    }
                    let alpha = (state.accumulator / TICK_DT).clamp(0.0, 1.0);
                    state.camera.pos = state.eye(alpha);
                }

                state.overlay.clear();
                state.layout.overlay(&state.touch, &mut state.overlay);

                let aspect = width as f32 / height.max(1) as f32;
                let view = FrameView::new(state.camera.view_proj(aspect), state.camera.pos);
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

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        // A backgrounded app must not keep a finger down.
        if let Some(state) = self.state.as_mut() {
            state.touch.cancel();
            state.keys = Keys::default();
            state.prev_fly_button = false;
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(state) = self.state.as_mut() {
            // Android hands out a transient size at `resumed`. Rather than
            // trust that a Resized event arrives for the real one, the surface
            // is kept in step with the window here; it is two integers.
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

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_physics::TICKS_PER_SECOND;

    #[test]
    fn the_physics_yaw_faces_where_the_camera_looks() {
        // Camera yaw 0 looks toward -Z; Java yaw 180 does too.
        assert!((mc_yaw_degrees(0.0) - 180.0).abs() < 1e-4);
        // Camera yaw +90° looks toward -X; Java yaw 90 does too.
        let yaw = mc_yaw_degrees(std::f32::consts::FRAC_PI_2);
        assert!((yaw - 90.0).abs() < 1e-3, "{yaw}");
    }

    #[test]
    fn twenty_ticks_per_second_is_the_tick_length() {
        assert!((TICK_DT * TICKS_PER_SECOND as f32 - 1.0).abs() < 1e-6);
    }
}
