//! 4-Edge Liquid Bar (`Left`, `Right`, `Top`, `Bottom`), complete 30-widget built-in catalog,
//! expandable `statusIcon:*` items, unified right tray + `TrayOverflow`, hover/click popouts,
//! and Live Drag-and-Drop placement engine.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use halcyon_config::{BarConfig, ScreenEdge, WindowLayoutMode};
use halcyon_gpu::{EffectiveRenderMode, PowerSource, RenderBudget, ShadowQuality};
use halcyon_services::{MediaSessionSnapshot, TelemetrySnapshot};
use halcyon_theme::HalcyonPalette;

use crate::glyph_atlas::{FontFace, GlyphAtlas, VectorIcon};
use crate::hit_test::HitRect;
use crate::primitives::UiDrawList;
use crate::spring::Spring1D;

/// Zone placement for any Bar widget, individual status icon, or tray app icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarZone {
    Left,
    Center,
    Right,
    TrayOverflow,
    Off,
}

impl BarZone {
    /// Parses CLI / config zone names cleanly.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" | "start" => Some(Self::Left),
            "center" | "middle" => Some(Self::Center),
            "right" | "end" => Some(Self::Right),
            "tray" | "overflow" | "tray-overflow" => Some(Self::TrayOverflow),
            "off" | "hidden" => Some(Self::Off),
            _ => None,
        }
    }
}

/// Individual draggable status icons expanded from the `statusIcons` anchor group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusIconKind {
    Network,
    Ethernet,
    Audio,
    Microphone,
    Bluetooth,
    Battery,
    PeripheralBattery,
    NightLight,
    LockStatus,
    Privacy,
    KbLayout,
    Notifications,
}

impl StatusIconKind {
    /// All 12 built-in status icon identifiers.
    pub const ALL: &'static [Self] = &[
        Self::Network,
        Self::Ethernet,
        Self::Audio,
        Self::Microphone,
        Self::Bluetooth,
        Self::Battery,
        Self::PeripheralBattery,
        Self::NightLight,
        Self::LockStatus,
        Self::Privacy,
        Self::KbLayout,
        Self::Notifications,
    ];

    /// Canonical `statusIcon:<slug>` ID matching Caelestia v2 placement rows.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Ethernet => "ethernet",
            Self::Audio => "audio",
            Self::Microphone => "microphone",
            Self::Bluetooth => "bluetooth",
            Self::Battery => "battery",
            Self::PeripheralBattery => "peripheralBattery",
            Self::NightLight => "nightlight",
            Self::LockStatus => "lockStatus",
            Self::Privacy => "privacy",
            Self::KbLayout => "kbLayout",
            Self::Notifications => "notifications",
        }
    }

    /// Parses a `statusIcon:<slug>` prefixed string.
    #[must_use]
    pub fn from_prefixed(id: &str) -> Option<Self> {
        let rest = id.strip_prefix("statusIcon:")?;
        Self::ALL.iter().copied().find(|k| k.slug() == rest)
    }

    /// Vector icon paired with this status item.
    #[must_use]
    pub const fn icon(self) -> VectorIcon {
        match self {
            Self::Network => VectorIcon::Wifi,
            Self::Ethernet => VectorIcon::Ethernet,
            Self::Audio => VectorIcon::VolumeHigh,
            Self::Microphone => VectorIcon::Microphone,
            Self::Bluetooth => VectorIcon::Bluetooth,
            Self::Battery => VectorIcon::Battery,
            Self::PeripheralBattery => VectorIcon::PeripheralGamepad,
            Self::NightLight => VectorIcon::NightLight,
            Self::LockStatus => VectorIcon::Lock,
            Self::Privacy => VectorIcon::PrivacyShield,
            Self::KbLayout => VectorIcon::Shortcuts,
            Self::Notifications => VectorIcon::Bell,
        }
    }
}

/// Complete catalog of all 30 built-in Halcyon Bar widgets (26 Caelestia v2 + 4 Windows 11/Halcyon).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BarWidgetKind {
    Logo,
    Workspaces,
    AppMenu,
    LayoutToggle,
    Greeter,
    Dock,
    Tray,
    UpdateIndicator,
    Github,
    Media,
    Clock,
    StatusIcons,
    KbLayoutIndicator,
    NotificationsIndicator,
    PerfCpu,
    PerfMemory,
    PerfStorage,
    PerfNetwork,
    PerfGpu,
    PerfBattery,
    PeripheralBattery,
    GpuModePill,
    Performance,
    Weather,
    Notes,
    Shortcuts,
    ScreenCapture,
    KeepAwake,
    Power,
    ShowDesktop,
    StatusIconItem(StatusIconKind),
    TrayAppItem(String),
    PluginWidget(String),
}

