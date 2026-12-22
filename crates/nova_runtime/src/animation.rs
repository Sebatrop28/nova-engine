use crate::input::GameInput;
use bevy::prelude::*;
use nova_core::{AnimationTriggerCondition, SpriteAnimation};
use nova_scripting::InputSnapshot;
use std::time::Duration;

const FRAME_UNITS: u128 = Duration::from_secs(1).as_nanos();
const MOVE_EPSILON_SQ: f32 = 1e-6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AnimationRuntimeEvent {
    Start,
    TriggerEnter(String),
    CollisionEnter(String),
    Attack,
    CustomEvent(String),
}

#[derive(Component)]
pub(crate) struct SpritePlayback {
    animation: SpriteAnimation,
    active_clip: String,
    phase: u128,
    playing: bool,
    pending_return_clip: Option<String>,
    active_one_shot_priority: Option<i32>,
    timer_elapsed: Vec<f32>,
    timer_fired: Vec<bool>,
    last_position: Option<Vec2>,
    idle_grace_secs: f32,
    pending_events: Vec<AnimationRuntimeEvent>,
}

impl SpritePlayback {
    pub(crate) fn new(animation: &SpriteAnimation) -> Option<Self> {
        let trigger_count = animation.triggers.len();
        let mut playback = Self {
            animation: animation.clone(),
            active_clip: String::new(),
            phase: 0,
            playing: false,
            pending_return_clip: None,
            active_one_shot_priority: None,
            timer_elapsed: vec![0.0; trigger_count],
            timer_fired: vec![false; trigger_count],
            last_position: None,
            idle_grace_secs: 0.0,
            pending_events: vec![AnimationRuntimeEvent::Start],
        };
        playback.play(&animation.initial_clip).then_some(playback)
    }

    pub(crate) fn play(&mut self, name: &str) -> bool {
        self.play_internal(name, None, None, true)
    }

    fn play_internal(
        &mut self,
        name: &str,
        return_to: Option<String>,
        one_shot_priority: Option<i32>,
        restart_if_same: bool,
    ) -> bool {
        let Some(clip) = self.animation.clips.get(name) else {
            return false;
        };
        let is_one_shot = !clip.looping;
        if !restart_if_same && self.playing && self.active_clip == name {
            return true;
        }
        name.clone_into(&mut self.active_clip);
        self.phase = 0;
        self.playing = true;
        self.pending_return_clip = if is_one_shot { return_to } else { None };
        self.active_one_shot_priority = if is_one_shot { one_shot_priority } else { None };
        true
    }

    pub(crate) fn stop(&mut self) {
        self.playing = false;
        self.pending_return_clip = None;
        self.active_one_shot_priority = None;
    }

    pub(crate) fn push_event(&mut self, event: AnimationRuntimeEvent) {
        self.pending_events.push(event);
    }

    #[cfg(test)]
    pub(crate) fn active_clip(&self) -> &str {
        &self.active_clip
    }

    fn advance(&mut self, dt: Duration) {
        if !self.playing {
            return;
        }
        let clip = &self.animation.clips[&self.active_clip];
        let span = clip.frames.len() as u128 * FRAME_UNITS;
        if span == 0 {
            return;
        }
        let next = self.phase + dt.as_nanos() * u128::from(clip.fps);
        if clip.looping {
            self.phase = next % span;
        } else if next >= span {
            if let Some(return_clip) = self.pending_return_clip.take() {
                self.active_one_shot_priority = None;
                self.play(&return_clip);
            } else {
                self.phase = span - FRAME_UNITS;
                self.active_one_shot_priority = None;
            }
        } else {
            self.phase = next;
        }
    }

