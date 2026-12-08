//! The GPU seam.
//!
//! Everything above this file — meshing, the camera, the palette — is pure CPU.
//! Everything below it is one backend. A backend needs to do three things and
//! nothing else, so a second one (a `ash` Vulkan backend, a GLES backend, or
//! [`NullBackend`] for tests) is a new `impl` rather than a refactor.
//!
//! Nothing here mentions `wgpu`, `winit` or a window: the trait deliberately
//! speaks in plain numbers so that a backend which is not wgpu, and a caller
//! which is not a window, can both use it.

use crate::mesh::Mesh;
use crate::ui::Overlay;
use glam::{Mat4, Vec3};

/// One frame's camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameView {
    /// World to clip space, depth `0..1`.
    pub view_proj: Mat4,
    /// Where the camera is, for backends that want camera-relative precision.
    pub camera: Vec3,
    /// Debug time-of-day scale: 1 is noon, 0 is night. Sky light is scaled by
    /// it, block light is not.
    pub daylight: f32,
}

impl FrameView {
    pub fn new(view_proj: Mat4, camera: Vec3) -> Self {
        Self {
            view_proj,
            camera,
            daylight: 1.0,
        }
    }

    /// Sets the debug time-of-day scale, clamped to `0..=1`.
    pub fn with_daylight(mut self, daylight: f32) -> Self {
        self.daylight = daylight.clamp(0.0, 1.0);
        self
    }
}

/// What a backend can be asked to do.
pub trait RenderBackend {
    /// All three methods return this; for the wgpu backend it is
    /// [`BackendError`].
    type Error: std::error::Error + Send + Sync + 'static;

    /// The drawable changed size, in physical pixels.
    fn resize(&mut self, width: u32, height: u32) -> Result<(), Self::Error>;

    /// Replaces the world geometry. Called when the world changes, not per
    /// frame.
    fn set_mesh(&mut self, mesh: &Mesh) -> Result<(), Self::Error>;

    /// Draws one frame: the world, then `ui` over it.
    fn render(&mut self, view: &FrameView, ui: &Overlay) -> Result<(), Self::Error>;

    /// A short name, for logs and the window title.
    fn name(&self) -> &'static str;
}

/// A backend error: a backend's own message, since each one has its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError(pub String);

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BackendError {}

impl From<String> for BackendError {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<&str> for BackendError {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// A backend that draws nothing and remembers what it was asked to do.
///
/// Its purpose is the headless test: the whole frame pipeline above the GPU can
/// run, and be checked, on a machine with no display and no Vulkan loader.
#[derive(Debug, Default)]
pub struct NullBackend {
    pub frames: u64,
    pub size: (u32, u32),
    pub faces: usize,
    pub vertices: usize,
    pub ui_triangles: usize,
    pub last_view: Option<FrameView>,
}

impl RenderBackend for NullBackend {
    type Error = BackendError;

    fn resize(&mut self, width: u32, height: u32) -> Result<(), Self::Error> {
        self.size = (width, height);
        Ok(())
    }

    fn set_mesh(&mut self, mesh: &Mesh) -> Result<(), Self::Error> {
        self.faces = mesh.faces;
        self.vertices = mesh.vertices.len();
        Ok(())
    }

    fn render(&mut self, view: &FrameView, ui: &Overlay) -> Result<(), Self::Error> {
        self.frames += 1;
        self.last_view = Some(*view);
        self.ui_triangles += ui.triangles();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "null"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_null_backend_runs_the_pipeline_without_a_gpu() {
        use rscraft_world::flat::flat_world;
        let mesh = crate::mesh::mesh_world(&flat_world(0));
        let mut backend = NullBackend::default();
        backend.resize(1280, 720).unwrap();
        backend.set_mesh(&mesh).unwrap();
        let camera = crate::camera::FlyCamera::over_flat_world();
        let view = FrameView::new(camera.view_proj(1280.0 / 720.0), camera.pos);
        let mut ui = Overlay::new();
        crate::TouchLayout::new(1280.0, 720.0).overlay(&crate::TouchInput::default(), &mut ui);
        assert!(!ui.is_empty());
        for _ in 0..3 {
            backend.render(&view, &ui).unwrap();
        }
        assert_eq!(backend.frames, 3);
        assert_eq!(backend.ui_triangles, ui.triangles() * 3);
        assert_eq!(backend.size, (1280, 720));
        assert_eq!(backend.faces, mesh.faces);
        assert_eq!(backend.name(), "null");
    }
}