impl BarWidgetKind {
    /// Canonical ordered list of all 30 built-in Bar widget IDs (plugins cannot shadow these).
    pub const BUILTIN_IDS: &'static [&'static str] = &[
        "logo",
        "workspaces",
        "appmenu",
        "layoutToggle",
        "greeter",
        "dock",
        "tray",
        "updateIndicator",
        "github",
        "media",
        "clock",
        "statusIcons",
        "kbLayoutIndicator",
        "notificationsIndicator",
        "perfCpu",
        "perfMemory",
        "perfStorage",
        "perfNetwork",
        "perfGpu",
        "perfBattery",
        "peripheralBattery",
        "gpuModePill",
        "performance",
        "weather",
        "notes",
        "shortcuts",
        "screencapture",
        "keepawake",
        "power",
        "showDesktop",
    ];

    /// Parses a widget ID string into its typed `BarWidgetKind`.
    #[must_use]
    pub fn from_id(id: &str) -> Self {
        if let Some(status) = StatusIconKind::from_prefixed(id) {
            return Self::StatusIconItem(status);
        }
        if let Some(tray_key) = id.strip_prefix("trayItem:") {
            return Self::TrayAppItem(tray_key.to_string());
        }
        match id {
            "logo" => Self::Logo,
            "workspaces" => Self::Workspaces,
            "appmenu" => Self::AppMenu,
            "layoutToggle" => Self::LayoutToggle,
            "greeter" => Self::Greeter,
            "dock" => Self::Dock,
            "tray" => Self::Tray,
            "updateIndicator" => Self::UpdateIndicator,
            "github" => Self::Github,
            "media" => Self::Media,
            "clock" => Self::Clock,
            "statusIcons" => Self::StatusIcons,
            "kbLayoutIndicator" => Self::KbLayoutIndicator,
            "notificationsIndicator" => Self::NotificationsIndicator,
            "perfCpu" => Self::PerfCpu,
            "perfMemory" => Self::PerfMemory,
            "perfStorage" => Self::PerfStorage,
            "perfNetwork" => Self::PerfNetwork,
            "perfGpu" => Self::PerfGpu,
            "perfBattery" => Self::PerfBattery,
            "peripheralBattery" => Self::PeripheralBattery,
            "gpuModePill" => Self::GpuModePill,
            "performance" => Self::Performance,
            "weather" => Self::Weather,
            "notes" => Self::Notes,
            "shortcuts" => Self::Shortcuts,
            "screencapture" => Self::ScreenCapture,
            "keepawake" => Self::KeepAwake,
            "power" => Self::Power,
            "showDesktop" => Self::ShowDesktop,
            other => Self::PluginWidget(other.to_string()),
        }
    }

    /// Returns the default Bar zone for a built-in widget.
    #[must_use]
    pub fn default_zone(&self) -> BarZone {
        match self {
            Self::Logo | Self::Workspaces | Self::AppMenu | Self::LayoutToggle | Self::Greeter => {
                BarZone::Left
            }
            Self::Dock | Self::Clock | Self::Media => BarZone::Center,
            _ => BarZone::Right,
        }
    }

    /// Returns `true` for widgets that open an informational popout smoothly on hover
    /// (as opposed to click-only popouts like `clock` calendar or `power`).
    #[must_use]
    pub fn opens_popout_on_hover(&self) -> bool {
        matches!(
            self,
            Self::Greeter | Self::Media | Self::Weather | Self::Github
        )
    }

    /// Returns `true` when the widget can be dragged individually into `TrayOverflow`.
    #[must_use]
    pub fn is_individually_draggable(&self) -> bool {
        !matches!(self, Self::ShowDesktop)
    }
}

/// Live system data snapshot rendered into the Bar's 30 widgets.
#[derive(Debug, Clone)]
pub struct BarTelemetryContext {
    pub active_workspace: u8,
    pub workspace_count: u8,
    pub occupied_workspaces: u16,
    pub layout_mode: WindowLayoutMode,
    pub focused_app_title: String,
    pub user_greeting: String,
    pub clock_primary: String,
    pub clock_secondary: String,
    pub kb_layout: String,
    pub caps_lock: bool,
    pub num_lock: bool,
    pub unread_notifications: u32,
    pub dnd_active: bool,
    pub keep_awake_active: bool,
    pub update_available: bool,
    pub github_notifications: u32,
    pub weather_temp_label: String,
    pub notes_count: u32,
    pub peripheral_battery_percent: Option<u8>,
    pub power_source: PowerSource,
    pub effective_gpu_mode: EffectiveRenderMode,
    pub telemetry: TelemetrySnapshot,
    pub media: Option<MediaSessionSnapshot>,
}

impl Default for BarTelemetryContext {
    fn default() -> Self {
        Self {
            active_workspace: 1,
            workspace_count: 9,
            occupied_workspaces: 0b0000_0001,
            layout_mode: WindowLayoutMode::Floating,
            focused_app_title: "Desktop".to_string(),
            user_greeting: "Halcyon".to_string(),
            clock_primary: "12:00".to_string(),
            clock_secondary: "Thu".to_string(),
            kb_layout: "EN".to_string(),
            caps_lock: false,
            num_lock: true,
            unread_notifications: 0,
            dnd_active: false,
            keep_awake_active: false,
            update_available: false,
            github_notifications: 0,
            weather_temp_label: "24C".to_string(),
            notes_count: 0,
            peripheral_battery_percent: None,
            power_source: PowerSource::Ac,
            effective_gpu_mode: EffectiveRenderMode::AutoHybrid,
            telemetry: TelemetrySnapshot::default(),
            media: None,
        }
    }
}

/// Power menu action emitted when clicking the `power` widget/popout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    Shutdown,
    PanicRestore,
}

/// High-level action dispatched by Bar pointer/wheel interactions.
#[derive(Debug, Clone, PartialEq)]
pub enum BarAction {
    ToggleLauncher,
    SwitchWorkspace(u8),
    CycleWindowLayout,
    CycleGpuMode,
    ToggleKeepAwake,
    ToggleSidebar,
    TriggerScreenCapture,
    MinimizeAllDesktop,
    OpenPopout(String),
    OpenStudio,
    ConfigMutated(BarConfig),
    RequestPowerAction(PowerAction),
}

/// Laid-out screen rectangle for a single rendered Bar widget.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutWidget {
    pub id: String,
    pub kind: BarWidgetKind,
    pub zone: BarZone,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LaidOutWidget {
    /// Returns `true` when `(px, py)` lies inside this widget's hit target.
    #[must_use]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    /// Center coordinate along the primary bar axis (`x` if horizontal, `y` if vertical).
    #[must_use]
    pub fn primary_center(&self, horizontal: bool) -> f32 {
        if horizontal {
            self.x + self.w * 0.5
        } else {
            self.y + self.h * 0.5
        }
    }
}

/// Complete laid-out geometry for the 4-edge Bar and any active popout panel.
#[derive(Debug, Clone, Default)]
pub struct BarLayoutGeometry {
    pub bar_rect: [f32; 4],
    pub horizontal: bool,
    pub widgets: Vec<LaidOutWidget>,
    pub popout_rect: Option<[f32; 4]>,
}

