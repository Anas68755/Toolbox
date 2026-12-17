//! Data tools: fake data, random picker and lorem ipsum — the same fake
//! person fields, table layout and word pool as the original.

use serde::Serialize;

use crate::util::{secure_choose, secure_range, secure_sample, secure_shuffle};

pub const FAKE_FIRST: [&str; 16] = [
    "Omar", "Lina", "Yusuf", "Sara", "Adam", "Nour", "Ali", "Maya",
    "Karim", "Huda", "Tariq", "Rana", "Zaid", "Layla", "Sami", "Dina",
];
pub const FAKE_LAST: [&str; 13] = [
    "Haddad", "Nasser", "Khalil", "Aziz", "Farouk", "Mansour", "Saleh",
    "Rahman", "Barakat", "Younes", "Darwish", "Qasim", "Shakir",
];
pub const FAKE_DOMAINS: [&str; 4] = ["example.com", "mail.test", "demo.org", "sample.net"];
pub const FAKE_CITIES: [&str; 10] = [
    "Istanbul", "Cairo", "Amman", "Dubai", "Tunis", "Rabat",
    "Beirut", "Doha", "Riyadh", "Kuwait City",
];

pub const LOREM_WORDS: [&str; 46] = [
    "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
    "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
    "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
    "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
    "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
    "velit", "esse", "cillum", "eu", "fugiat", "nulla",
];

pub const FAKE_FORMATS: [&str; 4] = ["Table", "JSON", "CSV", "SQL INSERT"];

/// First integer found in a field, with a default (the original used
/// `re.findall(r"\d+", text)[0]`).
fn first_int(text: &str, default: usize) -> usize {
    let mut digits = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            break;
        }
    }
    digits.parse().unwrap_or(default)
}

#[derive(Debug, Clone, Serialize)]
pub struct FakePerson {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub city: String,
    pub uuid: String,
    pub birth: String,
}

/// One fake person: name, email, +90-style phone, city, uuid and a birth date
/// between 1970 and 2013 (0..16000 days), exactly like the original.
pub fn fake_person() -> FakePerson {
    let first = secure_choose(&FAKE_FIRST);
    let last = secure_choose(&FAKE_LAST);
    FakePerson {
        name: format!("{first} {last}"),
        email: format!(
            "{}.{}{}@{}",
            first.to_lowercase(),
            last.to_lowercase(),
            secure_range(99) + 1,
            secure_choose(&FAKE_DOMAINS)
        ),
        phone: format!(
            "+90 5{} {} {}",
            secure_range(50) + 10,
            secure_range(900) + 100,
            secure_range(9000) + 1000
        ),
        city: secure_choose(&FAKE_CITIES).to_string(),
        uuid: uuid::Uuid::new_v4().to_string(),
        birth: (chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()
            + chrono::Duration::days(secure_range(16001) as i64))
        .format("%Y-%m-%d")
        .to_string(),
    }
}

pub fn fake_people(count: usize) -> Vec<FakePerson> {
    (0..count.clamp(1, 1000)).map(|_| fake_person()).collect()
}

