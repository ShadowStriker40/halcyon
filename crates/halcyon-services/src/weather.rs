//! Live Open-Meteo geocoding & weather forecast client (zero API key required) with offline fallback.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::error::ServiceError;

/// Coarse meteorological condition icon classification mapped from WMO weather codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherConditionKind {
    Clear,
    PartlyCloudy,
    Overcast,
    Fog,
    Rain,
    Snow,
    Storm,
}

/// Hourly forecast bucket for the Top Dashboard Weather tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HourlyForecastSlot {
    pub hour_label: String,
    pub temp_c: f32,
    pub condition: WeatherConditionKind,
}

/// Daily forecast bucket (7-day range bar) for the Top Dashboard Weather tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyForecastSlot {
    pub day_label: String,
    pub min_c: f32,
    pub max_c: f32,
    pub condition: WeatherConditionKind,
}

/// Complete weather forecast snapshot rendered on the Bar, Top Dashboard, and Lock Screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

impl WeatherForecastSnapshot {
    /// Deterministic placeholder snapshot shown before the first network fetch succeeds.
    #[must_use]
    pub fn offline_placeholder(city: impl Into<String>) -> Self {
        let city = city.into();
        Self {
            city: if city.trim().is_empty() {
                "Local".to_string()
            } else {
                city
            },
            temp_c: 22.0,
            humidity_percent: 54,
            wind_kmh: 9.0,
            condition_label: "Partly Cloudy".to_string(),
            condition: WeatherConditionKind::PartlyCloudy,
            hourly: vec![
                HourlyForecastSlot {
                    hour_label: "09:00".into(),
                    temp_c: 20.0,
                    condition: WeatherConditionKind::Clear,
                },
                HourlyForecastSlot {
                    hour_label: "12:00".into(),
                    temp_c: 23.0,
                    condition: WeatherConditionKind::PartlyCloudy,
                },
                HourlyForecastSlot {
                    hour_label: "15:00".into(),
                    temp_c: 25.0,
                    condition: WeatherConditionKind::Clear,
                },
                HourlyForecastSlot {
                    hour_label: "18:00".into(),
                    temp_c: 22.0,
                    condition: WeatherConditionKind::PartlyCloudy,
                },
                HourlyForecastSlot {
                    hour_label: "21:00".into(),
                    temp_c: 19.0,
                    condition: WeatherConditionKind::Overcast,
                },
                HourlyForecastSlot {
                    hour_label: "00:00".into(),
                    temp_c: 18.0,
                    condition: WeatherConditionKind::Clear,
                },
            ],
            daily: vec![
                DailyForecastSlot {
                    day_label: "Today".into(),
                    min_c: 17.0,
                    max_c: 25.0,
                    condition: WeatherConditionKind::PartlyCloudy,
                },
                DailyForecastSlot {
                    day_label: "Tomorrow".into(),
                    min_c: 18.0,
                    max_c: 26.0,
                    condition: WeatherConditionKind::Clear,
                },
                DailyForecastSlot {
                    day_label: "Day 3".into(),
                    min_c: 16.0,
                    max_c: 23.0,
                    condition: WeatherConditionKind::Rain,
                },
                DailyForecastSlot {
                    day_label: "Day 4".into(),
                    min_c: 17.0,
                    max_c: 24.0,
                    condition: WeatherConditionKind::PartlyCloudy,
                },
                DailyForecastSlot {
                    day_label: "Day 5".into(),
                    min_c: 18.0,
                    max_c: 27.0,
                    condition: WeatherConditionKind::Clear,
                },
            ],
            fetched_at: Utc::now(),
            is_live: false,
        }
    }

    /// Formats a Celsius temperature according to `use_celsius`.
    #[must_use]
    pub fn format_temp(temp_c: f32, use_celsius: bool) -> String {
        if use_celsius {
            format!("{}°C", temp_c.round() as i32)
        } else {
            let f = temp_c * 9.0 / 5.0 + 32.0;
            format!("{}°F", f.round() as i32)
        }
    }
}

/// Maps a WMO weather interpretation code (`0..=99`) to a display label and icon category.
#[must_use]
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

/// Async Open-Meteo client backed by Windows native SChannel TLS (`reqwest`).
#[derive(Debug, Clone)]
pub struct WeatherClient {
    http: reqwest::Client,
}

