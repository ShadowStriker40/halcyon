//! Right-Edge Extruding Morphing Sidebar (`Win+N`) & Floating Toast Popups.
//!
//! 4 Tabs:
//! 1. **Notifications** — WinRT `UserNotificationListener` grouped by app, named `DndHoldRegistry`
//!    hold badges (`user`, `gaming`, `lockGame`), dismiss / clear controls, plus top-right toast popups.
//! 2. **AI Assistant** — Ollama / OpenAI / Claude chat + interactive **Consent-Gated Tool-Call Cards**
//!    (`[Approve]` / `[Decline]`) and quick prompt chips.
//! 3. **News** — Live Hacker News front page stories (click to open in browser).
//! 4. **Dino** — Playable Dino / Kurukuru Runner mini-game with automatic `"lockGame"` DND hold.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use halcyon_config::{AiConfig, NotificationsConfig, SidebarConfig};
use halcyon_gpu::{RenderBudget, ShadowQuality};
use halcyon_services::{
    AiChatMessage, AiMessageRole, AiProviderKind, NewsArticleItem, PendingToolConsent,
    ShellNotification,
};
use halcyon_theme::HalcyonPalette;

use crate::dino_game::DinoGameState;
use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;
use crate::sprite_atlas::SpriteAtlas;

/// Active tab inside the Right Morphing Sidebar (`Win+N`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Notifications,
    Ai,
    News,
    Dino,
}

impl SidebarTab {
    /// Tab pill label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Notifications => "Alerts",
            Self::Ai => "AI",
            Self::News => "News",
            Self::Dino => "Dino",
        }
    }

    /// Uniform-stroke geometric vector icon for this tab.
    #[must_use]
    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Notifications => VectorIcon::Bell,
            Self::Ai => VectorIcon::RobotAi,
            Self::News => VectorIcon::NewsFeed,
            Self::Dino => VectorIcon::DinoGame,
        }
    }
}

/// Interactive action emitted by Sidebar clicks or keyboard shortcuts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarAction {
    ToggleUserDnd,
    DismissNotification(u32),
    ClearAllNotifications,
    RequestNotificationAccess,
    AiSendPrompt(String),
    AiApproveTool(u64),
    AiDeclineTool(u64),
    AiClearHistory,
    RefreshNews,
    OpenUrl(String),
    CloseSidebar,
}

/// Read-only runtime data supplied to the Sidebar renderer each frame.
pub struct SidebarDataContext<'a> {
    pub notifications: &'a [ShellNotification],
    pub dnd_quiet: bool,
    pub dnd_holders: &'a [String],
    pub notification_access_allowed: bool,
    pub ai_messages: &'a [AiChatMessage],
    pub ai_pending_tools: &'a [PendingToolConsent],
    pub ai_busy: bool,
    pub ai_config: &'a AiConfig,
    pub news: &'a [NewsArticleItem],
}

#[derive(Debug, Clone)]
struct SidebarClickRegion {
    rect: [f32; 4],
    action: SidebarAction,
}

#[derive(Debug, Clone)]
struct ActiveToastPopup {
    notif: ShellNotification,
    expires_at: Instant,
}

/// Stateful Right-Edge Morphing Sidebar & Floating Toast controller.
pub struct SidebarState {
    pub open: bool,
    pub active_tab: SidebarTab,
    pub ai_input_line: String,
    pub scroll_offset: f32,
    pub open_spring: Spring1D,
    pub drawer_rect: [f32; 4],
    pub dino: DinoGameState,
    tab_hits: Vec<(SidebarTab, [f32; 4])>,
    click_regions: Vec<SidebarClickRegion>,
    dino_arena_rect: [f32; 4],
    dino_skin_btn: [f32; 4],
    active_toast: Option<ActiveToastPopup>,
    toast_rect: [f32; 4],
}

impl Default for SidebarState {
    fn default() -> Self {
        Self::new()
    }
}

impl SidebarState {
    /// Initializes closed Right Sidebar on the Notifications tab.
    #[must_use]
    pub fn new() -> Self {
        Self {
            open: false,
            active_tab: SidebarTab::Notifications,
            ai_input_line: String::new(),
            scroll_offset: 0.0,
            open_spring: Spring1D::new(0.0, 260.0, 26.0),
            drawer_rect: [0.0; 4],
            dino: DinoGameState::new(),
            tab_hits: Vec::new(),
            click_regions: Vec::new(),
            dino_arena_rect: [0.0; 4],
            dino_skin_btn: [0.0; 4],
            active_toast: None,
            toast_rect: [0.0; 4],
        }
    }