/// Active live drag-and-drop editing session on the Bar.
#[derive(Debug, Clone, PartialEq)]
pub struct BarDragSession {
    pub widget_id: String,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub target_zone: BarZone,
    pub insert_before_id: Option<String>,
    pub indicator_rect: [f32; 4],
}

/// Hover/click popout state with Caelestia v2's `400ms` tray close grace period.
#[derive(Debug, Clone)]
pub struct BarPopoutState {
    pub active_name: Option<String>,
    pub stays_open: bool,
    pub anchor_center: f32,
    pub close_deadline: Option<Instant>,
    pub open_spring: Spring1D,
}

impl Default for BarPopoutState {
    fn default() -> Self {
        Self {
            active_name: None,
            stays_open: false,
            anchor_center: 0.0,
            close_deadline: None,
            open_spring: Spring1D::new(0.0, 380.0, 32.0),
        }
    }
}

/// Stateful 4-Edge Bar controller owning layout, springs, hover/click popouts, and live DnD editing.
#[derive(Debug, Clone)]
pub struct BarState {
    pub edit_mode: bool,
    pub hovered_widget_id: Option<String>,
    pub overflow_widgets: Vec<String>,
    pub active_ws_spring: Spring1D,
    pub popout: BarPopoutState,
    pub drag: Option<BarDragSession>,
    pub layout: BarLayoutGeometry,
}

impl Default for BarState {
    fn default() -> Self {
        Self::new()
    }
}

impl BarState {
    /// Creates a new Bar controller initialized to workspace 1.
    #[must_use]
    pub fn new() -> Self {
        Self {
            edit_mode: false,
            hovered_widget_id: None,
            overflow_widgets: Vec::new(),
            active_ws_spring: Spring1D::new(1.0, 420.0, 34.0),
            popout: BarPopoutState::default(),
            drag: None,
            layout: BarLayoutGeometry::default(),
        }
    }

    /// Advances all Bar springs and popout timers; returns `true` while any animation is active.
    pub fn tick(&mut self, dt_secs: f32, now: Instant, target_ws: u8) -> bool {
        self.active_ws_spring
            .set_target(f32::from(target_ws.max(1)));
        let ws_moving = self.active_ws_spring.step(dt_secs);

        if self
            .popout
            .close_deadline
            .is_some_and(|deadline| now >= deadline && !self.popout.stays_open)
        {
            self.popout.active_name = None;
            self.popout.close_deadline = None;
            self.popout.open_spring.set_target(0.0);
        }
        let popout_moving = self.popout.open_spring.step(dt_secs);
        ws_moving || popout_moving
    }