    pub(crate) fn evaluate_triggers(
        &mut self,
        dt_secs: f32,
        current_pos: Option<Vec2>,
        input: &dyn InputSnapshot,
    ) -> bool {
        if self.animation.triggers.is_empty() {
            self.pending_events.clear();
            return false;
        }

        let moved_by_pos = match (self.last_position, current_pos) {
            (Some(prev), Some(curr)) => prev.distance_squared(curr) > MOVE_EPSILON_SQ,
            _ => false,
        };
        const IDLE_GRACE_SECS: f32 = 0.035;
        if current_pos.is_some() {
            self.last_position = current_pos;
        }
        if moved_by_pos {
            self.idle_grace_secs = IDLE_GRACE_SECS;
        } else if dt_secs > 0.0 {
            self.idle_grace_secs = (self.idle_grace_secs - dt_secs).max(0.0);
        }
        let is_moving = moved_by_pos || self.idle_grace_secs > 0.0;

        let events = std::mem::take(&mut self.pending_events);
        let interacted = input.just_pressed("action") || input.just_pressed("interact");
        let attacked = input.just_pressed("attack")
            || events
                .iter()
                .any(|event| matches!(event, AnimationRuntimeEvent::Attack));

        // Advance timers and pick highest-priority matching trigger.
        let mut best: Option<(usize, i32, bool)> = None;
        for (idx, trigger) in self.animation.triggers.iter().enumerate() {
            let (matched, discrete) = match &trigger.condition {
                AnimationTriggerCondition::OnStart => (
                    events
                        .iter()
                        .any(|event| matches!(event, AnimationRuntimeEvent::Start)),
                    true,
                ),
                AnimationTriggerCondition::OnTimer {
                    interval_secs,
                    repeating,
                } => {
                    let mut fired = false;
                    if dt_secs > 0.0 && (*repeating || !self.timer_fired[idx]) {
                        self.timer_elapsed[idx] += dt_secs;
                        if self.timer_elapsed[idx] >= *interval_secs {
                            fired = true;
                            self.timer_fired[idx] = true;
                            if *repeating {
                                self.timer_elapsed[idx] %= *interval_secs;
                            } else {
                                self.timer_elapsed[idx] = 0.0;
                            }
                        }
                    }
                    (fired, true)
                }
                AnimationTriggerCondition::OnTriggerEnter { other_name } => (
                    events.iter().any(|event| match event {
                        AnimationRuntimeEvent::TriggerEnter(other) => {
                            other_name.as_deref().is_none_or(|name| name == other)
                        }
                        _ => false,
                    }),
                    true,
                ),
                AnimationTriggerCondition::OnCollisionEnter { other_name } => (
                    events.iter().any(|event| match event {
                        AnimationRuntimeEvent::CollisionEnter(other) => {
                            other_name.as_deref().is_none_or(|name| name == other)
                        }
                        _ => false,
                    }),
                    true,
                ),
                AnimationTriggerCondition::OnIdle => (!is_moving, false),
                AnimationTriggerCondition::OnMove => (is_moving, false),
                AnimationTriggerCondition::OnInteract => (interacted, true),
                AnimationTriggerCondition::OnAttack => (attacked, true),
                AnimationTriggerCondition::OnInputAction {
                    action,
                    just_pressed,
                } => {
                    if *just_pressed {
                        (input.just_pressed(action), true)
                    } else {
                        (input.pressed(action), false)
                    }
                }
                AnimationTriggerCondition::OnCustomEvent { name } => (
                    events.iter().any(|event| match event {
                        AnimationRuntimeEvent::CustomEvent(ev) => ev == name,
                        _ => false,
                    }),
                    true,
                ),
            };

            if !matched {
                continue;
            }
            // Don't let a lower-priority continuous trigger interrupt an active one-shot clip.
            if !discrete {
                if let Some(lock_priority) = self.active_one_shot_priority {
                    if trigger.priority < lock_priority {
                        continue;
                    }
                }
            }
            let replace = match best {
                None => true,
                Some((_, best_prio, best_discrete)) => {
                    trigger.priority > best_prio
                        || (trigger.priority == best_prio && discrete && !best_discrete)
                }
            };
            if replace {
                best = Some((idx, trigger.priority, discrete));
            }
        }

        if let Some((idx, prio, discrete)) = best {
            let clip = self.animation.triggers[idx].clip.clone();
            let return_to = self.animation.triggers[idx].return_to_clip.clone();
            return self.play_internal(&clip, return_to, Some(prio), discrete);
        }
        false
    }

