use bevy::prelude::*;
use nova_core::SpriteAnimation;
use std::time::Duration;

const FRAME_UNITS: u128 = Duration::from_secs(1).as_nanos();

#[derive(Component)]
pub(crate) struct SpritePlayback {
    animation: SpriteAnimation,
    active_clip: String,
    phase: u128,
    playing: bool,
}

impl SpritePlayback {
    pub(crate) fn new(animation: &SpriteAnimation) -> Option<Self> {
        let mut playback = Self {
            animation: animation.clone(),
            active_clip: String::new(),
            phase: 0,
            playing: false,
        };
        playback.play(&animation.initial_clip).then_some(playback)
    }

    pub(crate) fn play(&mut self, name: &str) -> bool {
        if !self.animation.clips.contains_key(name) {
            return false;
        }
        name.clone_into(&mut self.active_clip);
        self.phase = 0;
        self.playing = true;
        true
    }

    pub(crate) fn stop(&mut self) {
        self.playing = false;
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
        self.phase = if clip.looping {
            next % span
        } else {
            next.min(span - FRAME_UNITS)
        };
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
    use nova_core::{SpriteClip, SpriteFrames};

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
}