    /// Computes collision-free 3-zone Bar geometry (`Left`, clamped `Center`, `Right` + `ShowDesktop`).
    pub fn recompute_layout(
        &mut self,
        screen_w: f32,
        screen_h: f32,
        config: &BarConfig,
        islands_mode: bool,
        dpi_scale: f32,
        ctx: &BarTelemetryContext,
    ) {
        self.layout.widgets.clear();
        self.layout.popout_rect = None;
        if !config.enabled {
            self.layout.bar_rect = [0.0; 4];
            return;
        }

        let scale = dpi_scale.clamp(1.0, 4.0);
        let thickness = (config.thickness_px * scale).round();
        let island_margin = if islands_mode {
            (8.0 * scale).round()
        } else {
            0.0
        };
        let horizontal = matches!(config.edge, ScreenEdge::Top | ScreenEdge::Bottom);
        self.layout.horizontal = horizontal;

        let bar_rect = match config.edge {
            ScreenEdge::Left => [
                island_margin,
                island_margin,
                thickness,
                (screen_h - island_margin * 2.0).max(64.0),
            ],
            ScreenEdge::Right => [
                screen_w - thickness - island_margin,
                island_margin,
                thickness,
                (screen_h - island_margin * 2.0).max(64.0),
            ],
            ScreenEdge::Top => [
                island_margin,
                island_margin,
                (screen_w - island_margin * 2.0).max(64.0),
                thickness,
            ],
            ScreenEdge::Bottom => [
                island_margin,
                screen_h - thickness - island_margin,
                (screen_w - island_margin * 2.0).max(64.0),
                thickness,
            ],
        };
        self.layout.bar_rect = bar_rect;

        let pad = (10.0 * scale).round();
        let gap = (6.0 * scale).round();
        let show_desktop_span = (10.0 * scale).round();
        let primary_origin = if horizontal { bar_rect[0] } else { bar_rect[1] };
        let primary_len = if horizontal { bar_rect[2] } else { bar_rect[3] };
        let cross_origin = if horizontal { bar_rect[1] } else { bar_rect[0] };
        let cross_len = thickness;

        let left_ids = expand_zone_widgets(&config.left_widgets, ctx);
        let center_ids = expand_zone_widgets(&config.center_widgets, ctx);
        let right_ids = expand_zone_widgets(&config.right_widgets, ctx);

        let measure_list = |ids: &[String]| -> Vec<(String, BarWidgetKind, f32)> {
            ids.iter()
                .map(|id| {
                    let kind = BarWidgetKind::from_id(id);
                    let span = estimate_widget_span(&kind, horizontal, cross_len, scale, ctx);
                    (id.clone(), kind, span)
                })
                .collect()
        };

        let left_items = measure_list(&left_ids);
        let center_items = measure_list(&center_ids);
        let right_items = measure_list(&right_ids);

        let total_span = |items: &[(String, BarWidgetKind, f32)]| -> f32 {
            if items.is_empty() {
                0.0
            } else {
                items.iter().map(|(_, _, s)| *s).sum::<f32>()
                    + gap * (items.len().saturating_sub(1) as f32)
            }
        };

        let left_total = total_span(&left_items);
        let center_total = total_span(&center_items);
        let right_total = total_span(&right_items);

        let mut push_zone =
            |items: Vec<(String, BarWidgetKind, f32)>, zone: BarZone, mut cursor: f32| {
                for (id, kind, span) in items {
                    let (x, y, w, h) = if horizontal {
                        (
                            cursor,
                            cross_origin + 4.0 * scale,
                            span,
                            (cross_len - 8.0 * scale).max(16.0),
                        )
                    } else {
                        (
                            cross_origin + 4.0 * scale,
                            cursor,
                            (cross_len - 8.0 * scale).max(16.0),
                            span,
                        )
                    };
                    self.layout.widgets.push(LaidOutWidget {
                        id,
                        kind,
                        zone,
                        x,
                        y,
                        w,
                        h,
                    });
                    cursor += span + gap;
                }
            };

        let left_start = primary_origin + pad;
        let right_end = primary_origin + primary_len - pad - show_desktop_span;
        let right_start = (right_end - right_total).max(left_start + left_total + gap);

        // Exact Caelestia v2 collision-free center clamping: `clamp(ideal, min_pos, max_pos)`.
        let ideal_center = primary_origin + (primary_len - center_total) * 0.5;
        let min_center = left_start + left_total + gap;
        let max_center = (right_start - center_total - gap).max(min_center);
        let center_start = ideal_center.clamp(min_center, max_center);

        push_zone(left_items, BarZone::Left, left_start);
        push_zone(center_items, BarZone::Center, center_start);
        push_zone(right_items, BarZone::Right, right_start);

        // Anchor far-edge Windows-style ShowDesktop strip cleanly outside draggable zones.
        let (sd_x, sd_y, sd_w, sd_h) = if horizontal {
            (
                primary_origin + primary_len - show_desktop_span,
                cross_origin,
                show_desktop_span,
                cross_len,
            )
        } else {
            (
                cross_origin,
                primary_origin + primary_len - show_desktop_span,
                cross_len,
                show_desktop_span,
            )
        };
        self.layout.widgets.push(LaidOutWidget {
            id: "showDesktop".to_string(),
            kind: BarWidgetKind::ShowDesktop,
            zone: BarZone::Right,
            x: sd_x,
            y: sd_y,
            w: sd_w,
            h: sd_h,
        });

        // Compute extruding Popout card geometry when open/animating.
        let pop_t = self.popout.open_spring.value.clamp(0.0, 1.0);
        if pop_t > 0.02 && self.popout.active_name.is_some() {
            let pop_w = (280.0 * scale).round();
            let pop_h = (196.0 * scale).round();
            let rect = match config.edge {
                ScreenEdge::Left => [
                    bar_rect[0] + bar_rect[2] - (1.0 - pop_t) * pop_w,
                    (self.popout.anchor_center - pop_h * 0.5).clamp(16.0, screen_h - pop_h - 16.0),
                    pop_w,
                    pop_h,
                ],
                ScreenEdge::Right => [
                    bar_rect[0] - pop_w * pop_t,
                    (self.popout.anchor_center - pop_h * 0.5).clamp(16.0, screen_h - pop_h - 16.0),
                    pop_w,
                    pop_h,
                ],
                ScreenEdge::Top => [
                    (self.popout.anchor_center - pop_w * 0.5).clamp(16.0, screen_w - pop_w - 16.0),
                    bar_rect[1] + bar_rect[3] - (1.0 - pop_t) * pop_h,
                    pop_w,
                    pop_h,
                ],
                ScreenEdge::Bottom => [
                    (self.popout.anchor_center - pop_w * 0.5).clamp(16.0, screen_w - pop_w - 16.0),
                    bar_rect[1] - pop_h * pop_t,
                    pop_w,
                    pop_h,
                ],
            };
            self.layout.popout_rect = Some(rect);
        }
    }

    /// Handles pointer motion over the Bar (updates hover state, hover popouts, and live DnD preview).
    pub fn handle_pointer_move(&mut self, px: f32, py: f32, now: Instant) -> bool {
        if let Some(mut drag) = self.drag.take() {
            drag.pointer_x = px;
            drag.pointer_y = py;
            let (zone, before, indicator) = self.resolve_drop_target(px, py);
            drag.target_zone = zone;
            drag.insert_before_id = before;
            drag.indicator_rect = indicator;
            self.drag = Some(drag);
            return true;
        }

        let hit = self
            .layout
            .widgets
            .iter()
            .find(|w| w.contains(px, py))
            .cloned();

        let next_hover = hit.as_ref().map(|w| w.id.clone());
        let changed = next_hover != self.hovered_widget_id;
        self.hovered_widget_id = next_hover;

        if self.popout.stays_open {
            return changed;
        }

        if let Some(widget) = hit {
            if widget.kind.opens_popout_on_hover() {
                self.popout.active_name = Some(widget.id.clone());
                self.popout.anchor_center = widget.primary_center(self.layout.horizontal);
                self.popout.close_deadline = None;
                self.popout.open_spring.set_target(1.0);
                return true;
            }
            if matches!(widget.kind, BarWidgetKind::Clock)
                && self.popout.active_name.as_deref() != Some("clock")
            {
                // Crossing the clock dismisses hover popouts rather than throwing up the calendar.
                self.popout.active_name = None;
                self.popout.open_spring.set_target(0.0);
                return true;
            }
        } else if self.popout.active_name.is_some() && self.popout.close_deadline.is_none() {
            self.popout.close_deadline = Some(now + Duration::from_millis(400));
        }

        changed
    }

    /// Starts a live drag-and-drop widget move when `edit_mode` is active (or holding Alt/Shift).
    pub fn begin_drag(&mut self, px: f32, py: f32) -> bool {
        let Some(widget) = self
            .layout
            .widgets
            .iter()
            .find(|w| w.contains(px, py) && w.kind.is_individually_draggable())
            .cloned()
        else {
            return false;
        };

        let (zone, before, indicator) = self.resolve_drop_target(px, py);
        self.drag = Some(BarDragSession {
            widget_id: widget.id,
            pointer_x: px,
            pointer_y: py,
            target_zone: zone,
            insert_before_id: before,
            indicator_rect: indicator,
        });
        true
    }

