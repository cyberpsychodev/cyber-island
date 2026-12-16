//! Built-in Pomodoro / Focus timer state machine for cyber-island.

use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct PomodoroTimer {
    pub total_secs: u64,
    pub remaining_secs: u64,
    pub running: bool,
    last_tick: Instant,
    pub completed_flash: bool,
}

impl PomodoroTimer {
    pub fn new(minutes: u64) -> Self {
        let secs = minutes.max(1) * 60;
        Self {
            total_secs: secs,
            remaining_secs: secs,
            running: false,
            last_tick: Instant::now(),
            completed_flash: false,
        }
    }

    pub fn toggle(&mut self) {
        if self.remaining_secs == 0 {
            self.reset();
        }
        self.running = !self.running;
        self.last_tick = Instant::now();
        self.completed_flash = false;
    }

    pub fn reset(&mut self) {
        self.remaining_secs = self.total_secs;
        self.running = false;
        self.last_tick = Instant::now();
        self.completed_flash = false;
    }

    pub fn add_five_minutes(&mut self) {
        self.total_secs += 300;
        self.remaining_secs += 300;
    }

    pub fn set_minutes(&mut self, minutes: u64) {
        let secs = minutes.max(1) * 60;
        self.total_secs = secs;
        self.remaining_secs = secs;
        self.running = true;
        self.last_tick = Instant::now();
        self.completed_flash = false;
    }

    /// Tick the timer; returns `true` on the exact moment it reaches 00:00.
    pub fn tick(&mut self) -> bool {
        if !self.running {
            return false;
        }
        let elapsed = self.last_tick.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let dec = elapsed.as_secs();
            self.last_tick = Instant::now();
            if dec >= self.remaining_secs {
                self.remaining_secs = 0;
                self.running = false;
                self.completed_flash = true;
                return true;
            } else {
                self.remaining_secs -= dec;
            }
        }
        false
    }

    pub fn progress(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        1.0 - (self.remaining_secs as f32 / self.total_secs as f32)
    }

    pub fn formatted(&self) -> String {
        let m = self.remaining_secs / 60;
        let s = self.remaining_secs % 60;
        format!("{:02}:{:02}", m, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_resets_correctly() {
        let mut p = PomodoroTimer::new(25);
        assert_eq!(p.formatted(), "25:00");
        p.add_five_minutes();
        assert_eq!(p.formatted(), "30:00");
        p.toggle();
        assert!(p.running);
        p.reset();
        assert!(!p.running);
        assert_eq!(p.formatted(), "30:00");
    }
}
