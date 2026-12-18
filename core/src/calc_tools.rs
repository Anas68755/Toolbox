//! Calc & Time: the safe expression evaluator (AST-equivalent, no eval), the
//! unit conversion tables, date difference / age math and timestamp reports —
//! all matching the original's output formats.

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Utc};

// ─── Safe calculator ─────────────────────────────────────────────────────────

/// Python-style `%g` with 10 significant digits and thousands separators,
/// as used by the calculator's result line.
pub fn format_g(value: f64, significant: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "nan".into()
        } else if value > 0.0 {
            "inf".into()
        } else {
            "-inf".into()
        };
    }
    if value == 0.0 {
        return "0".into();
    }
    let exponent = value.abs().log10().floor();
    let digits = format!("{:.*}", significant.saturating_sub(1), value);
    let mantissa = digits.parse::<f64>().unwrap_or(value);
    let mut body = if exponent < -4.0 || exponent >= significant as f64 {
        // Scientific, like %g: one leading digit, trimmed fraction, e±XX.
        let sci = format!("{:.*e}", significant.saturating_sub(1), value);
        let (m, e) = sci.split_once('e').unwrap_or((sci.as_str(), "+00"));
        let exp: i32 = e.parse().unwrap_or(0);
        let m = trim_zeros(m);
        format!("{m}e{}{:02}", if exp < 0 { "-" } else { "+" }, exp.abs())
    } else {
        let fixed = format!("{:.*}", (significant as i32 - 1 - exponent as i32)
            .clamp(0, significant as i32 + 2) as usize, mantissa);
        trim_zeros(&fixed)
    };
    // Thousands separators on the integer part (only for plain notation).
    if !body.contains('e') && !body.is_empty() && body.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == ',') {
        let (sign, rest) = if let Some(rest) = body.strip_prefix('-') {
            ("-", rest)
        } else {
            ("", body.as_str())
        };
        let (int_part, frac_part) = rest.split_once('.').map_or((rest, ""), |(a, b)| (a, b));
        if int_part.len() > 3 && int_part.chars().all(|c| c.is_ascii_digit()) {
            let mut grouped = String::new();
            for (i, ch) in int_part.chars().enumerate() {
                if i > 0 && (int_part.len() - i) % 3 == 0 {
                    grouped.push(',');
                }
                grouped.push(ch);
            }
            body = format!("{sign}{grouped}{}{frac_part}", if frac_part.is_empty() { "" } else { "." });
        }
    }
    body
}

