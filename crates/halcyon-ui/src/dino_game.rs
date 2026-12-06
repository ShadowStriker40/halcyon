//! Playable 60–120Hz Dino & Kurukuru Runner mini-game for the Right Sidebar (and Wave 5 Lock Screen).
//!
//! Renders bundled PNG sprites (`assets/sprites/dino/*.png`) via `SpriteAtlas` with automatic
//! geometric SDF fallback, tracks tabular score + high-score, and signals `"lockGame"` DND hold
//! while actively playing so toast popups never interrupt a run.

use serde::{Deserialize, Serialize};

use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas};
use crate::primitives::UiDrawList;
use crate::sprite_atlas::SpriteAtlas;

/// Selectable runner character skin (bundled in `assets/sprites/dino/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DinoSkin {
    ClassicDino,
    Kurukuru,
}

impl DinoSkin {
    /// Toggles between Classic Dino and Kurukuru.
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::ClassicDino => Self::Kurukuru,
            Self::Kurukuru => Self::ClassicDino,
        }
    }

    /// Short display label for the skin pill.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClassicDino => "Dino",
            Self::Kurukuru => "Kurukuru",
        }
    }
}

/// Active obstacle type scrolling toward the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DinoObstacleKind {
    SmallCactus,
    LargeCactus,
    PterodactylLow,
    PterodactylHigh,
}

/// Single scrolling obstacle instance in logical arena coordinates (`360 x 180` logical space).
#[derive(Debug, Clone, Copy)]
pub struct DinoObstacle {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: DinoObstacleKind,
}

/// Interactive runner state machine.
#[derive(Debug, Clone)]
pub struct DinoGameState {
    pub skin: DinoSkin,
    pub playing: bool,
    pub game_over: bool,
    pub player_y: f32,
    pub player_vy: f32,
    pub ducking: bool,
    pub speed: f32,
    pub distance: f32,
    pub score: u32,
    pub high_score: u32,
    pub anim_clock: f32,
    pub spawn_cooldown: f32,
    pub obstacles: Vec<DinoObstacle>,
    rng_state: u64,
}

const ARENA_W: f32 = 360.0;
const GROUND_Y: f32 = 148.0;
const PLAYER_X: f32 = 36.0;
const STAND_H: f32 = 38.0;
const DUCK_H: f32 = 24.0;
const PLAYER_W: f32 = 32.0;

impl Default for DinoGameState {
    fn default() -> Self {
        Self::new()
    }
}

