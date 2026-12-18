use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Health {
    pub current: f32,
    pub max: f32,
    #[serde(default)]
    pub invulnerable_secs: f32,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct Damage {
    pub amount: f32,
    #[serde(default)]
    pub knockback: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HealthState {
    health: Health,
    cooldown_ticks: u64,
    remaining_ticks: u64,
}

impl HealthState {
    pub fn new(health: Health, ticks_per_second: f32) -> Self {
        Self {
            health,
            cooldown_ticks: (health.invulnerable_secs * ticks_per_second).ceil() as u64,
            remaining_ticks: 0,
        }
    }

    pub fn current(&self) -> f32 {
        self.health.current
    }

    pub fn max(&self) -> f32 {
        self.health.max
    }

    pub fn advance_tick(&mut self) {
        self.remaining_ticks = self.remaining_ticks.saturating_sub(1);
    }

    pub fn apply_damage(&mut self, amount: f64) -> bool {
        if !amount.is_finite() || amount <= 0.0 || self.remaining_ticks != 0 {
            return false;
        }
        let current = (f64::from(self.health.current) - amount).max(0.0) as f32;
        if current >= self.health.current {
            return false;
        }
        self.health.current = current;
        self.remaining_ticks = self.cooldown_ticks;
        true
    }
}
