---
title: "halcyon-services API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-services
files: 8
loc: 1790
---

# `halcyon-services` — Public API & Symbol Card

> Typed async service models for Weather, synced LRC Lyrics, Notifications, Media, AI Assistant tool-calls, Quick Share, and Hardware Telemetry
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `chrono`, `reqwest`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tokio`, `tracing`
> **Size:** 8 files, 1790 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-services/src/calculator.rs` (542 LOC)
```rust
// L9
pub struct MathEvalResult {
  pub expression: String,
  pub formatted_primary: String,
  pub unit_suffix: Option<String>,
  pub hex_repr: Option<String>,
  pub binary_repr: Option<String>,
  pub raw_value: f64,
}
// L20
pub fn evaluate_math_expression(raw: &str) -> Option<MathEvalResult>
```

### `crates/halcyon-services/src/emoji_catalog.rs` (170 LOC)
```rust
// L12
pub struct EmojiSymbolEntry {
  pub shortcode: &'static str,
  pub glyph: &'static str,
  pub name: &'static str,
  pub category: &'static str,
}
// L20
pub const EMOJI_SYMBOL_CATALOG: &[EmojiSymbolEntry] = &[
// L130
pub fn search_emoji_catalog(query: &str, limit: usize) -> Vec<&'static EmojiSymbolEntry>
```

### `crates/halcyon-services/src/error.rs` (32 LOC)
```rust
// L9
pub enum ServiceError {
  Http(#[source] Box<reqwest::Error>),
  Io {
  path: PathBuf,
  source: std::io::Error,
  },
  Json(#[from] serde_json::Error),
  InvalidResponse(String),
}
```

### `crates/halcyon-services/src/fuzzy.rs` (89 LOC)
```rust
// L7
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32>
```

### `crates/halcyon-services/src/lib.rs` (182 LOC)
```rust
// L11
pub mod calculator;
// L12
pub mod emoji_catalog;
// L13
pub mod error;
// L14
pub mod fuzzy;
// L15
pub mod notes;
// L16
pub mod wallhaven;
// L17
pub mod weather;
// L32
pub struct DndHoldRegistry {
  holds: BTreeSet<String>,
}
// L38
pub fn acquire(&mut self, holder: impl Into<String>)
// L43
pub fn release(&mut self, holder: &str)
// L49
pub fn is_quiet(&self) -> bool
// L56
pub struct ShellNotification {
  pub id: u32,
  pub app_name: String,
  pub title: String,
  pub body: String,
  pub received_at: DateTime<Utc>,
  pub urgent: bool,
}
// L67
pub struct MediaSessionSnapshot {
  pub app_id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub is_playing: bool,
  pub position_secs: f64,
  pub duration_secs: f64,
}
// L79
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
// L93
pub struct SyncedLyricLine {
  pub timestamp_ms: u64,
  pub text: String,
}
// L100
pub fn parse_lrc(input: &str) -> Vec<SyncedLyricLine>
// L125
pub fn active_lyric_at(lines: &[SyncedLyricLine], position_ms: u64) -> Option<&SyncedLyricLine>
```

### `crates/halcyon-services/src/notes.rs` (227 LOC)
```rust
// L12
pub struct NoteDocument {
  pub id: u64,
  pub title: String,
  pub body: String,
  pub updated_at: DateTime<Utc>,
}
// L28
pub struct NotesStore {
  path: PathBuf,
  next_id: u64,
  active_index: usize,
  notes: Vec<NoteDocument>,
  dirty: bool,
}
// L39
pub fn open_or_default(path: PathBuf) -> Self
// L71
pub fn notes(&self) -> &[NoteDocument]
// L77
pub fn note_count(&self) -> u32
// L83
pub const fn active_index(&self) -> usize {
  self.active_index
}
// L88
pub fn select(&mut self, index: usize)
// L96
pub fn active_note(&self) -> Option<&NoteDocument>
// L101
pub fn create_note(&mut self, title: impl Into<String>)
// L121
pub fn delete_active(&mut self)
// L138
pub fn push_char(&mut self, ch: char)
// L148
pub fn push_newline(&mut self)
// L153
pub fn backspace(&mut self)
// L164
pub const fn is_dirty(&self) -> bool {
  self.dirty
}
// L169
pub fn save_if_dirty(&mut self) -> Result<(), ServiceError>
```

