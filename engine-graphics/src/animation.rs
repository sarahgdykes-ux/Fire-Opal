use std::collections::HashMap;
use std::sync::Arc;

use engine_core::{Rect, Vec2};

use crate::sprite::Sprite;
use crate::texture::Texture;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationPlayMode {
    /// Play to the last frame and stop there.
    Once,
    /// Jump back to the first frame after the last.
    Loop,
    /// Play forwards then backwards. The first and last frames are each shown
    /// twice in a row, once per direction.
    PingPong,
}

/// One frame of an [`Animation`]: a texture (or a region of one, for sprite
/// sheets) shown for `duration` seconds.
#[derive(Debug, Clone)]
pub struct AnimationFrame {
    pub texture: Arc<Texture>,
    /// Sub-rectangle of `texture` in texels; `None` shows the whole texture.
    pub region: Option<Rect>,
    /// Seconds this frame is shown. A zero or invalid duration makes the
    /// frame get skipped instantly rather than hanging the animation.
    pub duration: f32,
    /// Shifts the image inside the sprite, in texels (see `Sprite::offset`).
    pub offset: Vec2,
}

impl AnimationFrame {
    pub fn new(texture: impl Into<Arc<Texture>>, duration: f32) -> Self {
        Self {
            texture: texture.into(),
            region: None,
            duration,
            offset: Vec2::ZERO,
        }
    }

    /// A frame showing `region` (in texels) of a shared texture, as produced
    /// by [`SpriteSheet`](crate::SpriteSheet).
    pub fn from_region(texture: Arc<Texture>, region: Rect, duration: f32) -> Self {
        Self {
            texture,
            region: Some(region),
            duration,
            offset: Vec2::ZERO,
        }
    }

    pub fn with_offset(mut self, offset: Vec2) -> Self {
        self.offset = offset;
        self
    }
}

#[derive(Debug, Clone)]
pub struct Animation {
    pub frames: Vec<AnimationFrame>,
    pub play_mode: AnimationPlayMode,
    pub current_frame: usize,
    pub time_accumulated: f32,
    pub is_playing: bool,
    pub is_finished: bool,
    pub direction: i32,
}

fn valid_duration(d: f32) -> bool {
    d.is_finite() && d > 0.0
}

impl Animation {
    pub fn new(frames: Vec<AnimationFrame>, play_mode: AnimationPlayMode) -> Self {
        Self {
            frames,
            play_mode,
            current_frame: 0,
            time_accumulated: 0.0,
            is_playing: true,
            is_finished: false,
            direction: 1,
        }
    }

    /// Advances the animation by `delta` seconds. Non-positive or non-finite
    /// deltas are ignored. Any amount of time is handled in bounded work, so
    /// long hitches and zero-length frames can't stall the game.
    pub fn update(&mut self, delta: f32) {
        if !self.is_playing || self.frames.is_empty() || !delta.is_finite() || delta <= 0.0 {
            return;
        }
        self.time_accumulated += delta;

        // Whole cycles bring a looping animation back to the same state, so
        // drop them up front instead of stepping through every frame.
        let total = self.duration();
        let period = match self.play_mode {
            AnimationPlayMode::Loop => total,
            AnimationPlayMode::PingPong => total * 2.0,
            AnimationPlayMode::Once => 0.0,
        };
        if period > 0.0 && self.time_accumulated > period {
            self.time_accumulated %= period;
        }

        let max_steps = self.frames.len() * 4 + 8;
        for _ in 0..max_steps {
            if !self.is_playing {
                self.time_accumulated = 0.0; // finished: leftover time is meaningless
                return;
            }
            let duration = self.frames[self.current_frame].duration;
            if valid_duration(duration) {
                if self.time_accumulated < duration {
                    return; // stay on this frame
                }
                self.time_accumulated -= duration;
            }
            // else: a zero-length frame, skip it without spending time
            self.advance_frame();
        }

        // Only reachable if every frame has no duration: nothing sensible to wait for.
        self.time_accumulated = 0.0;
    }

