//! Critically-damped harmonic spring physics engine for silky iPhone-style Dynamic Island morphing.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandMode {
    /// Minimal idle pill floating at top-center
    Compact,
    /// Subtle elastic expansion on mouse hover
    Hover,
    /// Temporary floating notification / volume / clipboard toast
    Toast,
    /// Live screen color picker swatch bar
    Eyedropper,
    /// Full Riftroam-inspired minimal matte-obsidian HUD panel
    Expanded,
    /// Smoothly collapsed out of sight when fullscreen gaming/video is active
    Hidden,
}

impl IslandMode {
    /// Target (width, height, corner_radius) in logical pixels.
    pub fn target_geometry(self) -> (f32, f32, f32) {
        match self {
            IslandMode::Compact => (236.0, 36.0, 18.0),
            IslandMode::Hover => (312.0, 42.0, 21.0),
            IslandMode::Toast => (360.0, 54.0, 22.0),
            IslandMode::Eyedropper => (288.0, 48.0, 22.0),
            IslandMode::Expanded => (536.0, 304.0, 24.0),
            IslandMode::Hidden => (90.0, 4.0, 2.0),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Advance spring simulation by `dt` seconds using semi-implicit Euler integration.
    pub fn step(&mut self, dt: f32) -> bool {
        let clamped_dt = dt.min(0.033);
        let force = (self.target - self.value) * self.stiffness;
        let damp = -self.velocity * self.damping;
        self.velocity += (force + damp) * clamped_dt;
        self.value += self.velocity * clamped_dt;

        if (self.target - self.value).abs() < 0.08 && self.velocity.abs() < 0.08 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct IslandPhysics {
    pub width: Spring,
    pub height: Spring,
    pub radius: Spring,
    pub opacity: Spring,
}

impl IslandPhysics {
    pub fn new(mode: IslandMode) -> Self {
        let (w, h, r) = mode.target_geometry();
        // Snappy, zero-lag 144Hz-ready spring curve (crisp elastic settle, no sluggishness)
        Self {
            width: Spring::new(w, 480.0, 37.0),
            height: Spring::new(h, 480.0, 37.0),
            radius: Spring::new(r, 440.0, 36.0),
            opacity: Spring::new(1.0, 340.0, 34.0),
        }
    }

    pub fn set_mode(&mut self, mode: IslandMode) {
        let (w, h, r) = mode.target_geometry();
        self.width.set_target(w);
        self.height.set_target(h);
        self.radius.set_target(r);
        self.opacity.set_target(if mode == IslandMode::Hidden { 0.0 } else { 1.0 });
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let a = self.width.step(dt);
        let b = self.height.step(dt);
        let c = self.radius.step(dt);
        let d = self.opacity.step(dt);
        a || b || c || d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_expanded_target() {
        let mut phys = IslandPhysics::new(IslandMode::Compact);
        phys.set_mode(IslandMode::Expanded);
        for _ in 0..180 {
            phys.step(1.0 / 120.0);
        }
        let (tw, th, tr) = IslandMode::Expanded.target_geometry();
        assert!((phys.width.value - tw).abs() < 0.5);
        assert!((phys.height.value - th).abs() < 0.5);
        assert!((phys.radius.value - tr).abs() < 0.5);
    }
}