    pub(crate) fn frame_rect(&self) -> Option<Rect> {
        let clip = &self.animation.clips[&self.active_clip];
        let frame = *clip.frames.get((self.phase / FRAME_UNITS) as usize)?;
        let rect = self.animation.frames.rect(frame)?;
        let [x, y] = rect.origin;
        let [width, height] = rect.size;
        Some(Rect::new(
            x as f32,
            y as f32,
            (x + width) as f32,
            (y + height) as f32,
        ))
    }
}

pub(crate) fn evaluate_startup_triggers(
    input: Res<GameInput>,
    mut sprites: Query<(
        &mut SpritePlayback,
        &mut Sprite,
        Option<&GlobalTransform>,
        Option<&Transform>,
    )>,
) {
    for (mut playback, mut sprite, global, transform) in &mut sprites {
        let pos = global
            .map(|g| g.translation().truncate())
            .or_else(|| transform.map(|t| t.translation.truncate()));
        if playback.evaluate_triggers(0.0, pos, input.0.as_ref()) {
            let rect = playback.frame_rect();
            if sprite.rect != rect {
                sprite.rect = rect;
            }
        }
    }
}

pub(crate) fn evaluate_animation_triggers(
    time: Res<Time<Fixed>>,
    input: Res<GameInput>,
    mut sprites: Query<(
        &mut SpritePlayback,
        &mut Sprite,
        Option<&GlobalTransform>,
        Option<&Transform>,
    )>,
) {
    let dt = time.delta_secs();
    for (mut playback, mut sprite, global, transform) in &mut sprites {
        let pos = global
            .map(|g| g.translation().truncate())
            .or_else(|| transform.map(|t| t.translation.truncate()));
        if playback.evaluate_triggers(dt, pos, input.0.as_ref()) {
            let rect = playback.frame_rect();
            if sprite.rect != rect {
                sprite.rect = rect;
            }
        }
    }
}