    fn advance_frame(&mut self) {
        let next_frame_signed = self.current_frame as i32 + self.direction;

        match self.play_mode {
            AnimationPlayMode::Once => {
                if next_frame_signed < 0 || next_frame_signed as usize >= self.frames.len() {
                    self.current_frame = self.frames.len() - 1;
                    self.is_finished = true;
                    self.is_playing = false;
                } else {
                    self.current_frame = next_frame_signed as usize;
                }
            }
            AnimationPlayMode::Loop => {
                let len = self.frames.len() as i32;
                self.current_frame = (((next_frame_signed % len) + len) % len) as usize;
            }
            AnimationPlayMode::PingPong => {
                if next_frame_signed >= self.frames.len() as i32 {
                    self.direction = -1;
                    self.current_frame = self.frames.len() - 1;
                } else if next_frame_signed < 0 {
                    self.direction = 1;
                    self.current_frame = 0;
                } else {
                    self.current_frame = next_frame_signed as usize;
                }
            }
        }
    }

    pub fn current_frame(&self) -> Option<&AnimationFrame> {
        self.frames.get(self.current_frame)
    }

    pub fn current_texture(&self) -> Option<&Texture> {
        self.current_frame().map(|frame| &*frame.texture)
    }

    pub fn play(&mut self) {
        self.is_playing = true;
        self.is_finished = false;
    }

    pub fn pause(&mut self) {
        self.is_playing = false;
    }

    pub fn stop(&mut self) {
        self.is_playing = false;
        self.current_frame = 0;
        self.time_accumulated = 0.0;
        self.is_finished = false;
        self.direction = 1;
    }

    pub fn reset(&mut self) {
        self.current_frame = 0;
        self.time_accumulated = 0.0;
        self.is_finished = false;
        self.direction = 1;
    }

    pub fn set_frame(&mut self, frame: usize) {
        if frame < self.frames.len() {
            self.current_frame = frame;
            self.time_accumulated = 0.0;
        }
    }

    /// Total length of one pass through the frames, in seconds.
    pub fn duration(&self) -> f32 {
        self.frames
            .iter()
            .map(|f| f.duration)
            .filter(|d| valid_duration(*d))
            .sum()
    }

    /// How far through one pass (0..1) the animation is.
    pub fn progress(&self) -> f32 {
        let total = self.duration();
        if self.frames.is_empty() || total <= 0.0 {
            return 0.0;
        }

        let before: f32 = self.frames[..self.current_frame.min(self.frames.len())]
            .iter()
            .map(|f| f.duration)
            .filter(|d| valid_duration(*d))
            .sum();
        ((before + self.time_accumulated) / total).clamp(0.0, 1.0)
    }
}

/// A set of named animations ("idle", "run", "jump", ...) with one playing at
/// a time. Typical use, once per frame:
///
/// ```ignore
/// animator.play(if on_ground { "run" } else { "jump" });
/// animator.update(dt);
/// animator.apply(&mut sprite);
/// ```
#[derive(Debug, Clone, Default)]
pub struct Animator {
    clips: HashMap<String, Animation>,
    current: Option<String>,
}