impl DinoGameState {
    /// Initializes an idle runner ready for Space / Up / Click to begin.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            skin: DinoSkin::ClassicDino,
            playing: false,
            game_over: false,
            player_y: GROUND_Y - STAND_H,
            player_vy: 0.0,
            ducking: false,
            speed: 250.0,
            distance: 0.0,
            score: 0,
            high_score: 0,
            anim_clock: 0.0,
            spawn_cooldown: 1.0,
            obstacles: Vec::new(),
            rng_state: 0x5EED_4A1C_9012_3457,
        }
    }

    /// Returns `true` while an active run is in progress (used to acquire `"lockGame"` DND hold).
    #[must_use]
    pub const fn is_actively_playing(&self) -> bool {
        self.playing && !self.game_over
    }

    /// Resets and immediately starts a new run.
    pub fn restart(&mut self) {
        self.playing = true;
        self.game_over = false;
        self.player_y = GROUND_Y - STAND_H;
        self.player_vy = 0.0;
        self.ducking = false;
        self.speed = 250.0;
        self.distance = 0.0;
        self.score = 0;
        self.spawn_cooldown = 0.85;
        self.obstacles.clear();
    }

    /// Triggers a jump (or starts/restarts the game when idle or after game over).
    pub fn jump(&mut self) {
        if !self.playing || self.game_over {
            self.restart();
            return;
        }
        let h = if self.ducking { DUCK_H } else { STAND_H };
        if self.player_y >= GROUND_Y - h - 1.5 {
            self.player_vy = -660.0;
            self.ducking = false;
        }
    }

    /// Sets ducking posture (also fast-falls if currently airborne).
    pub fn set_duck(&mut self, duck: bool) {
        if !self.is_actively_playing() {
            return;
        }
        self.ducking = duck;
        if duck && self.player_vy < 320.0 {
            self.player_vy = 320.0;
        }
    }

    /// Toggles character skin between Classic Dino and Kurukuru.
    pub fn toggle_skin(&mut self) {
        self.skin = self.skin.toggled();
    }

    fn next_rand(&mut self) -> f32 {
        // Deterministic xorshift64* PRNG (zero external RNG crate required).
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let bits = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        bits as f32 / (1u32 << 24) as f32
    }

    /// Advances physics, obstacle scrolling, and collision detection by `dt_secs`.
    /// Returns `true` when frames need redrawing.
    pub fn tick(&mut self, dt_secs: f32) -> bool {
        if !self.is_actively_playing() {
            return false;
        }
        let dt = dt_secs.clamp(0.001, 0.05);
        self.anim_clock += dt;
        self.speed = (self.speed + dt * 9.5).min(610.0);
        self.distance += self.speed * dt;
        self.score = (self.distance / 18.0) as u32;
        if self.score > self.high_score {
            self.high_score = self.score;
        }

        // Player vertical kinematics
        let cur_h = if self.ducking { DUCK_H } else { STAND_H };
        self.player_vy += 1950.0 * dt;
        self.player_y += self.player_vy * dt;
        if self.player_y >= GROUND_Y - cur_h {
            self.player_y = GROUND_Y - cur_h;
            self.player_vy = 0.0;
        }

        // Scroll & prune obstacles
        for obs in &mut self.obstacles {
            obs.x -= self.speed * dt;
        }
        self.obstacles.retain(|o| o.x + o.w > -20.0);

        // Spawn next obstacle
        self.spawn_cooldown -= dt;
        if self.spawn_cooldown <= 0.0 {
            let r = self.next_rand();
            let kind = if self.score > 140 && r > 0.72 {
                if r > 0.86 {
                    DinoObstacleKind::PterodactylHigh
                } else {
                    DinoObstacleKind::PterodactylLow
                }
            } else if r > 0.45 {
                DinoObstacleKind::LargeCactus
            } else {
                DinoObstacleKind::SmallCactus
            };
            let (w, h, y) = match kind {
                DinoObstacleKind::SmallCactus => (18.0, 28.0, GROUND_Y - 28.0),
                DinoObstacleKind::LargeCactus => (26.0, 40.0, GROUND_Y - 40.0),
                DinoObstacleKind::PterodactylLow => (32.0, 22.0, GROUND_Y - 30.0),
                DinoObstacleKind::PterodactylHigh => (32.0, 22.0, GROUND_Y - 54.0),
            };
            self.obstacles.push(DinoObstacle {
                x: ARENA_W + 16.0,
                y,
                w,
                h,
                kind,
            });
            let min_gap = (0.72 - (self.speed - 250.0) / 1400.0).max(0.45);
            self.spawn_cooldown = min_gap + self.next_rand() * 0.65;
        }

        // Generous forgiving AABB collision check (inset 5px per side)
        let px0 = PLAYER_X + 5.0;
        let py0 = self.player_y + 5.0;
        let px1 = PLAYER_X + PLAYER_W - 5.0;
        let py1 = self.player_y + cur_h - 4.0;

        for obs in &self.obstacles {
            let ox0 = obs.x + 4.0;
            let oy0 = obs.y + 4.0;
            let ox1 = obs.x + obs.w - 4.0;
            let oy1 = obs.y + obs.h - 4.0;
            if px0 < ox1 && px1 > ox0 && py0 < oy1 && py1 > oy0 {
                self.game_over = true;
                self.playing = false;
                break;
            }
        }
        true
    }

    /// Emits GPU draw primitives for the playable runner canvas inside `arena_rect` (`[x, y, w, h]`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        arena_rect: [f32; 4],
        dpi_scale: f32,
    ) {
        let [ax, ay, aw, ah] = arena_rect;
        let scale = dpi_scale.clamp(1.0, 4.0);
        let sx = aw / ARENA_W;
        let sy = ah / 180.0;

        let card = palette.surface_container_low.to_f32_array();
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let error_col = palette.error.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();

        draw.push_rounded_rect(
            ax,
            ay,
            aw,
            ah,
            14.0 * scale,
            [card[0], card[1], card[2], 0.88],
            1.0,
            [outline[0], outline[1], outline[2], 0.45],
            0.0,
        );

        // Ground line
        let gy = ay + GROUND_Y * sy;
        draw.push_rounded_rect(
            ax + 10.0 * scale,
            gy,
            aw - 20.0 * scale,
            1.5 * scale,
            1.0,
            [outline[0], outline[1], outline[2], 0.65],
            0.0,
            [0.0; 4],
            0.0,
        );

        // Score & High Score header (strict JetBrains Mono tabular digits)
        let score_txt = format!("HI {:05}   {:05}", self.high_score, self.score);
        let (sw, _) = atlas.measure_text(FontFace::MonoTabular, &score_txt, 11.5 * scale);
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &score_txt,
            ax + aw - sw - 12.0 * scale,
            ay + 10.0 * scale,
            11.5 * scale,
            fg,
        );

        // Player sprite (PNG via SpriteAtlas, or clean rounded SDF fallback)
        let cur_h = if self.ducking { DUCK_H } else { STAND_H };
        let px = ax + PLAYER_X * sx;
        let py = ay + self.player_y * sy;
        let pw = PLAYER_W * sx;
        let ph = cur_h * sy;

        let step_frame = ((self.anim_clock * 11.0) as u32) % 2;
        let sprite_key = match self.skin {
            DinoSkin::ClassicDino => {
                if self.game_over {
                    "dino:dino_crash"
                } else if !self.playing {
                    "dino:dino_stand"
                } else if self.ducking {
                    if step_frame == 0 {
                        "dino:dino_duck1"
                    } else {
                        "dino:dino_duck2"
                    }
                } else if step_frame == 0 {
                    "dino:dino_run1"
                } else {
                    "dino:dino_run2"
                }
            }
            DinoSkin::Kurukuru => {
                if !self.playing {
                    "dino:kurukuru_stand"
                } else if self.ducking {
                    if step_frame == 0 {
                        "dino:kurukuru_duck1"
                    } else {
                        "dino:kurukuru_duck2"
                    }
                } else if step_frame == 0 {
                    "dino:kurukuru_run1"
                } else {
                    "dino:kurukuru_run2"
                }
            }
        };

        if let Some(uv) = sprites.uv_for(sprite_key) {
            draw.push_sprite_quad(px, py, pw, ph, uv, [1.0, 1.0, 1.0, 1.0]);
        } else {
            let pcol = if self.game_over { error_col } else { primary };
            draw.push_rounded_rect(px, py, pw, ph, 6.0 * scale, pcol, 0.0, [0.0; 4], 0.0);
        }

        // Obstacles
        let flap = ((self.anim_clock * 7.0) as u32) % 2;
        for obs in &self.obstacles {
            let ox = ax + obs.x * sx;
            let oy = ay + obs.y * sy;
            let ow = obs.w * sx;
            let oh = obs.h * sy;
            let okey = match obs.kind {
                DinoObstacleKind::SmallCactus => "dino:cactus_small",
                DinoObstacleKind::LargeCactus => "dino:cactus_large",
                DinoObstacleKind::PterodactylLow | DinoObstacleKind::PterodactylHigh => {
                    if flap == 0 {
                        "dino:bird_1"
                    } else {
                        "dino:bird_2"
                    }
                }
            };
            if let Some(uv) = sprites.uv_for(okey) {
                draw.push_sprite_quad(ox, oy, ow, oh, uv, [1.0, 1.0, 1.0, 1.0]);
            } else {
                draw.push_rounded_rect(ox, oy, ow, oh, 4.0 * scale, secondary, 0.0, [0.0; 4], 0.0);
            }
        }

        // Overlay status banner when idle or crashed
        if !self.is_actively_playing() {
            let msg = if self.game_over {
                "GAME OVER  -  SPACE OR CLICK TO RETRY"
            } else {
                "PRESS SPACE OR CLICK TO RUN"
            };
            let (mw, mh) = atlas.measure_text(FontFace::DisplaySans, msg, 11.5 * scale);
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                msg,
                ax + (aw - mw) * 0.5,
                ay + (ah - mh) * 0.44,
                11.5 * scale,
                if self.game_over { error_col } else { muted },
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn jump_starts_game_and_advances_score_physics() {
        let mut game = DinoGameState::new();
        assert!(!game.is_actively_playing());
        game.jump();
        assert!(game.is_actively_playing());
        for _ in 0..30 {
            game.tick(0.016);
        }
        assert!(game.score > 0);
        game.toggle_skin();
        assert_eq!(game.skin, DinoSkin::Kurukuru);
    }
}
