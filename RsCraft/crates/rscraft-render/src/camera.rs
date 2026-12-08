//! A fly camera: free movement, mouse look, no collision.
//!
//! Pure math with no GPU type, so the projection can be tested without a
//! device. Depth range is `0..1`, which is what wgpu (and therefore Vulkan,
//! Metal and WebGPU) expect.

use glam::{Mat4, Vec3};

/// The camera's position, orientation and lens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlyCamera {
    pub pos: Vec3,
    /// Radians, counter-clockwise about +Y. 0 looks toward -Z.
    pub yaw: f32,
    /// Radians, up-positive, clamped to just short of straight up or down.
    pub pitch: f32,
    /// Vertical field of view, radians.
    pub fov_y: f32,
    /// Blocks per second at full input, before [`FlyInput::boost`].
    pub speed: f32,
    pub near: f32,
    pub far: f32,
}

/// The pitch is clamped short of the poles: at exactly +-PI/2 the look vector
/// and the world up are parallel and the view matrix degenerates.
const PITCH_LIMIT: f32 = std::f32::consts::FRAC_PI_2 - 0.001;

/// One tick of movement input, each axis in `-1..=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlyInput {
    /// Along the look vector.
    pub forward: f32,
    /// Along the right vector.
    pub strafe: f32,
    /// Along world up.
    pub up: f32,
    /// Held modifier: several times faster.
    pub boost: bool,
}

impl FlyInput {
    /// How much faster [`FlyInput::boost`] is.
    pub const BOOST: f32 = 5.0;
}

impl FlyCamera {
    /// Standing on the flat world near its south edge, looking north across it:
    /// the superflat view. The world is 7x7 chunks (blocks -48..63) with its
    /// surface at y 6, so this is eye height a little above that, with the far
    /// rim on the horizon.
    pub fn over_flat_world() -> Self {
        Self {
            pos: Vec3::new(7.5, 8.6, 40.5),
            yaw: 0.0,
            pitch: -0.10,
            fov_y: 70f32.to_radians(),
            speed: 12.0,
            near: 0.05,
            far: 512.0,
        }
    }