impl Animator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a clip under `name` (replacing any clip with that name).
    pub fn add(&mut self, name: impl Into<String>, animation: Animation) -> &mut Self {
        self.clips.insert(name.into(), animation);
        self
    }

    pub fn has(&self, name: &str) -> bool {
        self.clips.contains_key(name)
    }

    /// Switches to the clip `name`, starting it from the beginning. Does
    /// nothing if it is already the current clip, so it is safe to call every
    /// frame (a finished `Once` clip stays finished; use [`restart`](Self::restart)
    /// to replay it). Returns `false` if there is no such clip.
    pub fn play(&mut self, name: &str) -> bool {
        if !self.clips.contains_key(name) {
            return false;
        }
        if self.current.as_deref() != Some(name) {
            self.restart(name);
        }
        true
    }

    /// Switches to `name` and always starts it from the beginning.
    pub fn restart(&mut self, name: &str) -> bool {
        match self.clips.get_mut(name) {
            Some(clip) => {
                clip.reset();
                clip.play();
                self.current = Some(name.to_string());
                true
            }
            None => false,
        }
    }

    pub fn current_name(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn current(&self) -> Option<&Animation> {
        self.clips.get(self.current.as_deref()?)
    }

    pub fn current_frame(&self) -> Option<&AnimationFrame> {
        self.current()?.current_frame()
    }

    /// Whether the current clip is a `Once` clip that has reached its end.
    pub fn is_finished(&self) -> bool {
        self.current().map_or(false, |c| c.is_finished)
    }

    pub fn update(&mut self, delta: f32) {
        if let Some(name) = self.current.as_deref() {
            if let Some(clip) = self.clips.get_mut(name) {
                clip.update(delta);
            }
        }
    }

    /// Makes `sprite` show the current frame. Returns `false` if nothing is playing.
    pub fn apply(&self, sprite: &mut Sprite) -> bool {
        match self.current_frame() {
            Some(frame) => {
                sprite.apply_frame(frame);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(durations: &[f32]) -> Vec<AnimationFrame> {
        let tex = Arc::new(Texture::new(4, 4));
        durations
            .iter()
            .map(|d| AnimationFrame::new(tex.clone(), *d))
            .collect()
    }

    fn anim(durations: &[f32], mode: AnimationPlayMode) -> Animation {
        Animation::new(frames(durations), mode)
    }

    #[test]
    fn test_animation_creation() {
        let texture = Texture::new(32, 32);
        let frame = AnimationFrame::new(texture, 0.1);
        let animation = Animation::new(vec![frame], AnimationPlayMode::Loop);

        assert_eq!(animation.frames.len(), 1);
        assert!(animation.is_playing);
    }

    #[test]
    fn test_animation_update() {
        let texture = Texture::new(32, 32);
        let frame = AnimationFrame::new(texture, 0.1);
        let mut animation = Animation::new(vec![frame], AnimationPlayMode::Loop);

        animation.update(0.05);
        assert_eq!(animation.time_accumulated, 0.05);
    }

    #[test]
    fn test_animation_play_pause() {
        let texture = Texture::new(32, 32);
        let frame = AnimationFrame::new(texture, 0.1);
        let mut animation = Animation::new(vec![frame], AnimationPlayMode::Loop);

        animation.pause();
        assert!(!animation.is_playing);

        animation.play();
        assert!(animation.is_playing);
    }

    #[test]
    fn test_animation_reset() {
        let texture = Texture::new(32, 32);
        let frame = AnimationFrame::new(texture, 0.1);
        let mut animation = Animation::new(vec![frame], AnimationPlayMode::Loop);

        animation.update(0.15);
        animation.reset();

        assert_eq!(animation.current_frame, 0);
        assert_eq!(animation.time_accumulated, 0.0);
    }

    #[test]
    fn test_frames_use_their_own_durations() {
        // 0.25, 0.5 and 1.0 are exact in binary, so the arithmetic is exact too.
        let mut a = anim(&[0.25, 0.5, 1.0], AnimationPlayMode::Loop);
        a.update(0.3);
        assert_eq!(a.current_frame, 1);
        assert!((a.time_accumulated - 0.05).abs() < 1e-5);
        a.update(0.5);
        assert_eq!(a.current_frame, 2);
        a.update(1.0);
        assert_eq!(a.current_frame, 0);

        // a big step crossing several frames of different lengths lands correctly
        let mut b = anim(&[0.25, 0.5, 1.0], AnimationPlayMode::Loop);
        b.update(0.75); // 0.25 + 0.5 -> start of frame 2
        assert_eq!((b.current_frame, b.time_accumulated), (2, 0.0));
    }

    #[test]
    fn test_zero_and_invalid_durations_do_not_hang() {
        for durations in [
            vec![0.0, 0.0],
            vec![0.0],
            vec![f32::NAN, f32::INFINITY, -1.0],
            vec![0.0, 0.5, 0.0],
        ] {
            for mode in [AnimationPlayMode::Loop, AnimationPlayMode::PingPong, AnimationPlayMode::Once] {
                let mut a = anim(&durations, mode);
                a.update(1.0);
                a.update(1000.0);
                assert!(a.current_frame < a.frames.len());
            }
        }
        // zero-length frames are skipped over to the first real one
        let mut a = anim(&[0.0, 0.5, 0.0], AnimationPlayMode::Loop);
        a.update(0.25);
        assert_eq!(a.current_frame, 1);
    }

    #[test]
    fn test_huge_deltas_are_cheap_and_keep_the_phase() {
        let mut a = anim(&[0.25, 0.25, 0.25, 0.25], AnimationPlayMode::Loop);
        a.update(1.0e9 + 0.5); // an exact multiple of the 1s cycle, plus half a second
        assert!(a.current_frame < 4);

        let mut once = anim(&[0.1, 0.1], AnimationPlayMode::Once);
        once.update(1.0e9);
        assert!(once.is_finished && once.current_frame == 1);
    }

    #[test]
    fn test_bad_deltas_are_ignored() {
        let mut a = anim(&[0.5, 0.5], AnimationPlayMode::Loop);
        for d in [-1.0, 0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            a.update(d);
        }
        assert_eq!((a.current_frame, a.time_accumulated), (0, 0.0));
    }

    #[test]
    fn test_once_stops_on_the_last_frame() {
        let mut a = anim(&[1.0, 1.0, 1.0], AnimationPlayMode::Once);
        a.update(2.5);
        assert_eq!(a.current_frame, 2);
        assert!(!a.is_finished);
        a.update(10.0);
        assert!(a.is_finished && !a.is_playing);
        assert_eq!(a.current_frame, 2);
        a.update(10.0); // does nothing once finished
        assert_eq!(a.current_frame, 2);
        a.play();
        a.reset();
        assert_eq!((a.current_frame, a.is_finished), (0, false));
    }

    #[test]
    fn test_ping_pong_order() {
        let mut a = anim(&[1.0, 1.0, 1.0], AnimationPlayMode::PingPong);
        let mut seen = vec![a.current_frame];
        for _ in 0..7 {
            a.update(1.0);
            seen.push(a.current_frame);
        }
        // the end frames are held for two steps (once per direction)
        assert_eq!(seen, vec![0, 1, 2, 2, 1, 0, 0, 1]);
    }

    #[test]
    fn test_progress_with_uneven_durations() {
        let mut a = anim(&[1.0, 3.0], AnimationPlayMode::Loop);
        assert_eq!(a.progress(), 0.0);
        a.update(1.0);
        assert_eq!(a.current_frame, 1);
        assert!((a.progress() - 0.25).abs() < 1e-6);
        a.update(1.5);
        assert!((a.progress() - 0.625).abs() < 1e-6);
        assert_eq!(anim(&[], AnimationPlayMode::Loop).progress(), 0.0);
        assert_eq!(anim(&[0.0], AnimationPlayMode::Loop).progress(), 0.0);
    }

    #[test]
    fn test_empty_animation_is_harmless() {
        let mut a = anim(&[], AnimationPlayMode::Loop);
        a.update(1.0);
        assert!(a.current_frame().is_none() && a.current_texture().is_none());
        assert_eq!(a.duration(), 0.0);
    }

    // ---- Animator ----

    fn animator() -> Animator {
        let tex = Arc::new(Texture::new(32, 16));
        let frame = |x: f32| {
            AnimationFrame::from_region(
                tex.clone(),
                Rect::from_min_size(Vec2::new(x, 0.0), Vec2::new(16.0, 16.0)),
                1.0,
            )
        };
        let mut animator = Animator::new();
        animator
            .add("idle", Animation::new(vec![frame(0.0), frame(16.0)], AnimationPlayMode::Loop))
            .add("hit", Animation::new(vec![frame(0.0), frame(16.0)], AnimationPlayMode::Once));
        animator
    }

    #[test]
    fn test_animator_play_switches_and_does_not_restart() {
        let mut a = animator();
        assert!(a.current_name().is_none() && a.current_frame().is_none());
        assert!(!a.play("nope"));
        assert!(a.play("idle"));
        a.update(1.0);
        assert_eq!(a.current().unwrap().current_frame, 1);

        // calling play every frame must not rewind the clip
        assert!(a.play("idle"));
        assert_eq!(a.current().unwrap().current_frame, 1);

        // switching away and back starts from the beginning
        a.play("hit");
        a.play("idle");
        assert_eq!(a.current().unwrap().current_frame, 0);
        assert!(a.has("hit") && !a.has("nope"));
    }

    #[test]
    fn test_animator_once_clips_finish_and_can_restart() {
        let mut a = animator();
        a.play("hit");
        a.update(5.0);
        assert!(a.is_finished());
        a.play("hit"); // same clip: stays finished
        assert!(a.is_finished());
        assert!(a.restart("hit"));
        assert!(!a.is_finished());
        assert!(!a.restart("nope"));
    }

    #[test]
    fn test_animator_applies_the_frame_to_a_sprite() {
        let mut a = animator();
        let mut sprite = Sprite::new(Texture::new(1, 1));
        assert!(!a.apply(&mut sprite), "nothing is playing yet");

        a.play("idle");
        assert!(a.apply(&mut sprite));
        assert_eq!(sprite.source_pixels(), Some((0, 0, 16, 16)));
        a.update(1.0);
        a.apply(&mut sprite);
        assert_eq!(sprite.source_pixels(), Some((16, 0, 16, 16)));
    }

    #[test]
    fn test_animator_update_without_a_clip_is_a_no_op() {
        let mut a = Animator::new();
        a.update(1.0);
        assert!(!a.is_finished());
    }
}