    /// Commits an active drag-and-drop move into `config`, returning `Some(BarAction::ConfigMutated)` on change.
    pub fn commit_drag(&mut self, config: &BarConfig) -> Option<BarAction> {
        let drag = self.drag.take()?;
        let mut next = config.clone();
        if drag.target_zone == BarZone::TrayOverflow {
            remove_widget_from_zones(&mut next, &drag.widget_id);
            if !self.overflow_widgets.iter().any(|w| w == &drag.widget_id) {
                self.overflow_widgets.push(drag.widget_id);
            }
            return Some(BarAction::ConfigMutated(next));
        }
        self.overflow_widgets.retain(|w| w != &drag.widget_id);
        if move_widget_in_config(
            &mut next,
            &drag.widget_id,
            drag.target_zone,
            drag.insert_before_id.as_deref(),
        ) {
            Some(BarAction::ConfigMutated(next))
        } else {
            None
        }
    }

    /// Handles left-click on any Bar widget and returns the corresponding `BarAction`.
    pub fn handle_left_click(&mut self, px: f32, py: f32) -> Option<BarAction> {
        let widget = self
            .layout
            .widgets
            .iter()
            .find(|w| w.contains(px, py))?
            .clone();
        match &widget.kind {
            BarWidgetKind::Logo => Some(BarAction::ToggleLauncher),
            BarWidgetKind::LayoutToggle => Some(BarAction::CycleWindowLayout),
            BarWidgetKind::GpuModePill => Some(BarAction::CycleGpuMode),
            BarWidgetKind::KeepAwake => Some(BarAction::ToggleKeepAwake),
            BarWidgetKind::NotificationsIndicator => Some(BarAction::ToggleSidebar),
            BarWidgetKind::UpdateIndicator => Some(BarAction::OpenStudio),
            BarWidgetKind::ScreenCapture => Some(BarAction::TriggerScreenCapture),
            BarWidgetKind::ShowDesktop => Some(BarAction::MinimizeAllDesktop),
            BarWidgetKind::Workspaces => {
                // Map click offset cleanly across workspaces 1..=9.
                let rel = if self.layout.horizontal {
                    ((px - widget.x) / widget.w.max(1.0)).clamp(0.0, 0.999)
                } else {
                    ((py - widget.y) / widget.h.max(1.0)).clamp(0.0, 0.999)
                };
                let target = ((rel * 9.0).floor() as u8) + 1;
                Some(BarAction::SwitchWorkspace(target.clamp(1, 9)))
            }
            BarWidgetKind::Clock
            | BarWidgetKind::Tray
            | BarWidgetKind::Power
            | BarWidgetKind::Notes
            | BarWidgetKind::AppMenu
            | BarWidgetKind::Performance
            | BarWidgetKind::StatusIcons
            | BarWidgetKind::StatusIconItem(_) => {
                let is_same = self.popout.active_name.as_deref() == Some(widget.id.as_str())
                    && self.popout.stays_open;
                if is_same {
                    self.popout.active_name = None;
                    self.popout.stays_open = false;
                    self.popout.open_spring.set_target(0.0);
                    None
                } else {
                    self.popout.active_name = Some(widget.id.clone());
                    self.popout.stays_open = true;
                    self.popout.anchor_center = widget.primary_center(self.layout.horizontal);
                    self.popout.close_deadline = None;
                    self.popout.open_spring.set_target(1.0);
                    Some(BarAction::OpenPopout(widget.id))
                }
            }
            _ => Some(BarAction::OpenPopout(widget.id)),
        }
    }

    /// Handles mouse-wheel scroll over the Bar (scroll over `workspaces` switches virtual desktops).
    pub fn handle_wheel(
        &self,
        px: f32,
        py: f32,
        delta_y: f32,
        ctx: &BarTelemetryContext,
    ) -> Option<BarAction> {
        let widget = self.layout.widgets.iter().find(|w| w.contains(px, py))?;
        if matches!(widget.kind, BarWidgetKind::Workspaces) && delta_y.abs() > 0.01 {
            let next = if delta_y > 0.0 {
                ctx.active_workspace.saturating_sub(1).max(1)
            } else {
                (ctx.active_workspace + 1).min(ctx.workspace_count.max(1))
            };
            if next != ctx.active_workspace {
                return Some(BarAction::SwitchWorkspace(next));
            }
        }
        None
    }

    /// Emits `HitRect`s for `LiquidFrameUniforms` and `WM_NCHITTEST` (island Bar + extruding popouts).
    pub fn collect_liquid_rects(&self, islands_mode: bool, out: &mut Vec<HitRect>) {
        if islands_mode && self.layout.bar_rect[2] > 1.0 && self.layout.bar_rect[3] > 1.0 {
            let [x, y, w, h] = self.layout.bar_rect;
            out.push(HitRect {
                center_x: x + w * 0.5,
                center_y: y + h * 0.5,
                half_w: w * 0.5,
                half_h: h * 0.5,
                radii: [18.0; 4],
            });
        }
        if let Some([x, y, w, h]) = self.layout.popout_rect {
            out.push(HitRect {
                center_x: x + w * 0.5,
                center_y: y + h * 0.5,
                half_w: w * 0.5,
                half_h: h * 0.5,
                radii: [20.0; 4],
            });
        }
    }