fn trim_zeros(s: &str) -> String {
    if !s.contains('.') {
        return s.to_string();
    }
    let trimmed = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if trimmed == "-" || trimmed.is_empty() {
        "0".into()
    } else {
        trimmed
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Plus,
    Minus,
    Star,
    Slash,
    FloorDiv,
    Percent,
    Power,
    LParen,
    RParen,
    Comma,
}

fn tokenize(expr: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = expr.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        match ch {
            ' ' | '\t' => i += 1,
            '+' => { tokens.push(Token::Plus); i += 1; }
            '-' => { tokens.push(Token::Minus); i += 1; }
            '*' => {
                if chars.get(i + 1) == Some(&'*') {
                    tokens.push(Token::Power);
                    i += 2;
                } else {
                    tokens.push(Token::Star);
                    i += 1;
                }
            }
            '/' => {
                if chars.get(i + 1) == Some(&'/') {
                    tokens.push(Token::FloorDiv);
                    i += 2;
                } else {
                    tokens.push(Token::Slash);
                    i += 1;
                }
            }
            '%' => { tokens.push(Token::Percent); i += 1; }
            '(' => { tokens.push(Token::LParen); i += 1; }
            ')' => { tokens.push(Token::RParen); i += 1; }
            ',' => { tokens.push(Token::Comma); i += 1; }
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                // Optional exponent: 1e12, 2E-3.
                if chars.get(i) == Some(&'e') || chars.get(i) == Some(&'E') {
                    let mut j = i + 1;
                    if chars.get(j) == Some(&'+') || chars.get(j) == Some(&'-') {
                        j += 1;
                    }
                    if chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
                        while j < chars.len() && chars[j].is_ascii_digit() {
                            j += 1;
                        }
                        i = j;
                    }
                }
                let text: String = chars[start..i].iter().collect();
                let value: f64 = text.parse().map_err(|_| format!("bad number: {text}"))?;
                tokens.push(Token::Number(value));
            }
            _ if ch.is_alphabetic() || ch == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                tokens.push(Token::Name(chars[start..i].iter().collect()));
            }
            other => return Err(format!("unsupported character: {other}")),
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.pos);
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    /// expr := add
    fn parse(&mut self) -> Result<f64, String> {
        let value = self.add()?;
        if self.pos != self.tokens.len() {
            return Err("unexpected trailing input".into());
        }
        Ok(value)
    }

    fn add(&mut self) -> Result<f64, String> {
        let mut left = self.mul()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.pos += 1;
                    left += self.mul()?;
                }
                Some(Token::Minus) => {
                    self.pos += 1;
                    left -= self.mul()?;
                }
                _ => return Ok(left),
            }
        }
    }

    fn mul(&mut self) -> Result<f64, String> {
        let mut left = self.unary()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.pos += 1;
                    left *= self.unary()?;
                }
                Some(Token::Slash) => {
                    self.pos += 1;
                    let right = self.unary()?;
                    if right == 0.0 {
                        return Err("division by zero".into());
                    }
                    left /= right;
                }
                Some(Token::FloorDiv) => {
                    self.pos += 1;
                    let right = self.unary()?;
                    if right == 0.0 {
                        return Err("division by zero".into());
                    }
                    left = (left / right).floor();
                }
                Some(Token::Percent) => {
                    self.pos += 1;
                    let right = self.unary()?;
                    if right == 0.0 {
                        return Err("division by zero".into());
                    }
                    left = left.rem_euclid(right); // Python: sign of the divisor
                }
                _ => return Ok(left),
            }
        }
    }

    /// Python grammar: power := primary ["**" u_expr] (right-associative),
    /// u_expr := power | "-" u_expr — so -2**2 is -(2**2) == -4.
    fn pow(&mut self) -> Result<f64, String> {
        let base = self.primary()?;
        if self.peek() == Some(&Token::Power) {
            self.pos += 1;
            let exponent = self.unary()?;
            if exponent.abs() > 1000.0 || base.abs() > 1e12 {
                return Err("exponent too large".into());
            }
            return Ok(base.powf(exponent));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.unary()
            }
            Some(Token::Minus) => {
                self.pos += 1;
                Ok(-self.unary()?)
            }
            _ => self.pow(),
        }
    }

    fn primary(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Token::Number(value)) => Ok(*value),
            Some(Token::LParen) => {
                let value = self.add()?;
                if self.next() != Some(&Token::RParen) {
                    return Err("missing closing parenthesis".into());
                }
                Ok(value)
            }
            Some(Token::Name(name)) => {
                let name = name.clone();
                if self.peek() == Some(&Token::LParen) {
                    self.pos += 1;
                    let mut args = Vec::new();
                    if self.peek() != Some(&Token::RParen) {
                        loop {
                            args.push(self.add()?);
                            match self.next() {
                                Some(Token::Comma) => continue,
                                Some(Token::RParen) => break,
                                _ => return Err("missing closing parenthesis".into()),
                            }
                        }
                    } else {
                        self.pos += 1;
                    }
                    return call_function(&name, &args);
                }
                match name.as_str() {
                    "pi" => Ok(std::f64::consts::PI),
                    "e" => Ok(std::f64::consts::E),
                    "tau" => Ok(std::f64::consts::TAU),
                    "inf" => Ok(f64::INFINITY),
                    other => Err(format!("unknown name: {other}")),
                }
            }
            _ => Err("unsupported expression".into()),
        }
    }
}