impl WeatherClient {
    /// Builds a new weather client with conservative timeouts.
    #[must_use]
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .user_agent("HalcyonShell/0.1")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { http }
    }

    /// Fetches live forecast for `city` (defaults to Dhaka/London coordinates if city is `"auto"` or empty).
    pub async fn fetch_city_forecast(
        &self,
        city: &str,
    ) -> Result<WeatherForecastSnapshot, ServiceError> {
        let query_city = if city.trim().is_empty() || city.eq_ignore_ascii_case("auto") {
            "London"
        } else {
            city.trim()
        };

        let geo_url = "https://geocoding-api.open-meteo.com/v1/search";
        let geo: GeoResponse = self
            .http
            .get(geo_url)
            .query(&[("name", query_city), ("count", "1"), ("language", "en")])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let first = geo
            .results
            .and_then(|mut list| {
                if list.is_empty() {
                    None
                } else {
                    Some(list.remove(0))
                }
            })
            .ok_or_else(|| {
                ServiceError::InvalidResponse(format!("city `{query_city}` not found"))
            })?;

        let forecast_url = "https://api.open-meteo.com/v1/forecast";
        let resp: ForecastResponse = self
            .http
            .get(forecast_url)
            .query(&[
                ("latitude", first.latitude.to_string()),
                ("longitude", first.longitude.to_string()),
                (
                    "current",
                    "temperature_2m,relative_humidity_2m,wind_speed_10m,weather_code".to_string(),
                ),
                ("hourly", "temperature_2m,weather_code".to_string()),
                (
                    "daily",
                    "weather_code,temperature_2m_max,temperature_2m_min".to_string(),
                ),
                ("timezone", "auto".to_string()),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;

        let (cond_label, cond_kind) = map_wmo_code(resp.current.weather_code);
        let mut hourly = Vec::new();
        if let Some(h) = resp.hourly {
            for idx in (0..h.time.len()).step_by(3).take(8) {
                let time_str = h.time.get(idx).map(|s| s.as_str()).unwrap_or("");
                let label = time_str.split('T').nth(1).unwrap_or(time_str).to_string();
                let temp = h
                    .temperature_2m
                    .get(idx)
                    .copied()
                    .unwrap_or(resp.current.temperature_2m);
                let code = h.weather_code.get(idx).copied().unwrap_or(0);
                hourly.push(HourlyForecastSlot {
                    hour_label: label,
                    temp_c: temp,
                    condition: map_wmo_code(code).1,
                });
            }
        }

        let mut daily = Vec::new();
        if let Some(d) = resp.daily {
            for idx in 0..d.time.len().min(7) {
                let day_raw = d.time.get(idx).map(|s| s.as_str()).unwrap_or("");
                let label = if idx == 0 {
                    "Today".to_string()
                } else {
                    day_raw.get(5..).unwrap_or(day_raw).to_string()
                };
                let min_c = d.temperature_2m_min.get(idx).copied().unwrap_or(15.0);
                let max_c = d.temperature_2m_max.get(idx).copied().unwrap_or(24.0);
                let code = d.weather_code.get(idx).copied().unwrap_or(0);
                daily.push(DailyForecastSlot {
                    day_label: label,
                    min_c,
                    max_c,
                    condition: map_wmo_code(code).1,
                });
            }
        }

        debug!(
            city = %first.name,
            temp_c = resp.current.temperature_2m,
            "fetched live Open-Meteo weather forecast"
        );

        Ok(WeatherForecastSnapshot {
            city: first.name,
            temp_c: resp.current.temperature_2m,
            humidity_percent: resp.current.relative_humidity_2m.round().clamp(0.0, 100.0) as u8,
            wind_kmh: resp.current.wind_speed_10m,
            condition_label: cond_label.to_string(),
            condition: cond_kind,
            hourly,
            daily,
            fetched_at: Utc::now(),
            is_live: true,
        })
    }
}

impl Default for WeatherClient {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct GeoResponse {
    results: Option<Vec<GeoItem>>,
}

#[derive(Debug, Deserialize)]
struct GeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Deserialize)]
struct ForecastResponse {
    current: CurrentBlock,
    hourly: Option<HourlyBlock>,
    daily: Option<DailyBlock>,
}

#[derive(Debug, Deserialize)]
struct CurrentBlock {
    temperature_2m: f32,
    relative_humidity_2m: f32,
    wind_speed_10m: f32,
    weather_code: u32,
}

#[derive(Debug, Deserialize)]
struct HourlyBlock {
    time: Vec<String>,
    temperature_2m: Vec<f32>,
    weather_code: Vec<u32>,
}

#[derive(Debug, Deserialize)]
struct DailyBlock {
    time: Vec<String>,
    weather_code: Vec<u32>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn wmo_codes_and_temperature_formatting_are_consistent() {
        assert_eq!(map_wmo_code(0), ("Clear Sky", WeatherConditionKind::Clear));
        assert_eq!(map_wmo_code(63), ("Rain", WeatherConditionKind::Rain));
        assert_eq!(
            map_wmo_code(95),
            ("Thunderstorm", WeatherConditionKind::Storm)
        );
        assert_eq!(WeatherForecastSnapshot::format_temp(25.0, true), "25°C");
        assert_eq!(WeatherForecastSnapshot::format_temp(25.0, false), "77°F");
    }
}