    /// Emits batched GPU SDF pills, rings, vector icons, and `Google Sans Flex` / `JetBrains Mono`
    /// text quads for every visible Bar widget, open popout, and active DnD indicator.
    pub fn emit_draw_primitives(
        &self,
        draw: &mut UiDrawList,
        atlas: &mut GlyphAtlas,
        palette: &HalcyonPalette,
        budget: &RenderBudget,
        ctx: &BarTelemetryContext,
        dpi_scale: f32,
    ) {
        let scale = dpi_scale.clamp(1.0, 4.0);
        let shadow = match budget.shadow_quality {
            ShadowQuality::Off => 0.0,
            ShadowQuality::FastAnalytic => 4.0 * scale,
            ShadowQuality::FullQuartz => 8.0 * scale,
        };
        let fg = palette.on_surface.to_f32_array();
        let fg_muted = palette.on_surface_variant.to_f32_array();
        let primary = palette.primary.to_f32_array();
        let secondary = palette.secondary.to_f32_array();
        let pill_bg = palette.surface_container_high.to_f32_array();
        let hairline = palette.outline_variant.to_f32_array();

        for w in &self.layout.widgets {
            let hovered = self.hovered_widget_id.as_deref() == Some(w.id.as_str());
            if hovered && !matches!(w.kind, BarWidgetKind::ShowDesktop) {
                draw.push_rounded_rect(
                    w.x,
                    w.y,
                    w.w,
                    w.h,
                    (10.0 * scale).min(w.h * 0.5),
                    [pill_bg[0], pill_bg[1], pill_bg[2], 0.85],
                    1.0,
                    [hairline[0], hairline[1], hairline[2], 0.5],
                    0.0,
                );
            }

            let icon_sz = (18.0 * scale).round();
            let ix = w.x + (w.w - icon_sz) * 0.5;
            let iy = w.y + (w.h - icon_sz) * 0.5;

            match &w.kind {
                BarWidgetKind::Logo => {
                    atlas.push_icon(draw, VectorIcon::HalcyonLogo, ix, iy, icon_sz, primary);
                }
                BarWidgetKind::Workspaces => {
                    emit_workspaces_widget(
                        draw,
                        w,
                        self.layout.horizontal,
                        self.active_ws_spring.value,
                        ctx.workspace_count,
                        ctx.occupied_workspaces,
                        primary,
                        fg_muted,
                        scale,
                    );
                }
                BarWidgetKind::LayoutToggle => {
                    let icon = if ctx.layout_mode == WindowLayoutMode::Floating {
                        VectorIcon::LayoutFloating
                    } else {
                        VectorIcon::LayoutTiling
                    };
                    atlas.push_icon(draw, icon, ix, iy, icon_sz, secondary);
                }
                BarWidgetKind::Clock => {
                    let text_sz = (13.0 * scale).round();
                    let (tw, th) =
                        atlas.measure_text(FontFace::MonoTabular, &ctx.clock_primary, text_sz);
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        &ctx.clock_primary,
                        w.x + (w.w - tw) * 0.5,
                        w.y + (w.h - th) * 0.5,
                        text_sz,
                        fg,
                    );
                }
                BarWidgetKind::GpuModePill => {
                    let label = gpu_mode_badge(ctx.effective_gpu_mode);
                    let accent = match ctx.effective_gpu_mode {
                        EffectiveRenderMode::GamingSuspended => secondary,
                        EffectiveRenderMode::DcBatterySaver => palette.tertiary.to_f32_array(),
                        _ => primary,
                    };
                    draw.push_rounded_rect(
                        w.x + 2.0,
                        w.y + 2.0,
                        (w.w - 4.0).max(8.0),
                        (w.h - 4.0).max(8.0),
                        (w.h * 0.45).min(12.0 * scale),
                        [pill_bg[0], pill_bg[1], pill_bg[2], 0.92],
                        1.0,
                        [accent[0], accent[1], accent[2], 0.65],
                        0.0,
                    );
                    let text_sz = (11.0 * scale).round();
                    let (tw, th) = atlas.measure_text(FontFace::MonoTabular, label, text_sz);
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        label,
                        w.x + (w.w - tw) * 0.5,
                        w.y + (w.h - th) * 0.5,
                        text_sz,
                        accent,
                    );
                }
                BarWidgetKind::PerfCpu => {
                    let frac = (ctx.telemetry.cpu_percent / 100.0).clamp(0.0, 1.0);
                    draw.push_ring_gauge(
                        ix,
                        iy,
                        icon_sz,
                        2.5 * scale,
                        frac,
                        primary,
                        [hairline[0], hairline[1], hairline[2], 0.45],
                    );
                }
                BarWidgetKind::PerfMemory => {
                    let frac = if ctx.telemetry.ram_total_bytes > 0 {
                        (ctx.telemetry.ram_used_bytes as f64 / ctx.telemetry.ram_total_bytes as f64)
                            as f32
                    } else {
                        0.0
                    };
                    draw.push_ring_gauge(
                        ix,
                        iy,
                        icon_sz,
                        2.5 * scale,
                        frac,
                        secondary,
                        [hairline[0], hairline[1], hairline[2], 0.45],
                    );
                }
                BarWidgetKind::PerfStorage => {
                    draw.push_ring_gauge(
                        ix,
                        iy,
                        icon_sz,
                        2.5 * scale,
                        (ctx.telemetry.disk_used_percent / 100.0).clamp(0.0, 1.0),
                        primary,
                        [hairline[0], hairline[1], hairline[2], 0.45],
                    );
                }
                BarWidgetKind::PerfBattery => {
                    let icon = match ctx.power_source {
                        PowerSource::Ac => VectorIcon::BatteryCharging,
                        PowerSource::DcBattery { .. } => VectorIcon::Battery,
                    };
                    atlas.push_icon(draw, icon, ix, iy, icon_sz, fg);
                }
                BarWidgetKind::PeripheralBattery => {
                    if let Some(pct) = ctx.peripheral_battery_percent {
                        draw.push_ring_gauge(
                            ix,
                            iy,
                            icon_sz,
                            2.5 * scale,
                            f32::from(pct) / 100.0,
                            primary,
                            [hairline[0], hairline[1], hairline[2], 0.45],
                        );
                    }
                }
                BarWidgetKind::KeepAwake => {
                    let tint = if ctx.keep_awake_active {
                        secondary
                    } else {
                        fg_muted
                    };
                    atlas.push_icon(draw, VectorIcon::KeepAwakeCup, ix, iy, icon_sz, tint);
                }
                BarWidgetKind::NotificationsIndicator => {
                    let icon = if ctx.dnd_active {
                        VectorIcon::BellDnd
                    } else {
                        VectorIcon::Bell
                    };
                    let tint = if ctx.unread_notifications > 0 {
                        primary
                    } else {
                        fg
                    };
                    atlas.push_icon(draw, icon, ix, iy, icon_sz, tint);
                }
                BarWidgetKind::KbLayoutIndicator => {
                    let text_sz = (11.0 * scale).round();
                    let (tw, th) =
                        atlas.measure_text(FontFace::MonoTabular, &ctx.kb_layout, text_sz);
                    atlas.push_text(
                        draw,
                        FontFace::MonoTabular,
                        &ctx.kb_layout,
                        w.x + (w.w - tw) * 0.5,
                        w.y + (w.h - th) * 0.5,
                        text_sz,
                        fg,
                    );
                }
                BarWidgetKind::StatusIconItem(sk) => {
                    atlas.push_icon(draw, sk.icon(), ix, iy, icon_sz, fg);
                }
                BarWidgetKind::Power => {
                    atlas.push_icon(
                        draw,
                        VectorIcon::Power,
                        ix,
                        iy,
                        icon_sz,
                        palette.error.to_f32_array(),
                    );
                }
                BarWidgetKind::ShowDesktop => {
                    atlas.push_icon(
                        draw,
                        VectorIcon::ShowDesktopStrip,
                        w.x,
                        w.y + (w.h - icon_sz) * 0.5,
                        w.w.min(icon_sz),
                        [hairline[0], hairline[1], hairline[2], 0.7],
                    );
                }
                other => {
                    let icon = default_icon_for_widget(other);
                    atlas.push_icon(draw, icon, ix, iy, icon_sz, fg);
                }
            }
        }

        // Render active popout card body if open.
        if let (Some(name), Some([px, py, pw, ph])) =
            (&self.popout.active_name, self.layout.popout_rect)
        {
            draw.push_rounded_rect(
                px + 8.0 * scale,
                py + 8.0 * scale,
                (pw - 16.0 * scale).max(16.0),
                (ph - 16.0 * scale).max(16.0),
                12.0 * scale,
                [pill_bg[0], pill_bg[1], pill_bg[2], 0.92],
                1.0,
                [hairline[0], hairline[1], hairline[2], 0.6],
                shadow,
            );
            let title_sz = (14.0 * scale).round();
            atlas.push_text(
                draw,
                FontFace::DisplaySans,
                name,
                px + 20.0 * scale,
                py + 20.0 * scale,
                title_sz,
                fg,
            );
        }

        // Render live drag-and-drop drop-line indicator when actively dragging a widget.
        if let Some(drag) = &self.drag {
            let [ix, iy, iw, ih] = drag.indicator_rect;
            draw.push_rounded_rect(ix, iy, iw, ih, 2.0 * scale, secondary, 0.0, [0.0; 4], 0.0);
        }
    }

    fn resolve_drop_target(&self, px: f32, py: f32) -> (BarZone, Option<String>, [f32; 4]) {
        let [bx, by, bw, bh] = self.layout.bar_rect;
        let outside_margin = 42.0;
        let outside = px < bx - outside_margin
            || px > bx + bw + outside_margin
            || py < by - outside_margin
            || py > by + bh + outside_margin;
        if outside {
            return (
                BarZone::TrayOverflow,
                None,
                [px - 16.0, py - 2.0, 32.0, 4.0],
            );
        }

        let horizontal = self.layout.horizontal;
        let primary = if horizontal { px } else { py };

        for w in &self.layout.widgets {
            if matches!(w.kind, BarWidgetKind::ShowDesktop) {
                continue;
            }
            let center = w.primary_center(horizontal);
            if primary < center {
                let indicator = if horizontal {
                    [w.x - 2.0, w.y, 4.0, w.h]
                } else {
                    [w.x, w.y - 2.0, w.w, 4.0]
                };
                return (w.zone, Some(w.id.clone()), indicator);
            }
        }

        let rel = if horizontal {
            ((px - bx) / bw.max(1.0)).clamp(0.0, 1.0)
        } else {
            ((py - by) / bh.max(1.0)).clamp(0.0, 1.0)
        };
        let zone = if rel < 0.33 {
            BarZone::Left
        } else if rel < 0.66 {
            BarZone::Center
        } else {
            BarZone::Right
        };
        let indicator = if horizontal {
            [px - 2.0, by + 4.0, 4.0, (bh - 8.0).max(8.0)]
        } else {
            [bx + 4.0, py - 2.0, (bw - 8.0).max(8.0), 4.0]
        };
        (zone, None, indicator)
    }
}