### `crates/halcyon-services/src/wallhaven.rs` (237 LOC)
```rust
// L12
pub enum WallhavenCategoryFilter {
  All,
  General,
  Anime,
  Minimal,
}
// L22
pub const fn api_categories(self) -> &'static str {
  match self {
  Self::All => "110",
  Self::General | Self::Minimal => "100",
  Self::Anime => "010",
  }
}
// L32
pub const fn label(self) -> &'static str {
  match self {
  Self::All => "All",
  Self::General => "General",
  Self::Anime => "Anime",
  Self::Minimal => "Minimal",
  }
}
// L44
pub struct WallhavenWallpaperEntry {
  pub id: String,
  pub resolution: String,
  pub ratio: String,
  pub views: u32,
  pub favorites: u32,
  pub file_size: u64,
  pub colors: Vec<String>,
  pub thumb_url: String,
  pub full_url: String,
}
// L58
pub struct WallhavenClient {
  http: reqwest::Client,
}
// L65
pub fn new() -> Self
// L75
pub async fn search( &self, query: &str, category: WallhavenCategoryFilter, limit: usize, ) -> Result<Vec<WallhavenWallpaperEntry>, ServiceError>
// L122
pub async fn download_wallpaper( &self, entry: &WallhavenWallpaperEntry, dest_dir: &Path, ) -> Result<PathBuf, ServiceError>
// L159
pub fn offline_curated_entries() -> Vec<WallhavenWallpaperEntry>
```

### `crates/halcyon-services/src/weather.rs` (311 LOC)
```rust
// L11
pub enum WeatherConditionKind {
  Clear,
  PartlyCloudy,
  Overcast,
  Fog,
  Rain,
  Snow,
  Storm,
}
// L23
pub struct HourlyForecastSlot {
  pub hour_label: String,
  pub temp_c: f32,
  pub condition: WeatherConditionKind,
}
// L31
pub struct DailyForecastSlot {
  pub day_label: String,
  pub min_c: f32,
  pub max_c: f32,
  pub condition: WeatherConditionKind,
}
// L40
pub struct WeatherForecastSnapshot {
  pub city: String,
  pub temp_c: f32,
  pub humidity_percent: u8,
  pub wind_kmh: f32,
  pub condition_label: String,
  pub condition: WeatherConditionKind,
  pub hourly: Vec<HourlyForecastSlot>,
  pub daily: Vec<DailyForecastSlot>,
  pub fetched_at: DateTime<Utc>,
  pub is_live: bool,
}
// L56
pub fn offline_placeholder(city: impl Into<String>) -> Self
// L91
pub fn format_temp(temp_c: f32, use_celsius: bool) -> String
// L103
pub const fn map_wmo_code(code: u32) -> (&'static str, WeatherConditionKind) {
  match code {
  0 => ("Clear Sky", WeatherConditionKind::Clear),
  1 | 2 => ("Partly Cloudy", WeatherConditionKind::PartlyCloudy),
  3 => ("Overcast", WeatherConditionKind::Overcast),
  45 | 48 => ("Fog", WeatherConditionKind::Fog),
  51..=67 | 80..=82 => ("Rain", WeatherConditionKind::Rain),
  71..=77 | 85..=86 => ("Snow", WeatherConditionKind::Snow),
  95..=99 => ("Thunderstorm", WeatherConditionKind::Storm),
  _ => ("Cloudy", WeatherConditionKind::Overcast),
  }
}
// L118
pub struct WeatherClient {
  http: reqwest::Client,
}
// L125
pub fn new() -> Self
// L135
pub async fn fetch_city_forecast( &self, city: &str, ) -> Result<WeatherForecastSnapshot, ServiceError>
```
