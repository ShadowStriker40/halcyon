//! Searchable Unicode symbol, math operator, arrow, currency, and emoji catalog for Launcher (`:` / `Win+Shift+V`).
//!
//! Note: Structural Halcyon UI chrome strictly uses geometric `VectorIcon`s from `GlyphAtlas` (zero emoji icons).
//! This catalog powers the user-facing symbol & emoji picker that copies the selected glyph to the clipboard.

use serde::{Deserialize, Serialize};

use crate::fuzzy::fuzzy_score;

/// Single searchable Unicode symbol or emoji entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmojiSymbolEntry {
    pub shortcode: &'static str,
    pub glyph: &'static str,
    pub name: &'static str,
    pub category: &'static str,
}

/// Curated Unicode symbol & emoji catalog (arrows, math, typography, status, expressions, objects).
pub const EMOJI_SYMBOL_CATALOG: &[EmojiSymbolEntry] = &[
    // Arrows & Navigation
    EmojiSymbolEntry {
        shortcode: "arrow_right",
        glyph: "→",
        name: "Right Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_left",
        glyph: "←",
        name: "Left Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_up",
        glyph: "↑",
        name: "Up Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_down",
        glyph: "↓",
        name: "Down Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_lr",
        glyph: "↔",
        name: "Left Right Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_double_right",
        glyph: "⇒",
        name: "Double Right Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_return",
        glyph: "↵",
        name: "Return Symbol",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_ne",
        glyph: "↗",
        name: "North East Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_se",
        glyph: "↘",
        name: "South East Arrow",
        category: "Arrows",
    },
    EmojiSymbolEntry {
        shortcode: "arrow_cycle",
        glyph: "↻",
        name: "Clockwise Cycle",
        category: "Arrows",
    },
    // Math & Engineering
    EmojiSymbolEntry {
        shortcode: "pi",
        glyph: "π",
        name: "Greek Small Pi",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "tau",
        glyph: "τ",
        name: "Greek Small Tau",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "lambda",
        glyph: "λ",
        name: "Greek Lambda",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "delta",
        glyph: "Δ",
        name: "Capital Delta",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "sigma",
        glyph: "Σ",
        name: "Summation Sigma",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "omega",
        glyph: "Ω",
        name: "Ohm Omega",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "mu",
        glyph: "μ",
        name: "Micro Mu",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "theta",
        glyph: "θ",
        name: "Greek Theta",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "infinity",
        glyph: "∞",
        name: "Infinity",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "plus_minus",
        glyph: "±",
        name: "Plus Minus",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "approx",
        glyph: "≈",
        name: "Almost Equal",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "not_equal",
        glyph: "≠",
        name: "Not Equal",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "lte",
        glyph: "≤",
        name: "Less Than or Equal",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "gte",
        glyph: "≥",
        name: "Greater Than or Equal",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "multiply",
        glyph: "×",
        name: "Multiplication Sign",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "divide",
        glyph: "÷",
        name: "Division Sign",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "sqrt",
        glyph: "√",
        name: "Square Root",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "integral",
        glyph: "∫",
        name: "Integral",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "degree",
        glyph: "°",
        name: "Degree Sign",
        category: "Math",
    },
    EmojiSymbolEntry {
        shortcode: "celsius",
        glyph: "℃",
        name: "Degree Celsius",
        category: "Math",
    },
    // Typography & Currency
    EmojiSymbolEntry {
        shortcode: "emdash",
        glyph: "—",
        name: "Em Dash",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "endash",
        glyph: "–",
        name: "En Dash",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "ellipsis",
        glyph: "…",
        name: "Horizontal Ellipsis",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "bullet",
        glyph: "•",
        name: "Bullet",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "middot",
        glyph: "·",
        name: "Middle Dot",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "section",
        glyph: "§",
        name: "Section Sign",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "copyright",
        glyph: "©",
        name: "Copyright",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "trademark",
        glyph: "™",
        name: "Trademark",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "registered",
        glyph: "®",
        name: "Registered",
        category: "Typography",
    },
    EmojiSymbolEntry {
        shortcode: "euro",
        glyph: "€",
        name: "Euro Sign",
        category: "Currency",
    },
    EmojiSymbolEntry {
        shortcode: "pound",
        glyph: "£",
        name: "Pound Sterling",
        category: "Currency",
    },
    EmojiSymbolEntry {
        shortcode: "yen",
        glyph: "¥",
        name: "Yen Yuan Sign",
        category: "Currency",
    },
    EmojiSymbolEntry {
        shortcode: "rupee",
        glyph: "₹",
        name: "Indian Rupee",
        category: "Currency",
    },
    EmojiSymbolEntry {
        shortcode: "taka",
        glyph: "৳",
        name: "Bengali Taka",
        category: "Currency",
    },
    EmojiSymbolEntry {
        shortcode: "bitcoin",
        glyph: "₿",
        name: "Bitcoin Sign",
        category: "Currency",
    },
    // Keyboard & Technical
    EmojiSymbolEntry {
        shortcode: "command",
        glyph: "⌘",
        name: "Command Key",
        category: "Tech",
    },
    EmojiSymbolEntry {
        shortcode: "option",
        glyph: "⌥",
        name: "Option Key",
        category: "Tech",
    },
    EmojiSymbolEntry {
        shortcode: "shift",
        glyph: "⇧",
        name: "Shift Key",
        category: "Tech",
    },
    EmojiSymbolEntry {
        shortcode: "control",
        glyph: "⌃",
        name: "Control Key",
        category: "Tech",
    },
    EmojiSymbolEntry {
        shortcode: "check",
        glyph: "✓",
        name: "Check Mark",
        category: "Status",
    },
    EmojiSymbolEntry {
        shortcode: "cross",
        glyph: "✕",
        name: "Multiplication X",
        category: "Status",
    },
    EmojiSymbolEntry {
        shortcode: "star",
        glyph: "★",
        name: "Black Star",
        category: "Status",
    },
    EmojiSymbolEntry {
        shortcode: "star_outline",
        glyph: "☆",
        name: "White Star",
        category: "Status",
    },
    EmojiSymbolEntry {
        shortcode: "diamond",
        glyph: "◆",
        name: "Solid Diamond",
        category: "Status",
    },
    EmojiSymbolEntry {
        shortcode: "sparkle_glyph",
        glyph: "✦",
        name: "Four Pointed Star",
        category: "Status",
    },
    // Expressions & Common Emojis (for pasting into user chats/docs)
    EmojiSymbolEntry {
        shortcode: "smile",
        glyph: "😊",
        name: "Smiling Face",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "grin",
        glyph: "😄",
        name: "Grinning Face",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "joy",
        glyph: "😂",
        name: "Tears of Joy",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "wink",
        glyph: "😉",
        name: "Winking Face",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "thinking",
        glyph: "🤔",
        name: "Thinking Face",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "sunglasses",
        glyph: "😎",
        name: "Cool Sunglasses",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "mindblown",
        glyph: "🤯",
        name: "Exploding Head",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "salute",
        glyph: "🫡",
        name: "Saluting Face",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "thumbsup",
        glyph: "👍",
        name: "Thumbs Up",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "clap",
        glyph: "👏",
        name: "Clapping Hands",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "wave",
        glyph: "👋",
        name: "Waving Hand",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "pray",
        glyph: "🙏",
        name: "Folded Hands",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "fire",
        glyph: "🔥",
        name: "Fire Flame",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "sparkles",
        glyph: "✨",
        name: "Sparkles",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "rocket",
        glyph: "🚀",
        name: "Rocket Launch",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "zap",
        glyph: "⚡",
        name: "High Voltage",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "heart",
        glyph: "❤️",
        name: "Red Heart",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "tada",
        glyph: "🎉",
        name: "Party Popper",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "trophy",
        glyph: "🏆",
        name: "Trophy",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "gem",
        glyph: "💎",
        name: "Gem Stone",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "coffee",
        glyph: "☕",
        name: "Hot Beverage",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "music",
        glyph: "🎵",
        name: "Musical Note",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "headphones",
        glyph: "🎧",
        name: "Headphones",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "laptop",
        glyph: "💻",
        name: "Laptop Computer",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "gear",
        glyph: "⚙️",
        name: "Gear Settings",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "lock",
        glyph: "🔒",
        name: "Locked Padlock",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "bug",
        glyph: "🐛",
        name: "Bug",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "wrench",
        glyph: "🔧",
        name: "Wrench",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "package",
        glyph: "📦",
        name: "Package Box",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "book",
        glyph: "📖",
        name: "Open Book",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "bulb",
        glyph: "💡",
        name: "Light Bulb Idea",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "memo",
        glyph: "📝",
        name: "Memo Note",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "calendar",
        glyph: "📅",
        name: "Calendar",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "clock",
        glyph: "🕒",
        name: "Clock",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "sun",
        glyph: "☀️",
        name: "Sun",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "moon",
        glyph: "🌙",
        name: "Crescent Moon",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "cloud",
        glyph: "☁️",
        name: "Cloud",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "rain",
        glyph: "🌧️",
        name: "Cloud With Rain",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "snowflake",
        glyph: "❄️",
        name: "Snowflake",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "check_green",
        glyph: "✅",
        name: "Check Mark Button",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "warning",
        glyph: "⚠️",
        name: "Warning Sign",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "prohibited",
        glyph: "🚫",
        name: "Prohibited",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "eyes",
        glyph: "👀",
        name: "Eyes Looking",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "100",
        glyph: "💯",
        name: "Hundred Points",
        category: "Emoji",
    },
    EmojiSymbolEntry {
        shortcode: "crab",
        glyph: "🦀",
        name: "Rust Crab Ferris",
        category: "Emoji",
    },
];

/// Searches the Unicode symbol & emoji catalog by shortcode, name, or category.
#[must_use]
pub fn search_emoji_catalog(query: &str, limit: usize) -> Vec<&'static EmojiSymbolEntry> {
    let q = query.trim().strip_prefix(':').unwrap_or(query).trim();
    if q.is_empty() {
        return EMOJI_SYMBOL_CATALOG.iter().take(limit).collect();
    }

    let mut scored: Vec<(i32, &'static EmojiSymbolEntry)> = EMOJI_SYMBOL_CATALOG
        .iter()
        .filter_map(|entry| {
            let best = [
                fuzzy_score(q, entry.shortcode).map(|s| s + 20),
                fuzzy_score(q, entry.name),
                fuzzy_score(q, entry.category).map(|s| s - 15),
            ]
            .into_iter()
            .flatten()
            .max()?;
            Some((best, entry))
        })
        .collect();

    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().take(limit).map(|(_, e)| e).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn searches_shortcodes_and_symbols() {
        let res = search_emoji_catalog(":pi", 5);
        assert!(!res.is_empty());
        assert_eq!(res[0].glyph, "π");

        let arrows = search_emoji_catalog("arrow_right", 5);
        assert_eq!(arrows[0].glyph, "→");
    }
}
