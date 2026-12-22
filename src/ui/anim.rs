//! Ressort amorti critique : pas de rebond, et une nouvelle cible en plein mouvement
//! repart de la position et de la vitesse courantes.

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    velocity: f32,
    target: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0, target: value }
    }

    pub fn to(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        *self = Self::new(value);
    }

    /// Avance de `dt` secondes. `duration` : temps pour parcourir 99 % du chemin.
    /// Solution exacte, donc stable quel que soit `dt`. Vrai tant que ça bouge.
    pub fn step(&mut self, dt: f32, duration: f32, epsilon: f32) -> bool {
        let w = 6.64 / duration;
        let x = self.value - self.target;
        let c = self.velocity + w * x;
        let e = (-w * dt).exp();
        self.value = self.target + (x + c * dt) * e;
        self.velocity = (self.velocity - w * c * dt) * e;
        if (self.value - self.target).abs() < epsilon && self.velocity.abs() * duration < epsilon * 8.0 {
            self.snap(self.target);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Spring, seconds: f32) -> f32 {
        let mut max = f32::MIN;
        for _ in 0..(seconds * 60.0) as usize {
            s.step(1.0 / 60.0, 0.24, 0.1);
            max = max.max(s.value);
        }
        max
    }

    #[test]
    fn arrives_on_time_without_overshoot() {
        let mut s = Spring::new(0.0);
        s.to(100.0);
        assert!(run(&mut s, 0.25) <= 100.0);
        assert!(s.value > 98.0, "{}", s.value);
        run(&mut s, 0.2);
        assert_eq!(s.value, 100.0);
    }

    #[test]
    fn a_long_pause_does_not_explode() {
        let mut s = Spring::new(0.0);
        s.to(100.0);
        assert!(!s.step(30.0, 0.24, 0.1));
        assert_eq!(s.value, 100.0);
    }

    #[test]
    fn a_new_target_keeps_the_motion_continuous() {
        let mut s = Spring::new(0.0);
        s.to(100.0);
        run(&mut s, 0.05);
        let before = s.value;
        s.to(0.0);
        s.step(0.001, 0.24, 0.1);
        assert!((s.value - before).abs() < 2.0);
    }
}
