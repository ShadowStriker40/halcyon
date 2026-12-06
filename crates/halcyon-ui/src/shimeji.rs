//! Shimeji Desktop Cat physics engine (`#![deny(unsafe_code)]`) driven by bundled
//! `assets/sprites/shimeji/shime1.png..shime46.png` packed into `SpriteAtlas`.
//!
//! Supports walking, sitting, napping, dangling, eating, wall-climbing, ceiling crawling,
//! gravity/floor bounce physics, and interactive pointer grab/drag/throw velocity.

use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::sprite_atlas::SpriteAtlas;

/// Discrete behavior state for a single Shimeji desktop cat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShimejiBehavior {
    Idle,
    LookUp,
    Dangle,
    LayDown,
    Sleep,
    Walk,
    ClimbLeftWall,
    ClimbRightWall,
    CrawlCeiling,
    Fall,
    Dragged,
    Eat,
}

impl ShimejiBehavior {
    /// Ordered sprite key suffixes (`shimeN`) matching Caelestia's `ShimejiSprite.qml` + wall/ceiling climb frames.
    #[must_use]
    pub const fn sprite_frames(self) -> &'static [&'static str] {
        match self {
            Self::Idle => &["shimeji:shime1"],
            Self::LookUp => &["shimeji:shime26"],
            Self::Dangle => &[
                "shimeji:shime31",
                "shimeji:shime32",
                "shimeji:shime31",
                "shimeji:shime33",
            ],
            Self::LayDown => &["shimeji:shime21"],
            Self::Sleep => &["shimeji:shime20", "shimeji:shime21"],
            Self::Walk => &[
                "shimeji:shime1",
                "shimeji:shime2",
                "shimeji:shime1",
                "shimeji:shime3",
            ],
            Self::ClimbLeftWall | Self::ClimbRightWall => &[
                "shimeji:shime12",
                "shimeji:shime13",
                "shimeji:shime12",
                "shimeji:shime14",
            ],
            Self::CrawlCeiling => &[
                "shimeji:shime23",
                "shimeji:shime24",
                "shimeji:shime23",
                "shimeji:shime25",
            ],
            Self::Fall => &["shimeji:shime4"],
            Self::Dragged => &[
                "shimeji:shime5",
                "shimeji:shime6",
                "shimeji:shime7",
                "shimeji:shime8",
            ],
            Self::Eat => &[
                "shimeji:shime26",
                "shimeji:shime15",
                "shimeji:shime27",
                "shimeji:shime16",
                "shimeji:shime28",
                "shimeji:shime17",
                "shimeji:shime29",
                "shimeji:shime11",
            ],
        }
    }
}

/// Interactive desktop Shimeji pet state with deterministic xorshift64 AI and gravity physics.
#[derive(Debug, Clone)]
pub struct ShimejiArenaState {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size_px: f32,
    pub facing_right: bool,
    pub on_ground: bool,
    pub dragging: bool,
    pub behavior: ShimejiBehavior,
    pub frame_index: usize,
    walk_target_x: Option<f32>,
    drag_offset: (f32, f32),
    last_drag_pos: (f32, f32),
    drag_vel: (f32, f32),
    anim_timer: f32,
    decision_timer: f32,
    initialized: bool,
    rng_state: u64,
    last_play_area: [f32; 4],
}

impl Default for ShimejiArenaState {
    fn default() -> Self {
        Self::new()
    }
}

