//! Pure-Rust recursive-descent math expression & unit conversion evaluator for the Halcyon Launcher.

use std::f64::consts::{E, PI, TAU};

use serde::{Deserialize, Serialize};

/// Evaluated math or unit-conversion result ready for immediate display and clipboard copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MathEvalResult {
    pub expression: String,
    pub formatted_primary: String,
    pub unit_suffix: Option<String>,
    pub hex_repr: Option<String>,
    pub binary_repr: Option<String>,
    pub raw_value: f64,
}

/// Evaluates a math expression or unit conversion (e.g., `2*pi`, `0xFF + 16`, `100 km to mi`, `32 c to f`).
#[must_use]
pub fn evaluate_math_expression(raw: &str) -> Option<MathEvalResult> {
    let trimmed = raw.trim().strip_prefix('=').unwrap_or(raw).trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(conv) = try_evaluate_unit_conversion(trimmed) {
        return Some(conv);
    }

    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser::new(&tokens);
    let value = parser.parse_expr()?;
    if !parser.is_at_end() || !value.is_finite() {
        return None;
    }

    Some(format_result(trimmed.to_string(), value, None))
}

fn format_result(expression: String, value: f64, unit_suffix: Option<String>) -> MathEvalResult {
    let clean_val = if value.abs() < 1e-12 { 0.0 } else { value };
    let formatted_num = format_number(clean_val);
    let formatted_primary = match &unit_suffix {
        Some(u) => format!("{formatted_num} {u}"),
        None => formatted_num,
    };

    let (hex_repr, binary_repr) = if unit_suffix.is_none()
        && clean_val.fract().abs() < 1e-9
        && clean_val >= 0.0
        && clean_val <= (u64::MAX as f64)
    {
        let n = clean_val.round() as u64;
        let hex = Some(format!("0x{n:X}"));
        let bin = if n <= 0xFFFF_FFFF {
            Some(format!("0b{n:b}"))
        } else {
            None
        };
        (hex, bin)
    } else {
        (None, None)
    };

    MathEvalResult {
        expression,
        formatted_primary,
        unit_suffix,
        hex_repr,
        binary_repr,
        raw_value: clean_val,
    }
}

fn format_number(val: f64) -> String {
    if val == 0.0 {
        return "0".to_string();
    }
    let abs = val.abs();
    if abs >= 1e13 || abs < 1e-7 {
        return format!("{val:.6e}");
    }
    if (val - val.round()).abs() < 1e-9 {
        return format!("{}", val.round() as i64);
    }
    let s = format!("{val:.8}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let bytes = input.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }

        // Base-prefixed integers: 0x..., 0b..., 0o...
        if b == b'0' && i + 2 <= bytes.len() {
            let next = bytes[i + 1].to_ascii_lowercase();
            if next == b'x' || next == b'b' || next == b'o' {
                let radix = match next {
                    b'x' => 16,
                    b'b' => 2,
                    _ => 8,
                };
                i += 2;
                let start = i;
                while i < bytes.len()
                    && (bytes[i] == b'_' || (bytes[i] as char).is_digit(radix))
                {
                    i += 1;
                }
                if i == start {
                    return None;
                }
                let digits: String = input[start..i].chars().filter(|&c| c != '_').collect();
                let parsed = u64::from_str_radix(&digits, radix).ok()?;
                out.push(Token::Number(parsed as f64));
                continue;
            }
        }

        if b.is_ascii_digit() || b == b'.' {
            let start = i;
            let mut has_dot = false;
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_digit() || c == b'_' {
                    i += 1;
                } else if c == b'.' && !has_dot {
                    has_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                let exp_start = i;
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                let digits_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i == digits_start {
                    i = exp_start;
                }
            }
            let num_str: String = input[start..i].chars().filter(|&c| c != '_').collect();
            let num: f64 = num_str.parse().ok()?;
            out.push(Token::Number(num));
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push(Token::Ident(input[start..i].to_ascii_lowercase()));
            continue;
        }

        let tok = match b {
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'*' => Token::Star,
            b'/' => Token::Slash,
            b'%' => Token::Percent,
            b'^' => Token::Caret,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            b',' => Token::Comma,
            _ => return None,
        };
        out.push(tok);
        i += 1;
    }

    Some(out)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    const fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn is_at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn advance(&mut self) -> Option<&'a Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        self.parse_add_sub()
    }

    fn parse_add_sub(&mut self) -> Option<f64> {
        let mut lhs = self.parse_mul_div()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.advance();
                    lhs += self.parse_mul_div()?;
                }
                Token::Minus => {
                    self.advance();
                    lhs -= self.parse_mul_div()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_mul_div(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.advance();
                    lhs *= self.parse_power()?;
                }
                Token::Slash => {
                    self.advance();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.advance();
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                // Implicit multiplication: `2pi`, `3(4+5)`
                Token::LParen | Token::Ident(_) => {
                    lhs *= self.parse_power()?;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.advance();
            let exp = self.parse_power()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.advance();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.advance();
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.advance()? {
            Token::Number(n) => Some(*n),
            Token::LParen => {
                let inner = self.parse_expr()?;
                if !matches!(self.advance(), Some(Token::RParen)) {
                    return None;
                }
                Some(inner)
            }
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.advance();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.advance(), Some(Token::RParen)) {
                        return None;
                    }
                    eval_function(name, &args)
                } else {
                    eval_constant(name)
                }
            }
            _ => None,
        }
    }
}

