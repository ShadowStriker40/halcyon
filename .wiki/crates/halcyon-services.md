---
title: "halcyon-services API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-services
files: 12
loc: 3276
---

# `halcyon-services` — Public API & Symbol Card

> Typed async service models for Weather, synced LRC Lyrics, Notifications, Media, AI Assistant tool-calls, Quick Share, and Hardware Telemetry
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `chrono`, `reqwest`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tracing`
> **Size:** 12 files, 3276 LOC | Back to [[CODE_GRAPH]] & [[index]]

## File & Public Symbol Inventory

### `crates/halcyon-services/src/ai_client.rs` (458 LOC)
```rust
// L13
pub enum AiProviderKind {
  Ollama,
  OpenAiCompatible,
  AnthropicClaude,
}
// L22
pub fn parse(raw: &str) -> Self
// L34
pub const fn label(self) -> &'static str {
  match self {
  Self::Ollama => "Ollama Local",
  Self::OpenAiCompatible => "OpenAI API",
  Self::AnthropicClaude => "Claude API",
  }
}
// L46
pub enum AiMessageRole {
  System,
  User,
  Assistant,
}
// L54
pub struct AiChatMessage {
  pub role: AiMessageRole,
  pub content: String,
}
// L63
pub enum AiShellToolCall {
  SetTheme { scheme: String },
  SetGpuMode { mode: String },
  SetWindowLayout { layout: String },
  SetBarEdge { edge: String },
  SetOsdStyle { style: String },
  SwitchWorkspace { workspace: u8 },
  ToggleDarkMode { enabled: bool },
  ToggleDnd { enabled: bool },
  ToggleKeepAwake { enabled: bool },
}
// L78
pub fn summary(&self) -> String
// L113
pub struct PendingToolConsent {
  pub id: u64,
  pub call: AiShellToolCall,
  pub summary: String,
}
// L121
pub struct AiAssistantResponse {
  pub reply_text: String,
  pub tool_calls: Vec<AiShellToolCall>,
  pub model: String,
}
// L142
pub struct AiAssistantClient {
  http: reqwest::Client,
}
// L155
pub fn new() -> Self
// L165
pub async fn send_chat( &self, provider_slug: &str, endpoint_url: &str, model: &str, allow_tool_calls: bool, history: &[AiChatMessage], ) -> Result<AiAssistantResponse, ServiceError>
// L375
pub fn extract_reply_and_tool_calls(raw: &str) -> (String, Vec<AiShellToolCall>)
```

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

### `crates/halcyon-services/src/lib.rs` (208 LOC)
```rust
// L11
pub mod ai_client;
// L12
pub mod calculator;
// L13
pub mod emoji_catalog;
// L14
pub mod error;
// L15
pub mod fuzzy;
// L16
pub mod news;
// L17
pub mod notes;
// L18
pub mod quick_share;
// L19
pub mod timers;
// L20
pub mod wallhaven;
// L21
pub mod weather;
// L46
pub struct DndHoldRegistry {
  holds: BTreeSet<String>,
}
// L52
pub fn acquire(&mut self, holder: impl Into<String>)
// L57
pub fn release(&mut self, holder: &str)
// L63
pub fn is_quiet(&self) -> bool
// L69
pub fn has_holder(&self, holder: &str) -> bool
// L75
pub fn active_holders(&self) -> Vec<String>
// L82
pub struct ShellNotification {
  pub id: u32,
  pub app_name: String,
  pub title: String,
  pub body: String,
  pub received_at: DateTime<Utc>,
  pub urgent: bool,
}
// L93
pub struct MediaSessionSnapshot {
  pub app_id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub is_playing: bool,
  pub position_secs: f64,
  pub duration_secs: f64,
}
// L105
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
// L119
pub struct SyncedLyricLine {
  pub timestamp_ms: u64,
  pub text: String,
}
// L126
pub fn parse_lrc(input: &str) -> Vec<SyncedLyricLine>
// L151
pub fn active_lyric_at(lines: &[SyncedLyricLine], position_ms: u64) -> Option<&SyncedLyricLine>
```

### `crates/halcyon-services/src/news.rs` (164 LOC)
```rust
// L11
pub struct NewsArticleItem {
  pub id: String,
  pub title: String,
  pub domain: String,
  pub url: String,
  pub points: u32,
  pub comments: u32,
}
// L42
pub struct NewsFeedClient {
  http: reqwest::Client,
}
// L55
pub fn new() -> Self
// L65
pub async fn fetch_front_page( &self, limit: usize, ) -> Result<Vec<NewsArticleItem>, ServiceError>
// L114
pub fn offline_curated_articles() -> Vec<NewsArticleItem>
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