/// Moves `widget_id` cleanly into `target_zone` (optionally before `before_id`) inside `BarConfig`.
pub fn move_widget_in_config(
    config: &mut BarConfig,
    widget_id: &str,
    target_zone: BarZone,
    before_id: Option<&str>,
) -> bool {
    let before_state = (
        config.left_widgets.clone(),
        config.center_widgets.clone(),
        config.right_widgets.clone(),
    );

    remove_widget_from_zones(config, widget_id);

    let target_list = match target_zone {
        BarZone::Left => Some(&mut config.left_widgets),
        BarZone::Center => Some(&mut config.center_widgets),
        BarZone::Right => Some(&mut config.right_widgets),
        BarZone::TrayOverflow | BarZone::Off => None,
    };

    if let Some(list) = target_list {
        let insert_idx = before_id
            .and_then(|bid| list.iter().position(|existing| existing == bid))
            .unwrap_or(list.len());
        list.insert(insert_idx, widget_id.to_string());
    }

    before_state
        != (
            config.left_widgets.clone(),
            config.center_widgets.clone(),
            config.right_widgets.clone(),
        )
}

fn remove_widget_from_zones(config: &mut BarConfig, widget_id: &str) {
    config.left_widgets.retain(|w| w != widget_id);
    config.center_widgets.retain(|w| w != widget_id);
    config.right_widgets.retain(|w| w != widget_id);
}