impl ShimejiArenaState {
    /// Creates a new Shimeji cat waiting to land inside the monitor play area.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            x: 240.0,
            y: 600.0,
            vx: 0.0,
            vy: 0.0,
            size_px: 104.0,
            facing_right: true,
            on_ground: true,
            dragging: false,
            behavior: ShimejiBehavior::Idle,
            frame_index: 0,
            walk_target_x: None,
            drag_offset: (0.0, 0.0),
            last_drag_pos: (0.0, 0.0),
            drag_vel: (0.0, 0.0),
            anim_timer: 0.0,
            decision_timer: 2.2,
            initialized: false,
            rng_state: 0x51A1_4E71_C0DE_7711,
            last_play_area: [0.0, 0.0, 1920.0, 1080.0],
        }
    }

    fn next_rand_f32(&mut self) -> f32 {
        let mut s = self.rng_state;
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        self.rng_state = s;
        ((s >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Bounding rectangle `[x, y, w, h]` in overlay pixel coordinates.
    #[must_use]
    pub const fn rect(&self) -> [f32; 4] {
        [self.x, self.y, self.size_px, self.size_px]
    }

    /// Returns `true` if `(px, py)` hits the Shimeji cat sprite.
    #[must_use]
    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.size_px && py >= self.y && py <= self.y + self.size_px
    }

    /// Begins dragging the Shimeji cat when the user left-clicks directly on it.
    pub fn handle_pointer_down(&mut self, px: f32, py: f32) -> bool {
        if !self.contains_point(px, py) {
            return false;
        }
        self.dragging = true;
        self.on_ground = false;
        self.behavior = ShimejiBehavior::Dragged;
        self.walk_target_x = None;
        self.frame_index = 0;
        self.drag_offset = (px - self.x, py - self.y);
        self.last_drag_pos = (self.x, self.y);
        self.drag_vel = (0.0, 0.0);
        self.vx = 0.0;
        self.vy = 0.0;
        true
    }

    /// Updates dragged cat coordinates and throw velocity while pointer moves.
    pub fn handle_pointer_move(&mut self, px: f32, py: f32) -> bool {
        if !self.dragging {
            return false;
        }
        let [ax, ay, aw, ah] = self.last_play_area;
        let max_x = (ax + aw - self.size_px).max(ax);
        let max_y = (ay + ah - self.size_px).max(ay);
        let nx = (px - self.drag_offset.0).clamp(ax, max_x);
        let ny = (py - self.drag_offset.1).clamp(ay, max_y);
        self.drag_vel = (nx - self.last_drag_pos.0, ny - self.last_drag_pos.1);
        if self.drag_vel.0.abs() > 0.5 {
            self.facing_right = self.drag_vel.0 > 0.0;
        }
        self.last_drag_pos = (nx, ny);
        self.x = nx;
        self.y = ny;
        true
    }

    /// Releases a dragged cat with momentum so it arcs and bounces off screen edges.
    pub fn handle_pointer_up(&mut self) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = false;
        self.vx = (self.drag_vel.0 * 38.0).clamp(-900.0, 900.0);
        self.vy = (self.drag_vel.1 * 38.0).clamp(-900.0, 900.0);
        self.on_ground = false;
        self.behavior = ShimejiBehavior::Fall;
        self.frame_index = 0;
        true
    }

    /// Advances physics, wall/ceiling climbing, and autonomous idle/walk AI.
    /// Returns `true` when the cat moved or changed animation frame.
    pub fn tick(&mut self, dt_secs: f32, play_area: [f32; 4], dpi_scale: f32) -> bool {
        let dt = dt_secs.clamp(0.001, 0.05);
        self.size_px = (104.0 * dpi_scale.clamp(1.0, 3.0)).round();
        self.last_play_area = play_area;

        let [min_x, min_y, area_w, area_h] = play_area;
        let max_x = (min_x + area_w - self.size_px).max(min_x);
        let floor_y = (min_y + area_h - self.size_px).max(min_y);

        if !self.initialized {
            let margin = 80.0 * dpi_scale;
            let span = (max_x - min_x - margin * 2.0).max(1.0);
            self.x = min_x + margin + self.next_rand_f32() * span;
            self.y = floor_y;
            self.on_ground = true;
            self.behavior = ShimejiBehavior::Idle;
            self.initialized = true;
            return true;
        }

        let prev_x = self.x;
        let prev_y = self.y;
        let prev_frame = self.frame_index;

        self.anim_timer += dt;
        let frame_period = if self.dragging { 0.12 } else { 0.18 };
        if self.anim_timer >= frame_period {
            self.anim_timer -= frame_period;
            self.frame_index = self.frame_index.wrapping_add(1);
        }

        if self.dragging {
            return self.frame_index != prev_frame;
        }

        match self.behavior {
            ShimejiBehavior::ClimbLeftWall | ShimejiBehavior::ClimbRightWall => {
                let climb_speed = 92.0 * dpi_scale;
                self.y -= climb_speed * dt;
                self.x = if self.behavior == ShimejiBehavior::ClimbLeftWall {
                    min_x
                } else {
                    max_x
                };
                if self.y <= min_y {
                    self.y = min_y;
                    self.behavior = ShimejiBehavior::CrawlCeiling;
                    self.facing_right = self.x <= min_x + 4.0;
                    self.frame_index = 0;
                    self.decision_timer = 2.5 + self.next_rand_f32() * 3.0;
                }
            }
            ShimejiBehavior::CrawlCeiling => {
                let crawl_speed = 78.0 * dpi_scale;
                let dir = if self.facing_right { 1.0 } else { -1.0 };
                self.x += dir * crawl_speed * dt;
                self.y = min_y;
                self.decision_timer -= dt;
                if self.x <= min_x || self.x >= max_x || self.decision_timer <= 0.0 {
                    self.x = self.x.clamp(min_x, max_x);
                    self.behavior = ShimejiBehavior::Fall;
                    self.vx = dir * 60.0;
                    self.vy = 20.0;
                    self.on_ground = false;
                    self.frame_index = 0;
                }
            }
            _ => {
                // Standard gravity + floor walk/bounce simulation.
                let gravity = 1750.0 * dpi_scale;
                if !self.on_ground {
                    self.vy += gravity * dt;
                    self.vx *= 0.992_f32.powf(dt * 60.0);
                    self.behavior = ShimejiBehavior::Fall;
                } else if let Some(target_x) = self.walk_target_x {
                    let dx = target_x - self.x;
                    if dx.abs() < 6.0 * dpi_scale {
                        self.walk_target_x = None;
                        self.vx = 0.0;
                        self.pick_idle_pose();
                    } else {
                        let walk_speed = 96.0 * dpi_scale;
                        self.vx = dx.signum() * walk_speed;
                        self.facing_right = self.vx > 0.0;
                        self.behavior = ShimejiBehavior::Walk;
                    }
                } else if self.vx.abs() > 1.0 {
                    self.vx *= 0.80_f32.powf(dt * 60.0);
                    if self.vx.abs() < 5.0 {
                        self.vx = 0.0;
                    }
                }

                self.x += self.vx * dt;
                self.y += self.vy * dt;

                // Horizontal edge collision / spontaneous wall climb.
                if self.x < min_x {
                    self.x = min_x;
                    if !self.on_ground && self.vx.abs() > 120.0 {
                        self.vx = self.vx.abs() * 0.72;
                    } else if self.on_ground && self.next_rand_f32() < 0.35 {
                        self.behavior = ShimejiBehavior::ClimbLeftWall;
                        self.facing_right = false;
                        self.walk_target_x = None;
                        self.vx = 0.0;
                        self.vy = 0.0;
                        self.on_ground = false;
                        self.frame_index = 0;
                    } else {
                        self.vx = self.vx.abs() * 0.75;
                    }
                } else if self.x > max_x {
                    self.x = max_x;
                    if !self.on_ground && self.vx.abs() > 120.0 {
                        self.vx = -self.vx.abs() * 0.72;
                    } else if self.on_ground && self.next_rand_f32() < 0.35 {
                        self.behavior = ShimejiBehavior::ClimbRightWall;
                        self.facing_right = true;
                        self.walk_target_x = None;
                        self.vx = 0.0;
                        self.vy = 0.0;
                        self.on_ground = false;
                        self.frame_index = 0;
                    } else {
                        self.vx = -self.vx.abs() * 0.75;
                    }
                }

                // Ceiling & floor bounce.
                if self.y < min_y {
                    self.y = min_y;
                    self.vy = self.vy.abs() * 0.55;
                } else if self.y >= floor_y {
                    self.y = floor_y;
                    if !self.on_ground && self.vy > 180.0 * dpi_scale {
                        self.vy = -self.vy * 0.48;
                    } else {
                        self.vy = 0.0;
                        if !self.on_ground {
                            self.on_ground = true;
                            self.vx = 0.0;
                            self.pick_idle_pose();
                        }
                    }
                }

                // Autonomous behavior cadence on floor.
                if self.on_ground && self.walk_target_x.is_none() {
                    self.decision_timer -= dt;
                    if self.decision_timer <= 0.0 {
                        self.decision_timer = 2.8 + self.next_rand_f32() * 4.2;
                        let roll = self.next_rand_f32();
                        if roll < 0.42 {
                            let margin = 48.0 * dpi_scale;
                            let span = (max_x - min_x - margin * 2.0).max(1.0);
                            let dest = min_x + margin + self.next_rand_f32() * span;
                            self.walk_target_x = Some(dest);
                            self.behavior = ShimejiBehavior::Walk;
                            self.facing_right = dest > self.x;
                            self.frame_index = 0;
                        } else if roll < 0.58 {
                            self.walk_target_x = Some(if self.next_rand_f32() < 0.5 {
                                min_x
                            } else {
                                max_x
                            });
                            self.behavior = ShimejiBehavior::Walk;
                            self.frame_index = 0;
                        } else if roll < 0.74 {
                            self.behavior = ShimejiBehavior::Dangle;
                            self.frame_index = 0;
                        } else if roll < 0.88 {
                            self.behavior = ShimejiBehavior::Sleep;
                            self.frame_index = 0;
                        } else {
                            self.behavior = ShimejiBehavior::Eat;
                            self.frame_index = 0;
                        }
                    }
                }
            }
        }

        (self.x - prev_x).abs() > 0.05
            || (self.y - prev_y).abs() > 0.05
            || self.frame_index != prev_frame
    }

    fn pick_idle_pose(&mut self) {
        let r = self.next_rand_f32();
        self.behavior = if r < 0.35 {
            ShimejiBehavior::Idle
        } else if r < 0.55 {
            ShimejiBehavior::LookUp
        } else if r < 0.75 {
            ShimejiBehavior::LayDown
        } else {
            ShimejiBehavior::Sleep
        };
        self.frame_index = 0;
    }

    /// Registers a tight `WM_NCHITTEST` hit rect around the cat so clicking it grabs it while
    /// clicking empty desktop still passes straight through to Windows.
    pub fn collect_hit_rect(&self, enabled: bool, out: &mut Vec<HitRect>) {
        if !enabled {
            return;
        }
        let half = self.size_px * 0.45;
        out.push(HitRect {
            center_x: self.x + self.size_px * 0.5,
            center_y: self.y + self.size_px * 0.5,
            half_w: half,
            half_h: half,
            radii: [14.0; 4],
        });
    }

    /// Emits the current Shimeji animation sprite frame from `SpriteAtlas` (with horizontal UV flip).
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        sprites: &SpriteAtlas,
        enabled: bool,
    ) {
        if !enabled {
            return;
        }
        let frames = self.behavior.sprite_frames();
        let key = frames[self.frame_index % frames.len()];
        let Some(uv) = sprites
            .uv_for(key)
            .or_else(|| sprites.uv_for("shimeji:shime1"))
        else {
            return;
        };
        let oriented_uv = if self.facing_right {
            [uv[2], uv[1], uv[0], uv[3]]
        } else {
            uv
        };
        draw.push_sprite_quad(
            self.x,
            self.y,
            self.size_px,
            self.size_px,
            oriented_uv,
            [1.0, 1.0, 1.0, 1.0],
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn shimeji_physics_drags_throws_and_lands_on_floor() {
        let mut pet = ShimejiArenaState::new();
        let area = [0.0, 0.0, 1920.0, 1080.0];
        assert!(pet.tick(0.016, area, 1.0));
        assert!(pet.on_ground);

        let cx = pet.x + 20.0;
        let cy = pet.y + 20.0;
        assert!(pet.handle_pointer_down(cx, cy));
        assert!(pet.dragging);
        assert!(pet.handle_pointer_move(cx + 30.0, 180.0));
        assert!(pet.handle_pointer_up());
        assert!(!pet.dragging);
        assert_eq!(pet.behavior, ShimejiBehavior::Fall);

        for _ in 0..240 {
            pet.tick(0.016, area, 1.0);
        }
        assert!(pet.y <= area[3] - pet.size_px + 1.0);
    }
}
