//! Vanilla-style GUI scaling.
//!
//! 1.8.9's auto GUI scale is the largest integer that keeps a 320x240 logical
//! viewport on screen, capped so a phone does not make everything tiny. All
//! screen code below works in these logical units.

/// The chosen scale and the logical viewport it produces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiScale {
    /// Physical pixels per logical unit (always an integer >= 1).
    pub factor: f32,
    /// Logical viewport width, `physical_width / factor`.
    pub width: f32,
    /// Logical viewport height.
    pub height: f32,
}

impl UiScale {
    /// Pick a scale for a physical window size.
    pub fn fit(physical_width: f32, physical_height: f32) -> Self {
        let width = physical_width.max(1.0);
        let height = physical_height.max(1.0);
        let factor = (width / 320.0).min(height / 240.0).floor().clamp(1.0, 4.0);
        Self {
            factor,
            width: width / factor,
            height: height / factor,
        }
    }

    /// Physical pixels to logical units.
    pub fn to_logical(self, x: f32, y: f32) -> (f32, f32) {
        (x / self.factor, y / self.factor)
    }

    /// Logical units to physical pixels.
    pub fn to_physical(self, x: f32, y: f32) -> (f32, f32) {
        (x * self.factor, y * self.factor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_window_uses_scale_two() {
        let scale = UiScale::fit(854.0, 480.0);
        assert_eq!(scale.factor, 2.0);
        assert_eq!((scale.width, scale.height), (427.0, 240.0));
    }

    #[test]
    fn a_landscape_phone_caps_at_four() {
        let scale = UiScale::fit(2340.0, 1080.0);
        assert_eq!(scale.factor, 4.0);
        assert!((scale.width - 585.0).abs() < 0.01);
    }

    #[test]
    fn a_small_window_never_goes_below_one() {
        let scale = UiScale::fit(300.0, 200.0);
        assert_eq!(scale.factor, 1.0);
        assert_eq!((scale.width, scale.height), (300.0, 200.0));
    }

    #[test]
    fn conversion_round_trips() {
        let scale = UiScale::fit(1080.0, 2340.0);
        let (x, y) = scale.to_logical(123.0, 456.0);
        let (px, py) = scale.to_physical(x, y);
        assert!((px - 123.0).abs() < 1e-4);
        assert!((py - 456.0).abs() < 1e-4);
    }
}