fn call_function(name: &str, args: &[f64]) -> Result<f64, String> {
    let one = |args: &[f64], f: &dyn Fn(f64) -> f64| -> Result<f64, String> {
        if args.len() != 1 {
            return Err(format!("{name}() takes exactly one argument"));
        }
        Ok(f(args[0]))
    };
    match name {
        "sqrt" => one(args, &|v| v.sqrt()),
        "abs" => one(args, &f64::abs),
        "round" => {
            if args.len() == 1 {
                Ok(args[0].round())
            } else if args.len() == 2 {
                let factor = 10f64.powf(args[1]);
                Ok((args[0] * factor).round() / factor)
            } else {
                Err("round() takes 1 or 2 arguments".into())
            }
        }
        "sin" => one(args, &f64::sin),
        "cos" => one(args, &f64::cos),
        "tan" => one(args, &f64::tan),
        "asin" => one(args, &f64::asin),
        "acos" => one(args, &f64::acos),
        "atan" => one(args, &f64::atan),
        "log" => {
            if args.len() == 1 {
                Ok(args[0].ln())
            } else if args.len() == 2 {
                Ok(args[0].log(args[1]))
            } else {
                Err("log() takes 1 or 2 arguments".into())
            }
        }
        "log10" => one(args, &f64::log10),
        "log2" => one(args, &f64::log2),
        "exp" => one(args, &f64::exp),
        "floor" => one(args, &f64::floor),
        "ceil" => one(args, &f64::ceil),
        "pow" => {
            if args.len() != 2 {
                return Err("pow() takes exactly 2 arguments".into());
            }
            if args[1].abs() > 1000.0 || args[0].abs() > 1e12 {
                return Err("exponent too large".into());
            }
            Ok(args[0].powf(args[1]))
        }
        "factorial" => {
            if args.len() != 1 || args[0].fract() != 0.0 || !(0.0..=3000.0).contains(&args[0]) {
                return Err("factorial: argument out of range (0..3000)".into());
            }
            // f64 keeps exact integers up to 2^53; beyond ~170! the result is
            // infinite, which the report then shows as inf.
            let n = args[0] as u32;
            if n > 170 {
                return Ok(f64::INFINITY);
            }
            Ok((1..=n).map(|k| k as f64).product::<f64>())
        }
        "degrees" => one(args, &f64::to_degrees),
        "radians" => one(args, &f64::to_radians),
        "min" => {
            if args.is_empty() {
                Err("min() needs arguments".into())
            } else {
                Ok(args.iter().copied().fold(f64::INFINITY, f64::min))
            }
        }
        "max" => {
            if args.is_empty() {
                Err("max() needs arguments".into())
            } else {
                Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max))
            }
        }
        "hypot" => {
            if args.len() < 2 {
                Err("hypot() needs two or more arguments".into())
            } else {
                Ok(args.iter().map(|v| v * v).sum::<f64>().sqrt())
            }
        }
        other => Err(format!("function not allowed: {other}")),
    }
}

/// The safe calculator: `^` becomes `**`, `×`/`÷` are accepted, everything
/// else is a strict whitelist — like the original's ast-based evaluator.
pub fn calc_eval(expr: &str) -> Result<f64, String> {
    let expr = expr.replace('^', "**").replace('×', "*").replace('÷', "/").trim().to_string();
    if expr.is_empty() {
        return Err("empty expression".into());
    }
    if expr.len() > 500 {
        return Err("expression too long".into());
    }
    let tokens = tokenize(&expr)?;
    let mut parser = Parser { tokens: &tokens, pos: 0 };
    let value = parser.parse()?;
    if value.is_nan() {
        return Err("not a number".into());
    }
    Ok(value)
}

/// The formatted result line: thousands separators, up to 10 digits.
pub fn calc_result(expr: &str) -> Result<String, String> {
    calc_eval(expr).map(|v| format_g(v, 10))
}

// ─── Unit converter ──────────────────────────────────────────────────────────