fn expand_zone_widgets(ids: &[String], ctx: &BarTelemetryContext) -> Vec<String> {
    let mut out = Vec::with_capacity(ids.len() + 6);
    for id in ids {
        if id == "statusIcons" {
            for &icon in StatusIconKind::ALL {
                if status_icon_is_visible(icon, ctx) {
                    out.push(format!("statusIcon:{}", icon.slug()));
                }
            }
        } else if id == "peripheralBattery" && ctx.peripheral_battery_percent.is_none() {
            // Auto-hides cleanly when zero wireless peripherals are connected.
            continue;
        } else if id == "updateIndicator" && !ctx.update_available {
            continue;
        } else {
            out.push(id.clone());
        }
    }
    out
}

fn status_icon_is_visible(icon: StatusIconKind, ctx: &BarTelemetryContext) -> bool {
    match icon {
        StatusIconKind::LockStatus => ctx.caps_lock,
        StatusIconKind::PeripheralBattery => ctx.peripheral_battery_percent.is_some(),
        StatusIconKind::Ethernet | StatusIconKind::NightLight | StatusIconKind::Privacy => false,
        _ => true,
    }
}

fn estimate_widget_span(
    kind: &BarWidgetKind,
    horizontal: bool,
    cross_len: f32,
    scale: f32,
    ctx: &BarTelemetryContext,
) -> f32 {
    let base = (cross_len - 8.0 * scale).max(24.0);
    match kind {
        BarWidgetKind::Workspaces => {
            let count = f32::from(ctx.workspace_count.clamp(1, 9));
            (count * 14.0 + 18.0) * scale
        }
        BarWidgetKind::Clock => {
            if horizontal {
                56.0 * scale
            } else {
                38.0 * scale
            }
        }
        BarWidgetKind::GpuModePill => {
            if horizontal {
                58.0 * scale
            } else {
                30.0 * scale
            }
        }
        BarWidgetKind::Media | BarWidgetKind::AppMenu | BarWidgetKind::Greeter => {
            if horizontal {
                128.0 * scale
            } else {
                base
            }
        }
        BarWidgetKind::Dock => {
            if horizontal {
                220.0 * scale
            } else {
                180.0 * scale
            }
        }
        _ => base,
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_workspaces_widget(
    draw: &mut UiDrawList,
    w: &LaidOutWidget,
    horizontal: bool,
    active_ws_pos: f32,
    count: u8,
    occupied_mask: u16,
    primary: [f32; 4],
    muted: [f32; 4],
    scale: f32,
) {
    let n = count.clamp(1, 9);
    let step = if horizontal {
        w.w / f32::from(n)
    } else {
        w.h / f32::from(n)
    };
    let dot = (6.0 * scale).round();

    for i in 1..=n {
        let occupied = (occupied_mask & (1u16 << (i - 1))) != 0;
        let col = if occupied {
            [muted[0], muted[1], muted[2], 0.95]
        } else {
            [muted[0], muted[1], muted[2], 0.32]
        };
        let idx = f32::from(i - 1);
        let (dx, dy) = if horizontal {
            (
                w.x + idx * step + (step - dot) * 0.5,
                w.y + (w.h - dot) * 0.5,
            )
        } else {
            (
                w.x + (w.w - dot) * 0.5,
                w.y + idx * step + (step - dot) * 0.5,
            )
        };
        draw.push_rounded_rect(dx, dy, dot, dot, dot * 0.5, col, 0.0, [0.0; 4], 0.0);
    }

    // Elongated spring-animated active workspace indicator pill.
    let active_idx = (active_ws_pos - 1.0).clamp(0.0, f32::from(n - 1));
    let pill_long = (step * 1.35).min(24.0 * scale);
    let pill_short = (7.0 * scale).round();
    let (px, py, pw, ph) = if horizontal {
        (
            w.x + active_idx * step + (step - pill_long) * 0.5,
            w.y + (w.h - pill_short) * 0.5,
            pill_long,
            pill_short,
        )
    } else {
        (
            w.x + (w.w - pill_short) * 0.5,
            w.y + active_idx * step + (step - pill_long) * 0.5,
            pill_short,
            pill_long,
        )
    };
    draw.push_rounded_rect(
        px,
        py,
        pw,
        ph,
        pill_short * 0.5,
        primary,
        0.0,
        [0.0; 4],
        0.0,
    );
}

const fn gpu_mode_badge(mode: EffectiveRenderMode) -> &'static str {
    match mode {
        EffectiveRenderMode::AutoHybrid => "AUTO",
        EffectiveRenderMode::DedicatedGpu => "dGPU",
        EffectiveRenderMode::IntegratedGpu => "iGPU",
        EffectiveRenderMode::SplitHybrid => "SPLIT",
        EffectiveRenderMode::LowEndFeatherweight => "LITE",
        EffectiveRenderMode::GamingSuspended => "GAME",
        EffectiveRenderMode::DcBatterySaver => "DC",
    }
}

fn default_icon_for_widget(kind: &BarWidgetKind) -> VectorIcon {
    match kind {
        BarWidgetKind::Logo | BarWidgetKind::PluginWidget(_) => VectorIcon::HalcyonLogo,
        BarWidgetKind::Tray | BarWidgetKind::TrayAppItem(_) => VectorIcon::ChevronUp,
        BarWidgetKind::UpdateIndicator => VectorIcon::ChevronDown,
        BarWidgetKind::Github => VectorIcon::Shortcuts,
        BarWidgetKind::Media => VectorIcon::VolumeHigh,
        BarWidgetKind::PerfGpu => VectorIcon::Gpu,
        BarWidgetKind::PerfNetwork => VectorIcon::Network,
        BarWidgetKind::Performance => VectorIcon::Cpu,
        BarWidgetKind::Weather => VectorIcon::WeatherSun,
        BarWidgetKind::Notes => VectorIcon::Notes,
        BarWidgetKind::Shortcuts => VectorIcon::Shortcuts,
        BarWidgetKind::ScreenCapture => VectorIcon::ScreenCapture,
        _ => VectorIcon::HalcyonLogo,
    }
}