fn eval_constant(name: &str) -> Option<f64> {
    match name {
        "pi" => Some(PI),
        "tau" => Some(TAU),
        "e" => Some(E),
        "phi" => Some(1.618_033_988_749_895),
        _ => None,
    }
}

fn eval_function(name: &str, args: &[f64]) -> Option<f64> {
    match (name, args) {
        ("sin", [x]) => Some(x.sin()),
        ("cos", [x]) => Some(x.cos()),
        ("tan", [x]) => Some(x.tan()),
        ("asin", [x]) => Some(x.asin()),
        ("acos", [x]) => Some(x.acos()),
        ("atan", [x]) => Some(x.atan()),
        ("sqrt", [x]) if *x >= 0.0 => Some(x.sqrt()),
        ("cbrt", [x]) => Some(x.cbrt()),
        ("abs", [x]) => Some(x.abs()),
        ("floor", [x]) => Some(x.floor()),
        ("ceil", [x]) => Some(x.ceil()),
        ("round", [x]) => Some(x.round()),
        ("ln", [x]) if *x > 0.0 => Some(x.ln()),
        ("log" | "log10", [x]) if *x > 0.0 => Some(x.log10()),
        ("log2", [x]) if *x > 0.0 => Some(x.log2()),
        ("exp", [x]) => Some(x.exp()),
        ("deg", [x]) => Some(x.to_degrees()),
        ("rad", [x]) => Some(x.to_radians()),
        ("min", [a, b]) => Some(a.min(*b)),
        ("max", [a, b]) => Some(a.max(*b)),
        ("pow", [a, b]) => Some(a.powf(*b)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnitDomain {
    Length,
    Mass,
    Data,
    Time,
    UiScale,
    Temperature,
}

fn lookup_unit(raw: &str) -> Option<(UnitDomain, f64, &'static str)> {
    match raw.to_ascii_lowercase().as_str() {
        // Length (base: meters)
        "mm" => Some((UnitDomain::Length, 0.001, "mm")),
        "cm" => Some((UnitDomain::Length, 0.01, "cm")),
        "m" => Some((UnitDomain::Length, 1.0, "m")),
        "km" => Some((UnitDomain::Length, 1000.0, "km")),
        "in" | "inch" | "inches" => Some((UnitDomain::Length, 0.0254, "in")),
        "ft" | "feet" => Some((UnitDomain::Length, 0.3048, "ft")),
        "yd" | "yard" => Some((UnitDomain::Length, 0.9144, "yd")),
        "mi" | "mile" | "miles" => Some((UnitDomain::Length, 1609.344, "mi")),

        // Mass (base: grams)
        "mg" => Some((UnitDomain::Mass, 0.001, "mg")),
        "g" => Some((UnitDomain::Mass, 1.0, "g")),
        "kg" => Some((UnitDomain::Mass, 1000.0, "kg")),
        "oz" => Some((UnitDomain::Mass, 28.349_523_125, "oz")),
        "lb" | "lbs" => Some((UnitDomain::Mass, 453.592_37, "lb")),

        // Data (base: bytes)
        "b" | "byte" | "bytes" => Some((UnitDomain::Data, 1.0, "B")),
        "kb" => Some((UnitDomain::Data, 1_000.0, "KB")),
        "mb" => Some((UnitDomain::Data, 1_000_000.0, "MB")),
        "gb" => Some((UnitDomain::Data, 1_000_000_000.0, "GB")),
        "tb" => Some((UnitDomain::Data, 1_000_000_000_000.0, "TB")),
        "kib" => Some((UnitDomain::Data, 1024.0, "KiB")),
        "mib" => Some((UnitDomain::Data, 1_048_576.0, "MiB")),
        "gib" => Some((UnitDomain::Data, 1_073_741_824.0, "GiB")),
        "tib" => Some((UnitDomain::Data, 1_099_511_627_776.0, "TiB")),

        // Time (base: seconds)
        "ms" => Some((UnitDomain::Time, 0.001, "ms")),
        "s" | "sec" | "secs" => Some((UnitDomain::Time, 1.0, "s")),
        "min" | "mins" => Some((UnitDomain::Time, 60.0, "min")),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some((UnitDomain::Time, 3600.0, "h")),
        "d" | "day" | "days" => Some((UnitDomain::Time, 86_400.0, "d")),

        // UI typography / layout (base: px at 16px root)
        "px" => Some((UnitDomain::UiScale, 1.0, "px")),
        "rem" => Some((UnitDomain::UiScale, 16.0, "rem")),
        "pt" => Some((UnitDomain::UiScale, 96.0 / 72.0, "pt")),

        // Temperature
        "c" | "celsius" => Some((UnitDomain::Temperature, 0.0, "°C")),
        "f" | "fahrenheit" => Some((UnitDomain::Temperature, 1.0, "°F")),
        "k" | "kelvin" => Some((UnitDomain::Temperature, 2.0, "K")),

        _ => None,
    }
}

fn try_evaluate_unit_conversion(input: &str) -> Option<MathEvalResult> {
    let lower = input.to_ascii_lowercase();
    let (left_part, right_unit_str) = if let Some(idx) = lower.rfind(" to ") {
        (input[..idx].trim(), input[idx + 4..].trim())
    } else if let Some(idx) = lower.rfind(" in ") {
        (input[..idx].trim(), input[idx + 4..].trim())
    } else {
        return None;
    };

    let (to_domain, to_factor, to_label) = lookup_unit(right_unit_str)?;

    // Split left part into `<expr> <from_unit>` or `<number><from_unit>`.
    let (expr_str, from_unit_str) = if let Some(space_idx) = left_part.rfind(' ') {
        (left_part[..space_idx].trim(), left_part[space_idx + 1..].trim())
    } else {
        let split_at = left_part.rfind(|c: char| !c.is_ascii_alphabetic())? + 1;
        (left_part[..split_at].trim(), left_part[split_at..].trim())
    };

    let (from_domain, from_factor, _) = lookup_unit(from_unit_str)?;
    if from_domain != to_domain {
        return None;
    }

    let tokens = tokenize(expr_str)?;
    let mut parser = Parser::new(&tokens);
    let base_input = parser.parse_expr()?;
    if !parser.is_at_end() || !base_input.is_finite() {
        return None;
    }

    let converted = if from_domain == UnitDomain::Temperature {
        let celsius = match from_factor as i32 {
            0 => base_input,
            1 => (base_input - 32.0) * (5.0 / 9.0),
            _ => base_input - 273.15,
        };
        match to_factor as i32 {
            0 => celsius,
            1 => celsius * (9.0 / 5.0) + 32.0,
            _ => celsius + 273.15,
        }
    } else {
        (base_input * from_factor) / to_factor
    };

    if !converted.is_finite() {
        return None;
    }

    Some(format_result(
        input.to_string(),
        converted,
        Some(to_label.to_string()),
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_arithmetic_functions_and_base_literals() {
        let r = evaluate_math_expression("= (2 + 3) * 4 ^ 2").unwrap();
        assert_eq!(r.formatted_primary, "80");
        assert_eq!(r.hex_repr.as_deref(), Some("0x50"));
        assert_eq!(r.binary_repr.as_deref(), Some("0b1010000"));

        let hex = evaluate_math_expression("0xFF + 0b101").unwrap();
        assert_eq!(hex.formatted_primary, "260");

        let trig = evaluate_math_expression("sqrt(144) + 2pi").unwrap();
        assert!((trig.raw_value - (12.0 + TAU)).abs() < 1e-6);
    }

    #[test]
    fn evaluates_unit_conversions() {
        let temp = evaluate_math_expression("100 c to f").unwrap();
        assert_eq!(temp.formatted_primary, "212 °F");

        let px = evaluate_math_expression("32px to rem").unwrap();
        assert_eq!(px.formatted_primary, "2 rem");

        let data = evaluate_math_expression("1 gib to mib").unwrap();
        assert_eq!(data.formatted_primary, "1024 MiB");
    }

    #[test]
    fn rejects_division_by_zero_and_plain_words() {
        assert!(evaluate_math_expression("10 / 0").is_none());
        assert!(evaluate_math_expression("firefox").is_none());
    }
}