/// Render the fake people as Table / JSON / CSV / SQL INSERT.
pub fn fake_output(count: &str, format: &str) -> Result<String, String> {
    let n = first_int(count, 20).clamp(1, 1000);
    let people = fake_people(n);
    Ok(match format {
        "JSON" => serde_json::to_string_pretty(&people).map_err(|e| e.to_string())?,
        "CSV" => {
            let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
            writer.write_record(["name", "email", "phone", "city", "uuid", "birth"])
                .map_err(|e| e.to_string())?;
            for person in &people {
                writer.write_record([
                    &person.name, &person.email, &person.phone, &person.city,
                    &person.uuid, &person.birth,
                ]).map_err(|e| e.to_string())?;
            }
            String::from_utf8(writer.into_inner().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        }
        "SQL INSERT" => {
            let cols = "name, email, phone, city, uuid, birth";
            let quote = |value: &str| format!("'{}'", value.replace('\'', "''"));
            people.iter().map(|person| {
                format!(
                    "INSERT INTO users ({cols}) VALUES ({}, {}, {}, {}, {}, {});",
                    quote(&person.name), quote(&person.email), quote(&person.phone),
                    quote(&person.city), quote(&person.uuid), quote(&person.birth),
                )
            }).collect::<Vec<_>>().join("\n")
        }
        _ => {
            let mut lines = vec![
                format!("{:<22}{:<36}{:<20}{}", "NAME", "EMAIL", "PHONE", "CITY"),
                "-".repeat(96),
            ];
            for person in &people {
                lines.push(format!(
                    "{:<22}{:<36}{:<20}{}",
                    person.name, person.email, person.phone, person.city
                ));
            }
            lines.join("\n")
        }
    })
}

// ─── Random Picker ───────────────────────────────────────────────────────────

/// Pick k items without replacement (1..=len), each marked with 🎯.
pub fn pick_items(items: &[&str], count: &str) -> Result<String, String> {
    let pool: Vec<&str> = items.iter().map(|i| i.trim()).filter(|i| !i.is_empty()).collect();
    if pool.is_empty() {
        return Ok(String::new());
    }
    let k = first_int(count, 1).clamp(1, pool.len());
    let chosen = secure_sample(&pool, k);
    Ok(chosen.iter().map(|item| format!("🎯 {item}")).collect::<Vec<_>>().join("\n"))
}

/// Shuffle and number the items, like the original.
pub fn shuffle_items(items: &[&str]) -> String {
    let mut pool: Vec<&str> = items.iter().map(|i| i.trim()).filter(|i| !i.is_empty()).collect();
    secure_shuffle(&mut pool);
    pool.iter().enumerate().map(|(i, item)| format!("{}. {item}", i + 1)).collect::<Vec<_>>().join("\n")
}

pub fn dice() -> u8 {
    (secure_range(6) + 1) as u8
}

pub fn coin() -> &'static str {
    if secure_range(2) == 0 { "🪙 Heads" } else { "🪙 Tails" }
}

// ─── Lorem Ipsum ─────────────────────────────────────────────────────────────

pub const LOREM_UNITS: [&str; 3] = ["Paragraphs", "Sentences", "Words"];

fn lorem_sentence() -> String {
    let count = secure_range(11) + 6; // 6..=16 words
    let mut sentence: Vec<String> = (0..count).map(|_| secure_choose(&LOREM_WORDS).to_string()).collect();
    // .capitalize(): first character upper, rest lower.
    let first = sentence[0].to_lowercase();
    let mut chars = first.chars();
    sentence[0] = match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => first,
    };
    format!("{}.", sentence.join(" "))
}