    /// The unit vector the camera looks along.
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        // yaw 0 looks toward -Z; positive pitch looks up.
        Vec3::new(-sy * cp, sp, -cy * cp)
    }

    /// The unit vector to the camera's right.
    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cy, 0.0, -sy)
    }

    /// Straight up in world space. Flying, not swimming, so this never tilts.
    pub fn up(&self) -> Vec3 {
        Vec3::Y
    }

    /// Applies a look of `(dx, dy)` radians.
    pub fn look(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx;
        self.pitch = (self.pitch - dy).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Moves for `dt` seconds of input.
    pub fn fly(&mut self, input: &FlyInput, dt: f32) {
        let mut delta =
            self.forward() * input.forward + self.right() * input.strafe + self.up() * input.up;
        if delta.length_squared() > 0.0 {
            // Normalising keeps diagonals from being faster than a straight line.
            delta = delta.normalize();
        }
        let speed = self.speed * if input.boost { FlyInput::BOOST } else { 1.0 };
        self.pos += delta * speed * dt;
    }

    /// World to clip, for a viewport of `aspect` = width / height.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov_y, aspect.max(0.0001), self.near, self.far)
            * Mat4::look_to_rh(self.pos, self.forward(), self.up())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_zero_looks_down_negative_z() {
        let cam = FlyCamera {
            yaw: 0.0,
            pitch: 0.0,
            ..FlyCamera::over_flat_world()
        };
        let f = cam.forward();
        assert!((f.z + 1.0).abs() < 1e-6, "{f:?}");
        assert!(f.x.abs() < 1e-6 && f.y.abs() < 1e-6, "{f:?}");
        let r = cam.right();
        assert!((r.x - 1.0).abs() < 1e-6, "{r:?}");
    }

    #[test]
    fn forward_and_right_are_orthonormal_and_perpendicular() {
        for yaw in [-3.0, -1.0, 0.0, 0.7, 3.0] {
            for pitch in [-1.4, -0.5, 0.0, 0.5, 1.4] {
                let cam = FlyCamera {
                    yaw,
                    pitch,
                    ..FlyCamera::over_flat_world()
                };
                let (f, r) = (cam.forward(), cam.right());
                assert!((f.length() - 1.0).abs() < 1e-5, "{f:?}");
                assert!((r.length() - 1.0).abs() < 1e-5, "{r:?}");
                assert!(f.dot(r).abs() < 1e-5, "yaw {yaw} pitch {pitch}");
            }
        }
    }

    #[test]
    fn pitch_cannot_pass_the_pole() {
        let mut cam = FlyCamera::over_flat_world();
        for _ in 0..100 {
            cam.look(0.0, 0.5);
        }
        assert!(cam.pitch <= PITCH_LIMIT);
        for _ in 0..200 {
            cam.look(0.0, -0.5);
        }
        assert!(cam.pitch >= -PITCH_LIMIT);
        // The view matrix stays finite at the limit.
        assert!(cam.view_proj(1.5).is_finite());
    }

    #[test]
    fn flying_forward_moves_along_the_look_vector() {
        let mut cam = FlyCamera {
            yaw: 0.0,
            pitch: 0.0,
            speed: 10.0,
            ..FlyCamera::over_flat_world()
        };
        let start = cam.pos;
        cam.fly(
            &FlyInput {
                forward: 1.0,
                ..Default::default()
            },
            1.0,
        );
        let moved = cam.pos - start;
        assert!((moved.z + 10.0).abs() < 1e-4, "{moved:?}");
        assert!(moved.x.abs() < 1e-4);
    }

    #[test]
    fn a_diagonal_is_not_faster_than_a_straight_line() {
        let mut straight = FlyCamera {
            speed: 10.0,
            pitch: 0.0,
            ..FlyCamera::over_flat_world()
        };
        let mut diagonal = straight;
        straight.fly(
            &FlyInput {
                forward: 1.0,
                ..Default::default()
            },
            1.0,
        );
        diagonal.fly(
            &FlyInput {
                forward: 1.0,
                strafe: 1.0,
                ..Default::default()
            },
            1.0,
        );
        let a = (straight.pos - FlyCamera::over_flat_world().pos).length();
        let b = (diagonal.pos - FlyCamera::over_flat_world().pos).length();
        assert!((a - b).abs() < 1e-4, "{a} vs {b}");
    }

    #[test]
    fn the_projection_uses_the_zero_to_one_depth_range() {
        // wgpu's NDC puts the near plane at depth 0 and the far plane at 1
        // (Vulkan, Metal and WebGPU do the same; OpenGL did not). Getting this
        // wrong is an invisible-everything bug, so pin it.
        let cam = FlyCamera::over_flat_world();
        let m = cam.view_proj(16.0 / 9.0);
        let depth = |distance: f32| {
            let p = cam.pos + cam.forward() * distance;
            let clip = m * p.extend(1.0);
            clip.z / clip.w
        };
        assert!(depth(cam.near).abs() < 1e-3, "near: {}", depth(cam.near));
        assert!(
            (depth(cam.far) - 1.0).abs() < 1e-2,
            "far: {}",
            depth(cam.far)
        );
        // And it increases away from the camera, which `Less` needs.
        assert!(depth(cam.near) < depth(cam.near * 10.0));
        assert!(depth(cam.near * 10.0) < depth(cam.far));
    }

    #[test]
    fn a_point_ahead_lands_in_the_middle_of_the_screen() {
        let cam = FlyCamera {
            yaw: 0.0,
            pitch: 0.0,
            ..FlyCamera::over_flat_world()
        };
        let ahead = cam.pos + cam.forward() * 10.0;
        let clip = cam.view_proj(1.0) * ahead.extend(1.0);
        assert!(clip.w > 0.0, "{clip:?}");
        assert!((clip.x / clip.w).abs() < 1e-5, "{clip:?}");
        assert!((clip.y / clip.w).abs() < 1e-5, "{clip:?}");
    }
}
