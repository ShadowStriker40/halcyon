//! `halcyon-config` — Typed 24-domain configuration, expressive motion profiles,
//! adaptive GPU/power policy, quarantine recovery, and live hot-reload store.

#![deny(unsafe_code)]

pub mod error;
pub mod gpu_profile;
pub mod motion;
pub mod paths;
pub mod quarantine;
pub mod schema;
pub mod store;

pub use error::ConfigError;
pub use gpu_profile::{DcBatteryPolicy, GamingModePolicy, GpuMode, GpuPowerConfig};
pub use motion::{
    sample_cubic_bezier, ExpressiveCurve, MotionCurves, MotionDurations, MotionPreset,
    MotionProfile,
};
pub use paths::{HalcyonPaths, PORTABLE_FLAG_FILENAME};
pub use quarantine::QuarantineRecord;
pub use schema::{
    AiConfig, AppearanceConfig, AudioConfig, BackgroundConfig, BarConfig, DashboardConfig,
    DockConfig, FrameConfig, GeneralConfig, HalcyonConfig, LauncherConfig, LockScreenConfig,
    MotionConfig, NotificationsConfig, OsdConfig, OsdStyle, OverviewConfig, PluginsConfig,
    ScreenEdge, ShellTakeoverMode, ShortcutsConfig, SidebarConfig, StudioConfig,
    TouchpadGesturesConfig, UserPathsConfig, UtilitiesConfig, WallpaperSwitcherLayout,
    WindowLayoutMode, WindowManagerConfig,
};
pub use store::{ConfigStore, LoadOutcome};

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn default_config_roundtrips_cleanly_through_toml() {
        let cfg = HalcyonConfig::default();
        let encoded = toml::to_string_pretty(&cfg).unwrap();
        let decoded: HalcyonConfig = toml::from_str(&encoded).unwrap();
        assert_eq!(cfg, decoded);
        assert_eq!(decoded.gpu_power.mode, GpuMode::AutoHybrid);
        assert_eq!(decoded.touchpad.three_finger_tap, "open_search");
        assert!(decoded.window_manager.ctrl_drag_tear_off_float);
    }

    #[test]
    fn portable_mode_detected_when_flag_present() {
        let tmp = TempDir::new().unwrap();
        std::fs::write(tmp.path().join(PORTABLE_FLAG_FILENAME), b"").unwrap();
        let paths = HalcyonPaths::discover(Some(tmp.path())).unwrap();
        assert!(paths.portable);
        assert_eq!(
            paths.config_file,
            tmp.path().join("config").join("config.toml")
        );
    }

    #[test]
    fn corrupt_config_is_quarantined_and_recovered() {
        let tmp = TempDir::new().unwrap();
        let paths = HalcyonPaths::portable_in(tmp.path());
        paths.ensure_dirs().unwrap();
        std::fs::write(&paths.config_file, "this is [[[ not valid toml").unwrap();

        let (store, outcome) = ConfigStore::open(paths).unwrap();
        assert!(outcome.created_default);
        let record = outcome
            .quarantined
            .expect("corrupt file must be quarantined");
        assert!(record.quarantined_path.is_file());
        assert_eq!(store.snapshot(), HalcyonConfig::default());
    }

    #[test]
    fn atomic_save_and_reload_persists_gpu_mode() {
        let tmp = TempDir::new().unwrap();
        let paths = HalcyonPaths::portable_in(tmp.path());
        let (store, _) = ConfigStore::open(paths).unwrap();

        let mut next = store.snapshot();
        next.gpu_power.mode = GpuMode::LowEndFeatherweight;
        next.general.master_enabled = true;
        store.save(next.clone()).unwrap();

        let reloaded = store.reload_from_disk().unwrap();
        assert_eq!(reloaded, next);
    }

    #[test]
    fn expressive_cubic_bezier_endpoints_and_overshoot() {
        let silk = MotionProfile::from_preset(MotionPreset::ButterySilk);
        assert_eq!(
            sample_cubic_bezier(silk.curves.expressive_default_spatial, 0.0),
            0.0
        );
        assert_eq!(
            sample_cubic_bezier(silk.curves.expressive_default_spatial, 1.0),
            1.0
        );
        let mid = sample_cubic_bezier(silk.curves.expressive_default_spatial, 0.5);
        assert!(mid > 0.7 && mid <= 1.15, "unexpected mid value {mid}");

        let bouncy = MotionProfile::from_preset(MotionPreset::SpringBouncy);
        let peak = sample_cubic_bezier(bouncy.curves.expressive_fast_spatial, 0.45);
        assert!(peak > 1.0, "spring bouncy should overshoot 1.0, got {peak}");
    }
}