pub(crate) fn advance_animations(
    time: Res<Time<Fixed>>,
    mut sprites: Query<(&mut SpritePlayback, &mut Sprite)>,
) {
    for (mut playback, mut sprite) in &mut sprites {
        playback.advance(time.delta());
        let rect = playback.frame_rect();
        if sprite.rect != rect {
            sprite.rect = rect;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_core::{AnimationTrigger, SpriteClip, SpriteFrames};

    #[derive(Default)]
    struct TestInput {
        pressed: Vec<&'static str>,
        just_pressed: Vec<&'static str>,
    }

    impl InputSnapshot for TestInput {
        fn pressed(&self, action: &str) -> bool {
            self.pressed.contains(&action)
        }

        fn just_pressed(&self, action: &str) -> bool {
            self.just_pressed.contains(&action)
        }

        fn axis(&self, negative: &str, positive: &str) -> f64 {
            f64::from(u8::from(self.pressed(positive)))
                - f64::from(u8::from(self.pressed(negative)))
        }
    }

    fn animation() -> SpriteAnimation {
        SpriteAnimation {
            frames: SpriteFrames::Grid {
                frame_size: [16, 16],
                columns: 2,
                rows: 2,
            },
            clips: [
                (
                    "cycle".into(),
                    SpriteClip {
                        frames: vec![2, 0, 1],
                        fps: 8,
                        looping: true,
                    },
                ),
                (
                    "once".into(),
                    SpriteClip {
                        frames: vec![3, 2],
                        fps: 4,
                        looping: false,
                    },
                ),
            ]
            .into(),
            initial_clip: "cycle".into(),
            triggers: Vec::new(),
        }
    }

    #[test]
    fn advances_in_clip_order_and_wraps_without_losing_fractional_time() {
        let mut playback = SpritePlayback::new(&animation()).unwrap();
        assert_eq!(
            playback.frame_rect(),
            Some(Rect::new(0.0, 16.0, 16.0, 32.0))
        );
        playback.advance(Duration::from_millis(124));
        assert_eq!(
            playback.frame_rect(),
            Some(Rect::new(0.0, 16.0, 16.0, 32.0))
        );
        playback.advance(Duration::from_millis(1));
        assert_eq!(playback.frame_rect(), Some(Rect::new(0.0, 0.0, 16.0, 16.0)));
        playback.advance(Duration::from_millis(700));
        assert_eq!(
            playback.frame_rect(),
            Some(Rect::new(0.0, 16.0, 16.0, 32.0))
        );
        playback.advance(Duration::from_millis(50));
        assert_eq!(playback.frame_rect(), Some(Rect::new(0.0, 0.0, 16.0, 16.0)));
    }

    #[test]
    fn switching_clips_resets_phase_and_one_shot_holds_its_last_frame() {
        let mut playback = SpritePlayback::new(&animation()).unwrap();
        playback.advance(Duration::from_millis(200));
        assert!(playback.play("once"));
        let first = Some(Rect::new(16.0, 16.0, 32.0, 32.0));
        let last = Some(Rect::new(0.0, 16.0, 16.0, 32.0));
        assert_eq!(playback.frame_rect(), first);
        playback.advance(Duration::from_millis(249));
        assert_eq!(playback.frame_rect(), first);
        assert!(!playback.play("missing"));
        playback.advance(Duration::from_millis(1));
        assert_eq!(playback.frame_rect(), last);
        playback.advance(Duration::from_secs(10));
        assert_eq!(playback.frame_rect(), last);
        assert!(playback.play("once"));
        assert_eq!(playback.frame_rect(), first);
    }

    #[test]
    fn moment_and_action_triggers_switch_clips_and_return_after_one_shot() {
        let mut anim = animation();
        anim.clips.insert(
            "move".into(),
            SpriteClip {
                frames: vec![0, 1],
                fps: 8,
                looping: true,
            },
        );
        anim.triggers = vec![
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnIdle,
                clip: "cycle".into(),
                return_to_clip: None,
                priority: 0,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnMove,
                clip: "move".into(),
                return_to_clip: None,
                priority: 2,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnAttack,
                clip: "once".into(),
                return_to_clip: Some("cycle".into()),
                priority: 10,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnTimer {
                    interval_secs: 1.0,
                    repeating: false,
                },
                clip: "once".into(),
                return_to_clip: Some("cycle".into()),
                priority: 5,
            },
            AnimationTrigger {
                condition: AnimationTriggerCondition::OnCustomEvent {
                    name: "emote".into(),
                },
                clip: "once".into(),
                return_to_clip: Some("cycle".into()),
                priority: 8,
            },
        ];

        let mut playback = SpritePlayback::new(&anim).unwrap();
        let idle = TestInput::default();
        playback.evaluate_triggers(0.0, Some(Vec2::ZERO), &idle);
        assert_eq!(playback.active_clip(), "cycle");

        // Moving switches to "move"
        let moving = TestInput {
            pressed: vec!["move_right"],
            just_pressed: vec![],
        };
        playback.evaluate_triggers(0.1, Some(Vec2::new(4.0, 0.0)), &moving);
        assert_eq!(playback.active_clip(), "move");

        // Attack (priority 10) overrides movement and locks until one-shot finishes
        let attack = TestInput {
            pressed: vec!["move_right"],
            just_pressed: vec!["attack"],
        };
        playback.evaluate_triggers(0.1, Some(Vec2::new(8.0, 0.0)), &attack);
        assert_eq!(playback.active_clip(), "once");

        // Lower-priority OnIdle does not interrupt active one-shot clip
        playback.evaluate_triggers(0.1, Some(Vec2::new(8.0, 0.0)), &idle);
        assert_eq!(playback.active_clip(), "once");

        // Advancing past one-shot duration (2 frames at 4 fps = 500ms) returns to "cycle"
        playback.advance(Duration::from_millis(500));
        assert_eq!(playback.active_clip(), "cycle");

        // Custom event triggers "once"
        playback.push_event(AnimationRuntimeEvent::CustomEvent("emote".into()));
        playback.evaluate_triggers(0.1, Some(Vec2::new(8.0, 0.0)), &idle);
        assert_eq!(playback.active_clip(), "once");
        playback.advance(Duration::from_millis(500));
        assert_eq!(playback.active_clip(), "cycle");

        // Timer fires at >= 1.0s accumulated
        playback.evaluate_triggers(0.7, Some(Vec2::new(8.0, 0.0)), &idle);
        assert_eq!(playback.active_clip(), "once");
    }
}