/// (unit, factor-to-base) pairs in the original's insertion order.
pub const UNITS: [(&str, &[(&str, f64)]); 7] = [
    ("Length", &[("mm", 0.001), ("cm", 0.01), ("m", 1.0), ("km", 1000.0), ("inch", 0.0254),
        ("ft", 0.3048), ("yd", 0.9144), ("mile", 1609.344), ("nmi", 1852.0)]),
    ("Weight", &[("mg", 1e-6), ("g", 0.001), ("kg", 1.0), ("ton", 1000.0), ("oz", 0.028349523125),
        ("lb", 0.45359237), ("stone", 6.35029318)]),
    ("Data", &[("bit", 0.125), ("B", 1.0), ("KB", 1024.0), ("MB", 1024f64 * 1024.0),
        ("GB", 1024f64 * 1024.0 * 1024.0), ("TB", 1024f64 * 1024.0 * 1024.0 * 1024.0),
        ("PB", 1024f64 * 1024.0 * 1024.0 * 1024.0 * 1024.0)]),
    ("Speed", &[("m/s", 1.0), ("km/h", 1.0 / 3.6), ("mph", 0.44704), ("knot", 1852.0 / 3600.0),
        ("ft/s", 0.3048)]),
    ("Time", &[("ms", 0.001), ("s", 1.0), ("min", 60.0), ("h", 3600.0), ("day", 86400.0),
        ("week", 604800.0), ("year", 31557600.0)]),
    ("Area", &[("mm²", 1e-6), ("cm²", 1e-4), ("m²", 1.0), ("km²", 1e6), ("ft²", 0.09290304),
        ("acre", 4046.8564224), ("hectare", 10000.0)]),
    ("Volume", &[("ml", 0.001), ("l", 1.0), ("m³", 1000.0), ("cup", 0.2365882365),
        ("gal(US)", 3.785411784), ("pint", 0.473176473)]),
];

pub const TEMP_UNITS: [&str; 3] = ["°C", "°F", "K"];

/// Temperature is special: not a linear factor table.
pub fn convert_temp(v: f64, src: &str, dst: &str) -> f64 {
    let c = if src == "°C" {
        v
    } else if src == "°F" {
        (v - 32.0) * 5.0 / 9.0
    } else {
        v - 273.15
    };
    if dst == "°C" {
        c
    } else if dst == "°F" {
        c * 9.0 / 5.0 + 32.0
    } else {
        c + 273.15
    }
}

fn g8(v: f64) -> String {
    // Python's f"{v:.8g}".
    if v == 0.0 {
        return "0".into();
    }
    let exponent = v.abs().log10().floor();
    if exponent < -4.0 || exponent >= 8.0 {
        let sci = format!("{:.*e}", 7, v);
        let (m, e) = sci.split_once('e').unwrap();
        let exp: i32 = e.parse().unwrap_or(0);
        format!("{}e{}{:02}", trim_zeros(m), if exp < 0 { "-" } else { "+" }, exp.abs())
    } else {
        let digits = (7 - exponent as i32).clamp(0, 15) as usize;
        trim_zeros(&format!("{:.*}", digits, v))
    }
}

/// The full conversion report: result line + a table of every unit.
pub fn units_convert(category: &str, value: f64, from: &str, to: &str) -> Result<String, String> {
    if category == "Temperature" {
        let res = convert_temp(value, from, to);
        let mut lines = vec![format!(" {} {from}  =  {res:.4} {to}", value), String::new()];
        for unit in TEMP_UNITS {
            lines.push(format!("   {:>12.4} {unit}", convert_temp(value, from, unit)));
        }
        return Ok(lines.join("\n"));
    }
    let table = UNITS.iter()
        .find(|(cat, _)| *cat == category)
        .map(|(_, table)| *table)
        .ok_or_else(|| format!("unknown category: {category}"))?;
    let from_factor = table.iter().find(|(u, _)| *u == from)
        .map(|(_, f)| *f)
        .ok_or_else(|| format!("unknown unit: {from}"))?;
    let to_factor = table.iter().find(|(u, _)| *u == to)
        .map(|(_, f)| *f)
        .ok_or_else(|| format!("unknown unit: {to}"))?;
    let base = value * from_factor;
    let mut lines = vec![
        format!(" {} {from}  =  {} {to}", value, g8(base / to_factor)),
        String::new(),
    ];
    for (unit, factor) in table {
        lines.push(format!("   {:>18} {unit}", g8(base / factor)));
    }
    Ok(lines.join("\n"))
}

// ─── Date & Time ─────────────────────────────────────────────────────────────

