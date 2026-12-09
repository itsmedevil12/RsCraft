//! RsCraft's renderer.
//!
//! Split so the parts that need no GPU are testable on a headless machine:
//!
//! * [`mesh`] turns a [`rscraft_world::World`] into vertices, culling hidden
//!   faces. Pure CPU.
//! * [`camera`] is a fly camera. Pure math.
//! * [`palette`] is the flat colour table standing in for Mojang's textures.
//! * [`backend`] is the GPU seam: one small trait, so a second backend (Vulkan
//!   through ash, GLES through glutin, a Null backend in tests) can be added
//!   without touching anything above it.
//! * `gpu` is the wgpu implementation of that trait, and the only code that
//!   knows wgpu exists.
#![deny(unsafe_code)]

pub mod backend;
pub mod break_progress;
pub mod camera;
pub mod chunkmeshes;
pub mod collision;
pub mod inventory_ui;
pub mod lighting;
pub mod mesh;
pub mod palette;
pub mod persistence;
pub mod rng;
pub mod shapes;
pub mod targeting;
pub mod textures;
pub mod touch;
pub mod ui;

#[cfg(feature = "gpu")]
pub mod app;
#[cfg(feature = "gpu")]
pub mod gpu;
#[cfg(feature = "gpu")]
pub mod loader;

pub use backend::{FrameView, NullBackend, RenderBackend};
pub use break_progress::{BreakKey, BreakProgress};
pub use camera::{FlyCamera, FlyInput};
pub use chunkmeshes::{ChunkMeshes, affected_chunks};
pub use collision::{WorldCollision, block_collision_box, block_collision_boxes};
pub use inventory_ui::{InventoryLayout, InventoryScreen, SlotTarget, draw_inventory};
pub use lighting::{BakedChunk, LightingPool, light_neighbourhood, snapshot};
pub use mesh::{Mesh, Vertex, mesh_world, mesh_world_with};
pub use persistence::{PlayerSave, SaveGame};
pub use shapes::{BlockShape, ID_SLAB, ID_STAIRS};
pub use targeting::{BlockHit, REACH_CREATIVE, REACH_SURVIVAL, raycast};
pub use textures::Textures;
pub use touch::{TouchInput, TouchLayout};
pub use ui::{Overlay, UiVertex};

#[cfg(target_os = "android")]
pub mod android;

/// Installs the log sink: logcat on Android, where stdout goes nowhere, and
/// stderr everywhere else. Also routes panics to the same place, so a crash on
/// a phone leaves a message in logcat instead of nothing.
pub fn init_logging() {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            // Log the file and line explicitly: on Android the default hook's
            // message is easy to lose in logcat, and a panic that unwinds into
            // the platform aborts the process with no other trace.
            let location = match info.location() {
                Some(l) => format!("{}:{}:{}", l.file(), l.line(), l.column()),
                None => "<unknown location>".to_owned(),
            };
            let payload = info.payload();
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "<non-string panic>".to_owned());
            let thread = std::thread::current();
            let name = thread.name().unwrap_or("<unnamed>");
            log::error!("PANIC in thread '{name}' at {location}: {message}");
            // A panic on the render thread usually ends the process on Android;
            // flush so the line is not lost with the logger.
            log::logger().flush();
        }));
    });

    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("rscraft"),
    );

    #[cfg(not(target_os = "android"))]
    {
        struct Stderr;
        impl log::Log for Stderr {
            fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
                metadata.level() <= log::Level::Info
            }
            fn log(&self, record: &log::Record<'_>) {
                if self.enabled(record.metadata()) {
                    eprintln!("{}: {}", record.level(), record.args());
                }
            }
            fn flush(&self) {}
        }
        static STDERR: Stderr = Stderr;
        // A second call is harmless; `set_logger` failing just means one is
        // already installed, which is what we wanted anyway.
        let _ = log::set_logger(&STDERR);
        log::set_max_level(log::LevelFilter::Info);
    }
}
