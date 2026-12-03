---
title: "halcyon-services API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-services
files: 1
loc: 163
---

# `halcyon-services` — Public API & Symbol Card

> Typed async service models for Weather, synced LRC Lyrics, Notifications, Media, AI Assistant tool-calls, Quick Share, and Hardware Telemetry
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `chrono`, `serde`
> **Size:** 1 files, 163 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-services/src/lib.rs` (163 LOC)
```rust
// L13
pub struct DndHoldRegistry {
  holds: BTreeSet<String>,
}
// L19
pub fn acquire(&mut self, holder: impl Into<String>)
// L24
pub fn release(&mut self, holder: &str)
// L30
pub fn is_quiet(&self) -> bool
// L37
pub struct ShellNotification {
  pub id: u32,
  pub app_name: String,
  pub title: String,
  pub body: String,
  pub received_at: DateTime<Utc>,
  pub urgent: bool,
}
// L48
pub struct MediaSessionSnapshot {
  pub app_id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub is_playing: bool,
  pub position_secs: f64,
  pub duration_secs: f64,
}
// L60
pub struct TelemetrySnapshot {
  pub cpu_percent: f32,
  pub cpu_temp_c: Option<f32>,
  pub gpu_percent: Option<f32>,
  pub gpu_temp_c: Option<f32>,
  pub ram_used_bytes: u64,
  pub ram_total_bytes: u64,
  pub disk_used_percent: f32,
  pub net_rx_bytes_per_sec: u64,
  pub net_tx_bytes_per_sec: u64,
}
// L74
pub struct SyncedLyricLine {
  pub timestamp_ms: u64,
  pub text: String,
}
// L81
pub fn parse_lrc(input: &str) -> Vec<SyncedLyricLine>
// L106
pub fn active_lyric_at(lines: &[SyncedLyricLine], position_ms: u64) -> Option<&SyncedLyricLine>
```