/// Days until the next occurrence of the given month/day, safe for Feb 29 in
/// non-leap years (falls back to Feb 28), like the original helper.
pub fn next_birthday_days(birthday: NaiveDate, today: NaiveDate) -> i64 {
    if birthday > today {
        return (birthday - today).num_days();
    }
    let make = |year: i32| -> NaiveDate {
        match NaiveDate::from_ymd_opt(year, birthday.month(), birthday.day()) {
            Some(d) => d,
            None => NaiveDate::from_ymd_opt(year, birthday.month(), 28)
                .unwrap_or_else(|| today.pred_opt().unwrap_or(today)),
        }
    };
    let mut next = make(today.year());
    if next < today {
        next = make(today.year() + 1);
    }
    (next - today).num_days()
}

const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn thousands(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if n < 0 { format!("-{grouped}") } else { grouped }
}

/// The date-difference / age report, formatted exactly like the original.
pub fn date_diff(d1: &str, d2: &str, today: NaiveDate) -> Result<String, String> {
    let parse = |s: &str| -> Result<NaiveDate, String> {
        NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
            .map_err(|_| format!("invalid date: {s}"))
    };
    let (a_raw, b_raw) = (parse(d1)?, parse(d2)?);
    let (a, b) = if a_raw > b_raw { (b_raw, a_raw) } else { (a_raw, b_raw) };
    let days = (b - a).num_days();
    let years = b.year() - a.year() - i32::from((b.month(), b.day()) < (a.month(), a.day()));
    let months = (b.year() - a.year()) * 12 + b.month() as i32 - a.month() as i32
        - i32::from(b.day() < a.day());
    let weekday = |d: NaiveDate| WEEKDAYS[d.weekday().num_days_from_monday() as usize];
    Ok(vec![
        format!(" days     : {}", thousands(days)),
        format!(" weeks    : {} ({} days)", thousands(days / 7), days % 7),
        format!(" months   : {}", thousands(months as i64)),
        format!(" years    : {years}"),
        format!(" hours    : {}", thousands(days * 24)),
        format!(" minutes  : {}", thousands(days * 1440)),
        String::new(),
        format!(" age today       : {years} years"),
        format!(" next birthday   : {} days (from today)", next_birthday_days(a, today)),
        format!(" weekday of d1   : {}", weekday(a)),
        format!(" weekday of d2   : {}", weekday(b)),
        format!(" ISO week d2     : {}", b.iso_week().week()),
    ].join("\n"))
}

/// Seconds → "2d 3h 4m 5s" like the original's `human_time`.
pub fn human_time(seconds: i64) -> String {
    let (days, seconds) = (seconds / 86_400, seconds % 86_400);
    let (hours, seconds) = (seconds / 3_600, seconds % 3_600);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 || days > 0 {
        parts.push(format!("{hours}h"));
    }
    if minutes > 0 || hours > 0 || days > 0 {
        parts.push(format!("{minutes}m"));
    }
    parts.push(format!("{seconds}s"));
    parts.join(" ")
}

