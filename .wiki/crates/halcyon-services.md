---
title: "halcyon-services API Card"
type: crate-api
generated_by: scripts/sync-cortex.mjs
crate: halcyon-services
files: 14
loc: 4612
---

# `halcyon-services` — Public API & Symbol Card

> Typed async service models for Weather, synced LRC Lyrics, Notifications, Media, AI Assistant tool-calls, Quick Share, and Hardware Telemetry
> **Internal Dependencies:** None (leaf crate)
> **External Dependencies:** `chrono`, `reqwest`, `serde`, `serde_json`, `tempfile`, `thiserror`, `tracing`
> **Size:** 14 files, 4612 LOC | Back to [[CODE_GRAPH]] & [[index]]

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

### `crates/halcyon-services/src/calculator.rs` (543 LOC)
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

### `crates/halcyon-services/src/emoji_catalog.rs` (670 LOC)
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
// L630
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

### `crates/halcyon-services/src/lib.rs` (216 LOC)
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
pub mod lyrics;
// L17
pub mod news;
// L18
pub mod notes;
// L19
pub mod quick_share;
// L20
pub mod timers;
// L21
pub mod updater;
// L22
pub mod wallhaven;
// L23
pub mod weather;
// L54
pub struct DndHoldRegistry {
  holds: BTreeSet<String>,
}
// L60
pub fn acquire(&mut self, holder: impl Into<String>)
// L65
pub fn release(&mut self, holder: &str)
// L71
pub fn is_quiet(&self) -> bool
// L77
pub fn has_holder(&self, holder: &str) -> bool
// L83
pub fn active_holders(&self) -> Vec<String>
// L90
pub struct ShellNotification {
  pub id: u32,
  pub app_name: String,
  pub title: String,
  pub body: String,
  pub received_at: DateTime<Utc>,
  pub urgent: bool,
}
// L101
pub struct MediaSessionSnapshot {
  pub app_id: String,
  pub title: String,
  pub artist: String,
  pub album: String,
  pub is_playing: bool,
  pub position_secs: f64,
  pub duration_secs: f64,
}
// L113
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
// L127
pub struct SyncedLyricLine {
  pub timestamp_ms: u64,
  pub text: String,
}
// L134
pub fn parse_lrc(input: &str) -> Vec<SyncedLyricLine>
// L159
pub fn active_lyric_at(lines: &[SyncedLyricLine], position_ms: u64) -> Option<&SyncedLyricLine>
```

### `crates/halcyon-services/src/lyrics.rs` (389 LOC)
```rust
// L13
pub struct LyricsTrackKey {
  pub title: String,
  pub artist: String,
  pub album: String,
  pub duration_secs: u32,
}
// L23
pub fn new( title: impl Into<String>, artist: impl Into<String>, album: impl Into<String>, duration_secs: u32, ) -> Self
// L39
pub fn is_valid(&self) -> bool
// L48
pub fn signature(&self) -> String
// L60
pub struct ResolvedTrackLyrics {
  pub key: LyricsTrackKey,
  pub synced_lines: Vec<SyncedLyricLine>,
  pub plain_lines: Vec<String>,
  pub instrumental: bool,
  pub source: String,
}
// L71
pub fn has_synced(&self) -> bool
// L95
pub struct LrclibClient {
  http: reqwest::Client,
}
// L108
pub fn new() -> Self
// L118
pub async fn fetch_lyrics( &self, key: &LyricsTrackKey, ) -> Result<Option<ResolvedTrackLyrics>, ServiceError>
// L195
pub fn lyric_window_at( lines: &[SyncedLyricLine], position_ms: u64, ) -> (Option<&str>, Option<&str>, Option<&str>, Option<usize>)
// L225
pub fn percent_encode_query(raw: &str) -> String
```

### `crates/halcyon-services/src/news.rs` (165 LOC)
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
// L112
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

### `crates/halcyon-services/src/quick_share.rs` (595 LOC)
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
// L158
pub const fn tcp_port(&self) -> u16 {
  self.tcp_port
}
// L164
pub fn device_name(&self) -> &str
// L169
pub fn set_enabled(&self, enabled: bool)
// L175
pub fn is_enabled(&self) -> bool
// L181
pub fn peers(&self) -> Vec<QuickSharePeer>
// L195
pub fn pending_offers(&self) -> Vec<IncomingShareOffer>
// L205
pub fn active_transfers(&self) -> Vec<QuickShareTransferStatus>
// L214
pub fn respond_to_offer(&self, offer_id: u64, accept: bool) -> bool
// L226
pub fn send_bytes_to_peer( target: SocketAddr, sender_name: &str, file_name: &str, payload: &[u8], ) -> Result<String, ServiceError>
```

### `crates/halcyon-services/src/timers.rs` (245 LOC)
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
// L133
pub fn reset(&mut self)
// L141
pub const fn is_running(&self) -> bool {
  self.running
}
// L147
pub fn label(&self) -> &str
// L153
pub const fn completed_count(&self) -> u32 {
  self.completed_count
}
// L159
pub fn remaining_duration(&self, now: Instant) -> Duration
// L170
pub fn remaining_secs(&self, now: Instant) -> u32
// L182
pub fn progress(&self, now: Instant) -> f32
// L191
pub fn tick(&mut self, now: Instant) -> Option<TimerCompletedEvent>
// L210
pub fn format_mm_ss(total_secs: u32) -> String
```

### `crates/halcyon-services/src/updater.rs` (351 LOC)
```rust
// L13
pub struct SemVer {
  pub major: u32,
  pub minor: u32,
  pub patch: u32,
  pub pre: Option<String>,
}
// L23
pub fn parse(raw: &str) -> Option<Self>
// L73
pub fn is_newer_version(current: &str, candidate_tag: &str) -> bool
// L82
pub struct ReleaseAssetInfo {
  pub name: String,
  pub download_url: String,
  pub size_bytes: u64,
}
// L90
pub struct UpdateCheckReport {
  pub current_version: String,
  pub latest_version: String,
  pub tag_name: String,
  pub release_title: String,
  pub release_notes_excerpt: String,
  pub html_url: String,
  pub published_at: String,
  pub update_available: bool,
  pub setup_installer: Option<ReleaseAssetInfo>,
  pub portable_archive: Option<ReleaseAssetInfo>,
}
// L106
pub fn offline_up_to_date(current_version: &str) -> Self
// L220
pub struct GithubReleaseUpdater {
  http: reqwest::Client,
}
// L232
pub const DEFAULT_REPO: &'static str = "ShadowStriker40/halcyon";
// L235
pub const RELEASES_PAGE_URL: &'static str =
// L240
pub fn new() -> Self
// L250
pub async fn check_latest( &self, repo: &str, current_version: &str, ) -> Result<UpdateCheckReport, ServiceError>
```

### `crates/halcyon-services/src/wallhaven.rs` (263 LOC)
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
// L128
pub async fn download_wallpaper( &self, entry: &WallhavenWallpaperEntry, dest_dir: &Path, ) -> Result<PathBuf, ServiceError>
// L165
pub fn offline_curated_entries() -> Vec<WallhavenWallpaperEntry>
```

### `crates/halcyon-services/src/weather.rs` (369 LOC)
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
// L140
pub fn format_temp(temp_c: f32, use_celsius: bool) -> String
// L152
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
// L167
pub struct WeatherClient {
  http: reqwest::Client,
}
// L174
pub fn new() -> Self
// L184
pub async fn fetch_city_forecast( &self, city: &str, ) -> Result<WeatherForecastSnapshot, ServiceError>
```