    /// Returns whether the sidebar drawer is open.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Returns `true` while sidebar or a floating toast is visible on screen.
    #[must_use]
    pub fn is_rendered(&self) -> bool {
        self.open || self.open_spring.value > 0.02 || self.active_toast.is_some()
    }

    /// Returns `true` when Sidebar needs keyboard capture (AI prompt input or active Dino game).
    #[must_use]
    pub const fn wants_keyboard(&self) -> bool {
        self.open && matches!(self.active_tab, SidebarTab::Ai | SidebarTab::Dino)
    }

    /// Returns `true` when the embedded Dino mini-game is actively running (holds `"lockGame"` DND).
    #[must_use]
    pub const fn holds_game_dnd(&self) -> bool {
        self.open && matches!(self.active_tab, SidebarTab::Dino) && self.dino.is_actively_playing()
    }

    /// Toggles sidebar open/closed.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.open_spring.set_target(1.0);
        }
    }

    /// Opens directly to a specific tab.
    pub fn open_tab(&mut self, tab: SidebarTab) {
        self.active_tab = tab;
        self.open = true;
        self.scroll_offset = 0.0;
        self.open_spring.set_target(1.0);
    }

    /// Smoothly closes the sidebar.
    pub fn close(&mut self) {
        self.open = false;
        self.open_spring.set_target(0.0);
    }

    /// Enqueues a brief top-right floating toast banner (suppressed if `dnd_quiet` or sidebar open).
    pub fn show_toast(
        &mut self,
        notif: ShellNotification,
        dnd_quiet: bool,
        cfg: &NotificationsConfig,
        now: Instant,
    ) {
        if !cfg.enabled || dnd_quiet || self.open {
            return;
        }
        let muted = cfg
            .muted_apps
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&notif.app_name));
        if muted {
            return;
        }
        self.active_toast = Some(ActiveToastPopup {
            notif,
            expires_at: now
                + Duration::from_millis(u64::from(cfg.toast_timeout_ms.clamp(1500, 15000))),
        });
    }

    /// Returns enabled tabs according to `SidebarConfig`.
    #[must_use]
    pub fn visible_tabs(config: &SidebarConfig) -> Vec<SidebarTab> {
        let mut tabs = vec![SidebarTab::Notifications, SidebarTab::Ai];
        if config.enable_news_tab {
            tabs.push(SidebarTab::News);
        }
        if config.enable_dino_game {
            tabs.push(SidebarTab::Dino);
        }
        tabs
    }

    /// Steps spring motion, Dino game physics, and toast expiration.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt_secs: f32,
        now: Instant,
        screen_w: f32,
        screen_h: f32,
        dpi_scale: f32,
        config: &SidebarConfig,
        frame_border_px: f32,
        right_inset: f32,
    ) -> bool {
        let mut anim = self.open_spring.step(dt_secs);
        let scale = dpi_scale.clamp(1.0, 4.0);
        let p = self.open_spring.value.clamp(0.0, 1.0);

        let w = (config.width_px as f32 * scale).clamp(320.0 * scale, screen_w * 0.42);
        let h = (screen_h - frame_border_px * 2.0 * scale - 24.0 * scale).max(360.0);
        let target_x = screen_w - right_inset - w;
        let x = target_x + (1.0 - p) * (w + 24.0 * scale);
        let y = (screen_h - h) * 0.5;
        self.drawer_rect = [x, y, w, h];

        if self.open && self.active_tab == SidebarTab::Dino && self.dino.tick(dt_secs) {
            anim = true;
        }

        if let Some(toast) = &self.active_toast {
            if now >= toast.expires_at || self.open {
                self.active_toast = None;
                self.toast_rect = [0.0; 4];
                anim = true;
            } else {
                let tw = (336.0 * scale).min(screen_w * 0.4);
                let th = 76.0 * scale;
                self.toast_rect = [
                    screen_w - right_inset - tw - 12.0 * scale,
                    frame_border_px * scale + 14.0 * scale,
                    tw,
                    th,
                ];
            }
        } else {
            self.toast_rect = [0.0; 4];
        }

        anim
    }

    /// Handles printable text characters for the AI prompt input box.
    pub fn handle_text_char(&mut self, ch: char) -> bool {
        if !self.open || self.active_tab != SidebarTab::Ai || ch.is_control() {
            return false;
        }
        if self.ai_input_line.len() < 400 {
            self.ai_input_line.push(ch);
            return true;
        }
        false
    }

    /// Handles keyboard presses inside Sidebar (Esc, AI Enter/Backspace, Dino Space/Up/Down/K).
    pub fn handle_key_down(&mut self, vk: u16, pressed: bool) -> Option<SidebarAction> {
        if !self.open {
            return None;
        }
        if self.active_tab == SidebarTab::Dino {
            if vk == 0x28 {
                self.dino.set_duck(pressed);
                return None;
            }
            if !pressed {
                return None;
            }
            match vk {
                0x1B => {
                    self.close();
                    return Some(SidebarAction::CloseSidebar);
                }
                0x20 | 0x26 | 0x57 => {
                    self.dino.jump();
                    return None;
                }
                0x4B => {
                    self.dino.toggle_skin();
                    return None;
                }
                _ => return None,
            }
        }

        if !pressed {
            return None;
        }
        match vk {
            0x1B => {
                self.close();
                Some(SidebarAction::CloseSidebar)
            }
            0x08 if self.active_tab == SidebarTab::Ai => {
                self.ai_input_line.pop();
                None
            }
            0x0D if self.active_tab == SidebarTab::Ai => {
                let prompt = self.ai_input_line.trim().to_string();
                if !prompt.is_empty() {
                    self.ai_input_line.clear();
                    return Some(SidebarAction::AiSendPrompt(prompt));
                }
                None
            }
            _ => None,
        }
    }

    /// Scrolls content inside the open Sidebar.
    pub fn handle_wheel(&mut self, px: f32, py: f32, delta_y: f32) -> bool {
        if !self.open || !rect_contains(self.drawer_rect, px, py) {
            return false;
        }
        self.scroll_offset = (self.scroll_offset - delta_y * 32.0).clamp(0.0, 900.0);
        true
    }

    /// Handles left-clicks on floating toast popups, tabs, notification actions, AI consent cards, and Dino.
    pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<SidebarAction> {
        if let Some(toast) = &self.active_toast {
            if rect_contains(self.toast_rect, px, py) {
                let id = toast.notif.id;
                self.active_toast = None;
                return Some(SidebarAction::DismissNotification(id));
            }
        }
        if !self.open {
            return None;
        }
        if !rect_contains(self.drawer_rect, px, py) {
            self.close();
            return Some(SidebarAction::CloseSidebar);
        }

        for &(tab, rect) in &self.tab_hits {
            if rect_contains(rect, px, py) {
                self.active_tab = tab;
                self.scroll_offset = 0.0;
                return None;
            }
        }

        if self.active_tab == SidebarTab::Dino {
            if rect_contains(self.dino_skin_btn, px, py) {
                self.dino.toggle_skin();
                return None;
            }
            if rect_contains(self.dino_arena_rect, px, py) {
                self.dino.jump();
                return None;
            }
        }

        for reg in &self.click_regions {
            if rect_contains(reg.rect, px, py) {
                let act = reg.action.clone();
                if let SidebarAction::AiSendPrompt(_) = act {
                    let prompt = self.ai_input_line.trim().to_string();
                    if !prompt.is_empty() {
                        self.ai_input_line.clear();
                        return Some(SidebarAction::AiSendPrompt(prompt));
                    }
                    return None;
                }
                return Some(act);
            }
        }
        None
    }

    /// Registers the extruding Right Sidebar & active toast popup into the GPU SDF hit scene.
    pub fn collect_liquid_rect(&self, dpi_scale: f32, out: &mut Vec<HitRect>) {
        let scale = dpi_scale.clamp(1.0, 4.0);
        if self.open || self.open_spring.value > 0.02 {
            let [x, y, w, h] = self.drawer_rect;
            if w > 2.0 && h > 2.0 {
                let r = 20.0 * scale;
                out.push(HitRect {
                    center_x: x + w * 0.5,
                    center_y: y + h * 0.5,
                    half_w: w * 0.5,
                    half_h: h * 0.5,
                    radii: [r, 0.0, r, 0.0],
                });
            }
        }
        if self.active_toast.is_some() && self.toast_rect[2] > 2.0 {
            let [tx, ty, tw, th] = self.toast_rect;
            let r = 16.0 * scale;
            out.push(HitRect {
                center_x: tx + tw * 0.5,
                center_y: ty + th * 0.5,
                half_w: tw * 0.5,
                half_h: th * 0.5,
                radii: [r; 4],
            });
        }
    }

    /// Emits batched GPU primitives for the active Sidebar tab and any floating toast popup.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_draw_primitives(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        sprites: &SpriteAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        config: &SidebarConfig,
        notif_cfg: &NotificationsConfig,
        data: &SidebarDataContext<'_>,
        dpi_scale: f32,
    ) {
        let scale = dpi_scale.clamp(1.0, 4.0);
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let card_bg = palette.surface_container_high.to_f32_array();
        let card_low = palette.surface_container_low.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();
        let error_col = palette.error.to_f32_array();
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 10.0 * scale,
        };

        // Render floating top-right toast notification when sidebar is closed
        if let Some(toast) = &self.active_toast {
            let [tx, ty, tw, th] = self.toast_rect;
            draw.push_rounded_rect(
                tx,
                ty,
                tw,
                th,
                16.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.94],
                1.0,
                [primary[0], primary[1], primary[2], 0.65],
                shadow,
            );
            atlas.push_icon(
                draw,
                VectorIcon::Bell,
                tx + 12.0 * scale,
                ty + 14.0 * scale,
                16.0 * scale,
                primary,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&toast.notif.app_name, 22),
                tx + 34.0 * scale,
                ty + 11.0 * scale,
                10.5 * scale,
                secondary,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&toast.notif.title, 34),
                tx + 34.0 * scale,
                ty + 28.0 * scale,
                12.5 * scale,
                fg,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&toast.notif.body, 38),
                tx + 34.0 * scale,
                ty + 48.0 * scale,
                11.0 * scale,
                muted,
            );
        }

        if !self.open && self.open_spring.value <= 0.02 {
            return;
        }
        let alpha = self.open_spring.value.clamp(0.0, 1.0);
        let [dx, dy, dw, dh] = self.drawer_rect;
        let pad = 16.0 * scale;

        self.tab_hits.clear();
        self.click_regions.clear();

        // Top tab strip
        let tabs = Self::visible_tabs(config);
        let tab_h = 32.0 * scale;
        let tab_gap = 6.0 * scale;
        let tab_w = ((dw - pad * 2.0 - tab_gap * (tabs.len().saturating_sub(1) as f32))
            / tabs.len().max(1) as f32)
            .max(58.0);
        for (idx, tab) in tabs.into_iter().enumerate() {
            let tx = dx + pad + idx as f32 * (tab_w + tab_gap);
            let ty = dy + pad;
            let active = tab == self.active_tab;
            self.tab_hits.push((tab, [tx, ty, tab_w, tab_h]));
            draw.push_rounded_rect(
                tx,
                ty,
                tab_w,
                tab_h,
                10.0 * scale,
                if active {
                    [primary[0], primary[1], primary[2], 0.90 * alpha]
                } else {
                    [card_low[0], card_low[1], card_low[2], 0.72 * alpha]
                },
                1.0,
                [outline[0], outline[1], outline[2], 0.30 * alpha],
                0.0,
            );
            let tcol = if active { on_primary } else { fg };
            let ico_sz = 13.0 * scale;
            atlas.push_icon(
                draw,
                tab.icon(),
                tx + 8.0 * scale,
                ty + (tab_h - ico_sz) * 0.5,
                ico_sz,
                [tcol[0], tcol[1], tcol[2], alpha],
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                tab.label(),
                tx + 25.0 * scale,
                ty + 9.0 * scale,
                11.5 * scale,
                [tcol[0], tcol[1], tcol[2], alpha],
            );
        }

        let content_x = dx + pad;
        let content_y = dy + pad + tab_h + 14.0 * scale;
        let content_w = (dw - pad * 2.0).max(160.0);
        let content_h = (dh - (content_y - dy) - pad).max(160.0);

        match self.active_tab {
            SidebarTab::Notifications => {
                self.emit_notifications_tab(
                    draw,
                    atlas,
                    palette,
                    notif_cfg,
                    data,
                    [content_x, content_y, content_w, content_h],
                    alpha,
                    scale,
                );
            }
            SidebarTab::Ai => {
                self.emit_ai_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [content_x, content_y, content_w, content_h],
                    alpha,
                    scale,
                );
            }
            SidebarTab::News => {
                self.emit_news_tab(
                    draw,
                    atlas,
                    palette,
                    data,
                    [content_x, content_y, content_w, content_h],
                    alpha,
                    scale,
                );
            }
            SidebarTab::Dino => {
                let skin_w = 112.0 * scale;
                let skin_h = 28.0 * scale;
                self.dino_skin_btn = [content_x, content_y, skin_w, skin_h];
                draw.push_rounded_rect(
                    content_x,
                    content_y,
                    skin_w,
                    skin_h,
                    9.0 * scale,
                    [card_bg[0], card_bg[1], card_bg[2], 0.90 * alpha],
                    1.0,
                    [primary[0], primary[1], primary[2], 0.55 * alpha],
                    0.0,
                );
                let slbl = format!("Skin: {}", self.dino.skin.label());
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &slbl,
                    content_x + 10.0 * scale,
                    content_y + 7.0 * scale,
                    11.0 * scale,
                    [fg[0], fg[1], fg[2], alpha],
                );

                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    "Space/Up: Jump  |  Down: Duck  |  K: Skin",
                    content_x,
                    content_y + 38.0 * scale,
                    10.5 * scale,
                    [muted[0], muted[1], muted[2], alpha],
                );

                let arena_y = content_y + 60.0 * scale;
                let arena_h = (content_w * 0.52).clamp(170.0 * scale, 240.0 * scale);
                self.dino_arena_rect = [content_x, arena_y, content_w, arena_h];
                self.dino.emit_draw_primitives(
                    draw,
                    atlas,
                    sprites,
                    palette,
                    self.dino_arena_rect,
                    dpi_scale,
                );

                if self.dino.is_actively_playing() {
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        "DND Hold Active: lockGame (Toasts paused)",
                        content_x,
                        arena_y + arena_h + 12.0 * scale,
                        10.5 * scale,
                        [secondary[0], secondary[1], secondary[2], alpha],
                    );
                }
            }
        }
        let _ = error_col;
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_notifications_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        notif_cfg: &NotificationsConfig,
        data: &SidebarDataContext<'_>,
        area: [f32; 4],
        alpha: f32,
        scale: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let card_bg = palette.surface_container_high.to_f32_array();
        let card_low = palette.surface_container_low.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();

        // Top controls row: DND toggle + Clear All
        let dnd_rect = [ax, ay, 128.0 * scale, 28.0 * scale];
        self.click_regions.push(SidebarClickRegion {
            rect: dnd_rect,
            action: SidebarAction::ToggleUserDnd,
        });
        draw.push_rounded_rect(
            dnd_rect[0],
            dnd_rect[1],
            dnd_rect[2],
            dnd_rect[3],
            9.0 * scale,
            if data.dnd_quiet {
                [primary[0], primary[1], primary[2], 0.90 * alpha]
            } else {
                [card_bg[0], card_bg[1], card_bg[2], 0.85 * alpha]
            },
            1.0,
            [outline[0], outline[1], outline[2], 0.35 * alpha],
            0.0,
        );
        let dnd_txt = if data.dnd_quiet {
            "DND Active"
        } else {
            "DND Off"
        };
        let dnd_col = if data.dnd_quiet { on_primary } else { fg };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            dnd_txt,
            dnd_rect[0] + 12.0 * scale,
            dnd_rect[1] + 7.0 * scale,
            11.0 * scale,
            [dnd_col[0], dnd_col[1], dnd_col[2], alpha],
        );

        let clear_w = 78.0 * scale;
        let clear_rect = [ax + aw - clear_w, ay, clear_w, 28.0 * scale];
        self.click_regions.push(SidebarClickRegion {
            rect: clear_rect,
            action: SidebarAction::ClearAllNotifications,
        });
        draw.push_rounded_rect(
            clear_rect[0],
            clear_rect[1],
            clear_rect[2],
            clear_rect[3],
            9.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.85 * alpha],
            1.0,
            [outline[0], outline[1], outline[2], 0.35 * alpha],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Clear All",
            clear_rect[0] + 12.0 * scale,
            clear_rect[1] + 7.0 * scale,
            11.0 * scale,
            [muted[0], muted[1], muted[2], alpha],
        );

        let mut cursor_y = ay + 38.0 * scale;

        if !data.dnd_holders.is_empty() {
            let holds_lbl = format!("Active DND Holds: {}", data.dnd_holders.join(", "));
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &holds_lbl,
                ax,
                cursor_y,
                10.0 * scale,
                [secondary[0], secondary[1], secondary[2], alpha],
            );
            cursor_y += 18.0 * scale;
        }

        if !data.notification_access_allowed {
            let perm_rect = [ax, cursor_y, aw, 32.0 * scale];
            self.click_regions.push(SidebarClickRegion {
                rect: perm_rect,
                action: SidebarAction::RequestNotificationAccess,
            });
            draw.push_rounded_rect(
                perm_rect[0],
                perm_rect[1],
                perm_rect[2],
                perm_rect[3],
                10.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.85 * alpha],
                1.0,
                [primary[0], primary[1], primary[2], 0.45 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Grant Windows Notification Access",
                perm_rect[0] + 12.0 * scale,
                perm_rect[1] + 9.0 * scale,
                11.0 * scale,
                [primary[0], primary[1], primary[2], alpha],
            );
            cursor_y += 40.0 * scale;
        }

        if data.notifications.is_empty() {
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "All caught up — zero unread alerts",
                ax + 12.0 * scale,
                cursor_y + 24.0 * scale,
                12.0 * scale,
                [muted[0], muted[1], muted[2], alpha],
            );
            return;
        }

        // Group notifications by app when enabled
        let mut grouped: Vec<(String, Vec<&ShellNotification>)> = Vec::new();
        if notif_cfg.group_by_application {
            let mut map: BTreeMap<String, Vec<&ShellNotification>> = BTreeMap::new();
            for n in data.notifications {
                map.entry(n.app_name.clone()).or_default().push(n);
            }
            grouped.extend(map);
        } else {
            grouped.push((String::new(), data.notifications.iter().collect()));
        }

        let max_y = ay + ah - 12.0 * scale;
        for (app, items) in grouped {
            if !app.is_empty() {
                if cursor_y + 18.0 * scale > max_y {
                    break;
                }
                let grp_hdr = format!("{} ({})", truncate(&app, 24), items.len());
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &grp_hdr,
                    ax + 2.0 * scale,
                    cursor_y,
                    10.5 * scale,
                    [secondary[0], secondary[1], secondary[2], alpha],
                );
                cursor_y += 18.0 * scale;
            }
            for notif in items {
                let card_h = 62.0 * scale;
                if cursor_y + card_h > max_y {
                    break;
                }
                draw.push_rounded_rect(
                    ax,
                    cursor_y,
                    aw,
                    card_h,
                    12.0 * scale,
                    [card_bg[0], card_bg[1], card_bg[2], 0.86 * alpha],
                    1.0,
                    [outline[0], outline[1], outline[2], 0.30 * alpha],
                    0.0,
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &truncate(&notif.title, 34),
                    ax + 12.0 * scale,
                    cursor_y + 10.0 * scale,
                    12.0 * scale,
                    [fg[0], fg[1], fg[2], alpha],
                );
                atlas.push_text(
                    draw,
                    FontFace::DisplaySans,
                    &truncate(&notif.body, 40),
                    ax + 12.0 * scale,
                    cursor_y + 30.0 * scale,
                    10.5 * scale,
                    [muted[0], muted[1], muted[2], alpha],
                );

                let close_sz = 20.0 * scale;
                let close_rect = [
                    ax + aw - close_sz - 8.0 * scale,
                    cursor_y + 8.0 * scale,
                    close_sz,
                    close_sz,
                ];
                self.click_regions.push(SidebarClickRegion {
                    rect: close_rect,
                    action: SidebarAction::DismissNotification(notif.id),
                });
                atlas.push_icon(
                    draw,
                    VectorIcon::Close,
                    close_rect[0] + 4.0 * scale,
                    close_rect[1] + 4.0 * scale,
                    12.0 * scale,
                    [muted[0], muted[1], muted[2], alpha],
                );

                cursor_y += card_h + 8.0 * scale;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_ai_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &SidebarDataContext<'_>,
        area: [f32; 4],
        alpha: f32,
        scale: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let card_bg = palette.surface_container_high.to_f32_array();
        let card_low = palette.surface_container_low.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let on_primary = palette.on_primary.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();
        let error_col = palette.error.to_f32_array();

        let provider = AiProviderKind::parse(&data.ai_config.provider);
        let hdr = format!(
            "{}  |  {}",
            provider.label(),
            truncate(&data.ai_config.model, 18)
        );
        atlas.push_text(
            draw,
            FontFace::MonoTabular,
            &hdr,
            ax,
            ay + 4.0 * scale,
            10.5 * scale,
            [secondary[0], secondary[1], secondary[2], alpha],
        );

        let clear_w = 54.0 * scale;
        let clear_rect = [ax + aw - clear_w, ay, clear_w, 22.0 * scale];
        self.click_regions.push(SidebarClickRegion {
            rect: clear_rect,
            action: SidebarAction::AiClearHistory,
        });
        draw.push_rounded_rect(
            clear_rect[0],
            clear_rect[1],
            clear_rect[2],
            clear_rect[3],
            7.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.80 * alpha],
            1.0,
            [outline[0], outline[1], outline[2], 0.30 * alpha],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Reset",
            clear_rect[0] + 10.0 * scale,
            clear_rect[1] + 4.0 * scale,
            10.0 * scale,
            [muted[0], muted[1], muted[2], alpha],
        );

        // Quick prompt suggestion chips
        let chip_y = ay + 28.0 * scale;
        let chips = [
            ("Catppuccin", "Switch my theme to catppuccin-mocha"),
            ("Tiling", "Enable dwindle auto-tiling layout"),
            ("DND", "Enable Do Not Disturb mode"),
        ];
        let chip_w = (aw - 12.0 * scale) / 3.0;
        for (idx, (lbl, prompt)) in chips.iter().enumerate() {
            let cx = ax + idx as f32 * (chip_w + 6.0 * scale);
            let rect = [cx, chip_y, chip_w, 24.0 * scale];
            self.click_regions.push(SidebarClickRegion {
                rect,
                action: SidebarAction::AiSendPrompt((*prompt).to_string()),
            });
            draw.push_rounded_rect(
                cx,
                chip_y,
                chip_w,
                24.0 * scale,
                8.0 * scale,
                [card_low[0], card_low[1], card_low[2], 0.82 * alpha],
                1.0,
                [outline[0], outline[1], outline[2], 0.30 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                lbl,
                cx + 8.0 * scale,
                chip_y + 5.0 * scale,
                10.0 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );
        }

        let input_h = 38.0 * scale;
        let input_y = ay + ah - input_h;
        let mut cursor_y = chip_y + 34.0 * scale;
        let max_chat_y = input_y - 12.0 * scale;

        // Pending Consent-Gated Shell Tool-Call Cards (Decide Archetype — top priority!)
        for consent in data.ai_pending_tools {
            let card_h = 66.0 * scale;
            if cursor_y + card_h > max_chat_y {
                break;
            }
            draw.push_rounded_rect(
                ax,
                cursor_y,
                aw,
                card_h,
                12.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.94 * alpha],
                1.2,
                [primary[0], primary[1], primary[2], 0.78 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&consent.summary, 38),
                ax + 12.0 * scale,
                cursor_y + 10.0 * scale,
                11.5 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );
            let btn_w = (aw - 32.0 * scale) * 0.5;
            let btn_y = cursor_y + 34.0 * scale;
            let app_rect = [ax + 12.0 * scale, btn_y, btn_w, 24.0 * scale];
            let dec_rect = [ax + 20.0 * scale + btn_w, btn_y, btn_w, 24.0 * scale];
            self.click_regions.push(SidebarClickRegion {
                rect: app_rect,
                action: SidebarAction::AiApproveTool(consent.id),
            });
            self.click_regions.push(SidebarClickRegion {
                rect: dec_rect,
                action: SidebarAction::AiDeclineTool(consent.id),
            });
            draw.push_rounded_rect(
                app_rect[0],
                app_rect[1],
                app_rect[2],
                app_rect[3],
                7.0 * scale,
                [primary[0], primary[1], primary[2], 0.90 * alpha],
                0.0,
                [0.0; 4],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Approve",
                app_rect[0] + 18.0 * scale,
                app_rect[1] + 5.0 * scale,
                10.5 * scale,
                [on_primary[0], on_primary[1], on_primary[2], alpha],
            );
            draw.push_rounded_rect(
                dec_rect[0],
                dec_rect[1],
                dec_rect[2],
                dec_rect[3],
                7.0 * scale,
                [error_col[0], error_col[1], error_col[2], 0.25 * alpha],
                1.0,
                [error_col[0], error_col[1], error_col[2], 0.55 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                "Decline",
                dec_rect[0] + 18.0 * scale,
                dec_rect[1] + 5.0 * scale,
                10.5 * scale,
                [error_col[0], error_col[1], error_col[2], alpha],
            );
            cursor_y += card_h + 8.0 * scale;
        }

        // Conversation message bubbles (latest messages)
        let start = data.ai_messages.len().saturating_sub(6);
        for msg in &data.ai_messages[start..] {
            let is_user = msg.role == AiMessageRole::User;
            let bubble_h = 54.0 * scale;
            if cursor_y + bubble_h > max_chat_y {
                break;
            }
            let fill = if is_user {
                [primary[0], primary[1], primary[2], 0.20 * alpha]
            } else {
                [card_low[0], card_low[1], card_low[2], 0.84 * alpha]
            };
            draw.push_rounded_rect(
                ax,
                cursor_y,
                aw,
                bubble_h,
                12.0 * scale,
                fill,
                1.0,
                [outline[0], outline[1], outline[2], 0.28 * alpha],
                0.0,
            );
            let who = if is_user { "You" } else { "Halcyon AI" };
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                who,
                ax + 10.0 * scale,
                cursor_y + 7.0 * scale,
                10.0 * scale,
                if is_user {
                    [primary[0], primary[1], primary[2], alpha]
                } else {
                    [secondary[0], secondary[1], secondary[2], alpha]
                },
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&msg.content.replace('\n', " "), 46),
                ax + 10.0 * scale,
                cursor_y + 24.0 * scale,
                11.0 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );
            cursor_y += bubble_h + 7.0 * scale;
        }

        if data.ai_busy && cursor_y + 20.0 * scale < max_chat_y {
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                "Thinking...",
                ax + 6.0 * scale,
                cursor_y,
                11.0 * scale,
                [primary[0], primary[1], primary[2], alpha],
            );
        }

        // Bottom prompt input bar + Send button
        let send_w = 38.0 * scale;
        let box_w = aw - send_w - 6.0 * scale;
        draw.push_rounded_rect(
            ax,
            input_y,
            box_w,
            input_h,
            12.0 * scale,
            [card_low[0], card_low[1], card_low[2], 0.92 * alpha],
            1.2,
            [primary[0], primary[1], primary[2], 0.65 * alpha],
            0.0,
        );
        let disp = if self.ai_input_line.is_empty() {
            "Ask Halcyon AI... (Enter)"
        } else {
            &self.ai_input_line
        };
        let dcol = if self.ai_input_line.is_empty() {
            muted
        } else {
            fg
        };
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            &truncate(disp, 34),
            ax + 12.0 * scale,
            input_y + 11.0 * scale,
            11.5 * scale,
            [dcol[0], dcol[1], dcol[2], alpha],
        );

        let send_rect = [ax + box_w + 6.0 * scale, input_y, send_w, input_h];
        self.click_regions.push(SidebarClickRegion {
            rect: send_rect,
            action: SidebarAction::AiSendPrompt(String::new()),
        });
        draw.push_rounded_rect(
            send_rect[0],
            send_rect[1],
            send_rect[2],
            send_rect[3],
            12.0 * scale,
            [primary[0], primary[1], primary[2], 0.90 * alpha],
            0.0,
            [0.0; 4],
            0.0,
        );
        atlas.push_icon(
            draw,
            VectorIcon::Send,
            send_rect[0] + 11.0 * scale,
            send_rect[1] + 11.0 * scale,
            16.0 * scale,
            [on_primary[0], on_primary[1], on_primary[2], alpha],
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_news_tab(
        &mut self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        data: &SidebarDataContext<'_>,
        area: [f32; 4],
        alpha: f32,
        scale: f32,
    ) {
        let [ax, ay, aw, ah] = area;
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let card_bg = palette.surface_container_high.to_f32_array();
        let fg = palette.on_surface.to_f32_array();
        let muted = palette.on_surface_variant.to_f32_array();
        let outline = palette.outline_variant.to_f32_array();

        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Hacker News Front Page",
            ax,
            ay + 4.0 * scale,
            12.0 * scale,
            [primary[0], primary[1], primary[2], alpha],
        );
        let ref_rect = [ax + aw - 76.0 * scale, ay, 76.0 * scale, 24.0 * scale];
        self.click_regions.push(SidebarClickRegion {
            rect: ref_rect,
            action: SidebarAction::RefreshNews,
        });
        draw.push_rounded_rect(
            ref_rect[0],
            ref_rect[1],
            ref_rect[2],
            ref_rect[3],
            8.0 * scale,
            [card_bg[0], card_bg[1], card_bg[2], 0.85 * alpha],
            1.0,
            [outline[0], outline[1], outline[2], 0.35 * alpha],
            0.0,
        );
        atlas.push_text(
            draw,
            FontFace::DisplaySans,
            "Refresh",
            ref_rect[0] + 14.0 * scale,
            ref_rect[1] + 5.0 * scale,
            10.5 * scale,
            [fg[0], fg[1], fg[2], alpha],
        );

        let mut cy = ay + 34.0 * scale;
        let max_y = ay + ah - 8.0 * scale;
        for item in data.news {
            let row_h = 56.0 * scale;
            if cy + row_h > max_y {
                break;
            }
            let rect = [ax, cy, aw, row_h];
            self.click_regions.push(SidebarClickRegion {
                rect,
                action: SidebarAction::OpenUrl(item.url.clone()),
            });
            draw.push_rounded_rect(
                ax,
                cy,
                aw,
                row_h,
                11.0 * scale,
                [card_bg[0], card_bg[1], card_bg[2], 0.84 * alpha],
                1.0,
                [outline[0], outline[1], outline[2], 0.30 * alpha],
                0.0,
            );
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                &truncate(&item.title, 40),
                ax + 10.0 * scale,
                cy + 9.0 * scale,
                11.5 * scale,
                [fg[0], fg[1], fg[2], alpha],
            );
            let meta = format!(
                "{}  |  {} pts  |  {} cmts",
                item.domain, item.points, item.comments
            );
            atlas.push_text(
                draw,
                FontFace::MonoTabular,
                &truncate(&meta, 44),
                ax + 10.0 * scale,
                cy + 31.0 * scale,
                10.0 * scale,
                [secondary[0], secondary[1], secondary[2], alpha],
            );
            cy += row_h + 7.0 * scale;
        }
        let _ = muted;
    }
}

fn rect_contains(rect: [f32; 4], px: f32, py: f32) -> bool {
    px >= rect[0] && px <= rect[0] + rect[2] && py >= rect[1] && py <= rect[1] + rect[3]
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}