/// "mm:ss" or "h:mm:ss" past the hour, like the original's `fmt_mmss`.
pub fn fmt_mmss(seconds: f64) -> String {
    let total = seconds.round().max(0.0) as i64;
    let (h, rem) = (total / 3_600, total % 3_600);
    let (m, s) = (rem / 60, rem % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// The timestamp report: local, UTC, ISO, RFC-style and "ago".
pub fn timestamp_convert(value: f64, now: f64) -> Result<String, String> {
    if !value.is_finite() {
        return Err("bad timestamp".into());
    }
    let v = if value > 1e11 { value / 1000.0 } else { value };
    let secs = v as i64;
    let nanos = ((v - secs as f64) * 1e9) as u32;
    let utc: DateTime<Utc> = Utc.timestamp_opt(secs, nanos)
        .single()
        .ok_or("bad timestamp")?;
    let local = Local.from_utc_datetime(&utc.naive_utc());
    Ok(vec![
        format!(" local : {}", local.format("%Y-%m-%d %H:%M:%S")),
        format!(" UTC   : {}", utc.format("%Y-%m-%d %H:%M:%S")),
        format!(" ISO   : {}", local.format("%Y-%m-%dT%H:%M:%S")),
        format!(" RFC   : {}", local.format("%a, %d %b %Y %H:%M:%S")),
        format!(" ago   : {}", human_time((now - v).abs() as i64)),
    ].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculator_basics_and_precedence() {
        assert_eq!(calc_result("2+3*4").unwrap(), "14");
        assert_eq!(calc_result("2 + 3 * 4").unwrap(), "14");
        assert_eq!(calc_result("-2**2").unwrap(), "-4", "Python binds ** first");
        assert_eq!(calc_result("2**-2").unwrap(), "0.25");
        assert_eq!(calc_result("7//2").unwrap(), "3");
        assert_eq!(calc_result("-7//2").unwrap(), "-4", "floor division");
        assert_eq!(calc_result("7%3").unwrap(), "1");
        assert_eq!(calc_result("-7%3").unwrap(), "2", "Python mod keeps the divisor sign");
        assert_eq!(calc_result("4/2").unwrap(), "2", "true division trims .0");
        assert_eq!(calc_result("(2+3)*4").unwrap(), "20");
        assert_eq!(calc_result("^").is_err(), true);
        assert_eq!(calc_result("2^10").unwrap(), "1,024", "caret means power, thousands grouped");
        assert_eq!(calc_result("2×3÷4").unwrap(), "1.5", "unicode operators accepted");
        assert_eq!(calc_result("pi").unwrap(), "3.141592654");
        assert_eq!(calc_result("sqrt(2)*sqrt(2)").unwrap(), "2");
        assert_eq!(calc_result("round(3.14159, 2)").unwrap(), "3.14");
        assert_eq!(calc_result("factorial(5)").unwrap(), "120");
        assert_eq!(calc_result("factorial(3000)").unwrap(), "inf");
        assert_eq!(calc_result("factorial(3001)").is_err(), true);
        assert_eq!(calc_result("factorial(-1)").is_err(), true);
        assert_eq!(calc_result("min(3, 1, 2)").unwrap(), "1");
        assert_eq!(calc_result("max(3, 1, 2)").unwrap(), "3");
        assert_eq!(calc_result("hypot(3, 4)").unwrap(), "5");
        assert_eq!(calc_result("log(8, 2)").unwrap(), "3");
        assert_eq!(calc_result("floor(2.7)+ceil(2.2)").unwrap(), "5");
        assert_eq!(calc_result("tau").unwrap(), "6.283185307");
        assert_eq!(calc_result("1e12").unwrap(), "1e+12", "%g switches to scientific");
        assert_eq!(calc_result("0.00001").unwrap(), "1e-05");
        assert_eq!(calc_result("1234567.891").unwrap(), "1,234,567.891", "thousands grouped");
        assert_eq!(calc_result("   ").is_err(), true, "empty expression");
        assert_eq!(calc_eval(&"1+1".repeat(300)).is_err(), true, "too long");
        assert_eq!(calc_result("1/0").unwrap_err(), "division by zero");
        assert_eq!(calc_result("__import__('os')").is_err(), true);
        assert_eq!(calc_result("import").is_err(), true, "unknown name");
        assert_eq!(calc_result("eval(1)").unwrap_err(), "function not allowed: eval");
        assert_eq!(calc_result("pow(2, 2000)").unwrap_err(), "exponent too large");
        assert_eq!(calc_result("2**1001").unwrap_err(), "exponent too large");
        assert_eq!(calc_result("2 + ").is_err(), true, "trailing operator");
        assert_eq!(calc_result("sin(0)").unwrap(), "0");
        assert_eq!(calc_result("abs(-5)").unwrap(), "5");
    }

    #[test]
    fn unit_tables_and_reports() {
        assert_eq!(g8(1.0), "1");
        assert_eq!(g8(0.5), "0.5");
        assert_eq!(g8(1e-9), "1e-09");
        let report = units_convert("Length", 1.0, "m", "km").unwrap();
        assert!(report.starts_with(" 1 m  =  0.001 km"), "{report}");
        assert!(report.contains("0.001 km"), "right-aligned table: {report}");
        assert!(report.contains("100 cm"), "{report}");
        assert!(report.contains("0.00062137119 mile"), "{report}");
        assert!(report.contains("39.370079 inch"), "{report}");
        let temp = units_convert("Temperature", 100.0, "°C", "°F").unwrap();
        assert!(temp.contains(" 100 °C  =  212.0000 °F"), "{temp}");
        assert!(temp.contains("373.1500 K"), "boiling point in kelvin: {temp}");
        assert!(units_convert("Data", 1.0, "GB", "MB").unwrap().contains("1024 MB"));
        assert!(units_convert("Speed", 3.6, "km/h", "m/s").unwrap().starts_with(" 3.6 km/h  =  1 m/s"));
        assert!(units_convert("Area", 1.0, "hectare", "m²").unwrap().contains("10000 m²"));
        assert!(units_convert("Volume", 1.0, "l", "cup").unwrap().contains("4.2267528"));
        assert!(units_convert("Weight", 1.0, "kg", "lb").unwrap().contains("2.2046226"));
        assert!(units_convert("Time", 1.0, "week", "day").unwrap().contains("7 day"));
        assert!(units_convert("Nope", 1.0, "m", "km").is_err());
        assert!(units_convert("Length", 1.0, "m", "banana").is_err());
        // Every unit of every table converts both ways.
        for (category, table) in UNITS {
            let (from, _) = table[0];
            let (to, _) = table[table.len() / 2];
            let round = units_convert(category, 2.5, from, to).unwrap();
            assert!(round.contains("= "), "{category}");
        }
    }

    #[test]
    fn date_math_matches_the_original() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let report = date_diff("1990-01-01", "2026-12-15", today).unwrap();
        for part in [
            " days     : 13,497",
            " weeks    : 1,928 (1 days)",
            " months   : 443",
            " years    : 36",
            " hours    : 323,928",
            " minutes  : 19,435,680",
            " age today       : 36 years",
            " weekday of d1   : Monday",
            " weekday of d2   : Tuesday",
            " ISO week d2     : 51",
        ] {
            assert!(report.contains(part), "missing [{part}]\n{report}");
        }
        assert!(report.contains("next birthday"), "{report}");
        // Swapped arguments produce the same diff.
        let swapped = date_diff("2026-12-15", "1990-01-01", today).unwrap();
        assert_eq!(swapped, report);
        // Feb 29 birthday in a non-leap year falls back to Feb 28.
        let feb29 = next_birthday_days(NaiveDate::from_ymd_opt(2000, 2, 29).unwrap(), today);
        assert_eq!(feb29, 75, "2026-12-15 → 2027-02-28");
        let before = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        assert_eq!(next_birthday_days(NaiveDate::from_ymd_opt(2000, 2, 29).unwrap(), before), 27,
            "2026-02-28 is 27 days after 2026-02-01");
        assert!(date_diff("not-a-date", "2026-01-01", today).is_err());
        assert_eq!(human_time(90061), "1d 1h 1m 1s");
        assert_eq!(human_time(59), "59s");
        assert_eq!(human_time(3600), "1h 0m 0s");
        assert_eq!(fmt_mmss(65.4), "01:05");
        assert_eq!(fmt_mmss(3661.0), "1:01:01");
        assert_eq!(fmt_mmss(-5.0), "00:00");
    }

    #[test]
    fn timestamps_format_like_the_original() {
        let now = 1_766_000_000.0;
        let report = timestamp_convert(1_700_000_000.0, now).unwrap();
        assert!(report.contains(" UTC   : 2023-11-14 22:13:20"), "{report}");
        assert!(report.contains(" ISO   : "), "{report}");
        assert!(report.contains(" RFC   : Tue, 14 Nov 2023 22:13:20"), "{report}");
        assert!(report.contains(" ago   : "), "{report}");
        let ms = timestamp_convert(1_700_000_000_500.0, now).unwrap();
        assert!(ms.contains(" UTC   : 2023-11-14 22:13:20"), "millisecond input divided by 1000");
        assert!(timestamp_convert(f64::NAN, now).is_err());
    }
}