### `crates/halcyon-services/src/quick_share.rs` (594 LOC)
```rust
// L25
pub const QUICK_SHARE_UDP_PORT: u16 = 48720;
// L31
pub struct QuickSharePeer {
  pub device_id: String,
  pub device_name: String,
  pub ip: String,
  pub tcp_port: u16,
}
// L40
pub struct IncomingShareOffer {
  pub offer_id: u64,
  pub sender_name: String,
  pub file_name: String,
  pub file_size: u64,
  pub pin_code: String,
}
// L50
pub struct QuickShareTransferStatus {
  pub offer_id: u64,
  pub file_name: String,
  pub bytes_transferred: u64,
  pub total_bytes: u64,
  pub saved_path: Option<PathBuf>,
  pub error: Option<String>,
}
// L93
pub struct QuickShareService {
  device_name: String,
  tcp_port: u16,
  enabled: Arc<AtomicBool>,
  running: Arc<AtomicBool>,
  shared: Arc<SharedQuickShareState>,
  tcp_handle: Option<JoinHandle<()>>,
  udp_handle: Option<JoinHandle<()>>,
}
// L106
pub fn spawn(device_name: String, dest_dir: PathBuf, enabled: bool) -> Self
// L162
pub const fn tcp_port(&self) -> u16 {
  self.tcp_port
}
// L168
pub fn device_name(&self) -> &str
// L173
pub fn set_enabled(&self, enabled: bool)
// L179
pub fn is_enabled(&self) -> bool
// L185
pub fn peers(&self) -> Vec<QuickSharePeer>
// L197
pub fn pending_offers(&self) -> Vec<IncomingShareOffer>
// L207
pub fn active_transfers(&self) -> Vec<QuickShareTransferStatus>
// L216
pub fn respond_to_offer(&self, offer_id: u64, accept: bool) -> bool
// L228
pub fn send_bytes_to_peer( target: SocketAddr, sender_name: &str, file_name: &str, payload: &[u8], ) -> Result<String, ServiceError>
```

### `crates/halcyon-services/src/timers.rs` (244 LOC)
```rust
// L9
pub enum TimerPresetKind {
  OneMin,
  FiveMin,
  TenMin,
  PomodoroFocus25,
  DeepWork45,
}
// L19
pub const ALL: &'static [Self] = &[
// L29
pub const fn duration_secs(self) -> u32 {
  match self {
  Self::OneMin => 60,
  Self::FiveMin => 5 * 60,
  Self::TenMin => 10 * 60,
  Self::PomodoroFocus25 => 25 * 60,
  Self::DeepWork45 => 45 * 60,
  }
}
// L41
pub const fn label(self) -> &'static str {
  match self {
  Self::OneMin => "1m",
  Self::FiveMin => "5m",
  Self::TenMin => "10m",
  Self::PomodoroFocus25 => "25m",
  Self::DeepWork45 => "45m",
  }
}
// L54
pub struct TimerCompletedEvent {
  pub label: String,
  pub duration_secs: u32,
}
// L61
pub struct TimersController {
  label: String,
  total_secs: u32,
  remaining_when_paused: Duration,
  running: bool,
  started_at: Option<Instant>,
  completed_count: u32,
}
// L79
pub fn new() -> Self
// L92
pub fn select_preset(&mut self, preset: TimerPresetKind)
// L106
pub fn adjust_seconds(&mut self, delta_secs: i32, now: Instant)
// L117
pub fn toggle_start_pause(&mut self, now: Instant)
// L132
pub fn reset(&mut self)
// L140
pub const fn is_running(&self) -> bool {
  self.running
}
// L146
pub fn label(&self) -> &str
// L152
pub const fn completed_count(&self) -> u32 {
  self.completed_count
}
// L158
pub fn remaining_duration(&self, now: Instant) -> Duration
// L169
pub fn remaining_secs(&self, now: Instant) -> u32
// L181
pub fn progress(&self, now: Instant) -> f32
// L190
pub fn tick(&mut self, now: Instant) -> Option<TimerCompletedEvent>
// L209
pub fn format_mm_ss(total_secs: u32) -> String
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