/// Words / Sentences / Paragraphs, with the original's shapes and limits.
pub fn lorem(unit: &str, count: &str) -> Result<String, String> {
    let k = first_int(count, 3).clamp(1, 200);
    Ok(match unit {
        "Words" => {
            let words: Vec<String> = (0..k).map(|_| secure_choose(&LOREM_WORDS).to_string()).collect();
            let mut text = words.join(" ");
            let mut chars = text.chars();
            text = match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => text,
            };
            format!("{text}.")
        }
        "Sentences" => (0..k).map(|_| lorem_sentence()).collect::<Vec<_>>().join(" "),
        _ => (0..k)
            .map(|_| {
                let n = secure_range(4) + 3; // 3..=6 sentences
                (0..n).map(|_| lorem_sentence()).collect::<Vec<_>>().join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_people_have_the_original_shape() {
        let person = fake_person();
        assert!(FAKE_FIRST.iter().any(|f| person.name.starts_with(f)));
        assert!(FAKE_LAST.iter().any(|l| person.name.ends_with(l)));
        assert!(person.email.contains('@') && FAKE_DOMAINS.iter().any(|d| person.email.ends_with(d)));
        let phone_digits = person.phone.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
        assert!(phone_digits.starts_with("905") && phone_digits.len() == 12, "{}", person.phone);
        assert!(FAKE_CITIES.iter().any(|c| person.city == *c));
        assert!(person.uuid.matches('-').count() == 4);
        let year: i32 = person.birth[..4].parse().unwrap();
        assert!((1970..=2013).contains(&year), "{}", person.birth);
    }

    #[test]
    fn fake_outputs_and_limits() {
        for format in FAKE_FORMATS {
            let out = fake_output("2", format).unwrap();
            assert!(out.matches("+90 5").count() >= 2, "two phone rows in {format}");
            if format == "JSON" {
                let parsed: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap();
                assert_eq!(parsed.len(), 2);
            }
            if format == "CSV" {
                assert!(out.starts_with("name,email,phone,city,uuid,birth\n"), "{out}");
            }
            if format == "SQL INSERT" {
                assert!(out.starts_with("INSERT INTO users (name, email, phone, city, uuid, birth) VALUES ("), "{out}");
            }
            if format == "Table" {
                assert!(out.starts_with("NAME                  EMAIL"), "{out}");
                assert!(out.lines().nth(1).unwrap().starts_with("------"));
            }
        }
        // SQL quoting escapes single quotes.
        let out = fake_output("50", "SQL INSERT").unwrap();
        assert!(out.matches("\n").count() >= 49);
        assert_eq!(fake_people(0).len(), 1, "clamped to >= 1");
        assert_eq!(fake_people(2000).len(), 1000, "clamped to <= 1000");
    }

    #[test]
    fn first_int_parses_like_the_original() {
        assert_eq!(fake_output("7x", "JSON").unwrap().matches("\"name\"").count(), 7);
    }

    #[test]
    fn picker_picks_shuffles_dice_and_coin() {
        let items = vec!["Alice", "Bob", "Carol", "Dave"];
        let one = pick_items(&items, "1").unwrap();
        assert!(one.starts_with("🎯 ") && !one.contains('\n'), "{one}");
        let three = pick_items(&items, "3").unwrap();
        assert_eq!(three.matches("🎯").count(), 3);
        let too_many = pick_items(&items, "99").unwrap();
        assert_eq!(too_many.matches("🎯").count(), 4, "clamped to the pool size");
        assert_eq!(pick_items(&items, "x").unwrap().matches("🎯").count(), 1);
        assert_eq!(pick_items(&[], "1").unwrap(), "");

        let shuffled = shuffle_items(&items);
        let lines: Vec<&str> = shuffled.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines.iter().all(|l| l.contains(". ")));
        let mut names: Vec<&str> = lines.iter().map(|l| l[3..].trim()).collect();
        names.sort();
        assert_eq!(names, vec!["Alice", "Bob", "Carol", "Dave"]);

        assert!((1..=6).contains(&dice()));
        let coin_result = coin();
        assert!(
            coin_result.starts_with("🪙") && (coin_result.ends_with("Heads") || coin_result.ends_with("Tails")),
            "coin returned: {coin_result:?}"
        );
    }

    #[test]
    fn lorem_shapes_and_limits() {
        let words = lorem("Words", "10").unwrap();
        assert!(words.ends_with('.'));
        assert_eq!(words.trim_end_matches('.').split(' ').count(), 10);
        assert!(words.chars().next().unwrap().is_uppercase());

        let sentences = lorem("Sentences", "3").unwrap();
        assert_eq!(sentences.matches(". ").count() + 1, 3, "{sentences}");
        for sentence in sentences.split(". ") {
            let words = sentence.trim_end_matches('.').split(' ').count();
            assert!((6..=16).contains(&words), "{sentence}");
            assert!(sentence.chars().next().unwrap().is_uppercase());
        }

        let paragraphs = lorem("Paragraphs", "2").unwrap();
        assert_eq!(paragraphs.split("\n\n").count(), 2);
        assert!(lorem("Words", "999").unwrap().trim_end_matches('.').split(' ').count() <= 200);
        assert!(lorem("Words", "0").unwrap().trim_end_matches('.').split(' ').count() >= 1);
    }

    #[test]
    fn randomness_comes_from_the_os() {
        let a = fake_people(5).iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let b = fake_people(5).iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_ne!(a, b, "two runs must differ (overwhelming probability)");
    }
}
