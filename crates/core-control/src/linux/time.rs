// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Clock, time zone, language and formats.

use super::tools::{Bus, Object, Settings, ask};
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

const CLOCK: Object = Object(
    Bus::System,
    "org.freedesktop.timedate1",
    "/org/freedesktop/timedate1",
    "org.freedesktop.timedate1",
);
const FORMATS: Settings = Settings("plasma-localerc", &["Formats"]);
const SPOKEN: Settings = Settings("plasma-localerc", &["Translations"]);

/// The parts that can have a format of their own.
const PARTS: [(&str, &str); 4] = [
    ("LC_TIME", "Date and time"),
    ("LC_NUMERIC", "Numbers"),
    ("LC_MONETARY", "Money"),
    ("LC_MEASUREMENT", "Measures"),
];

/// `ta_IN.utf8` as Plasma writes it.
fn locales(said: &str) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = said
        .lines()
        .filter(|l| l.contains('_') && l.to_lowercase().contains("utf"))
        .map(|l| {
            let id = l.replace(".utf8", ".UTF-8");
            let name = title(id.trim_end_matches(".UTF-8"));
            (id, name)
        })
        .collect();
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all.dedup();
    all
}

/// `ta_IN` as "Tamil · India", if the system says so.
fn title(id: &str) -> String {
    let text = std::fs::read(format!("/usr/share/i18n/locales/{id}")).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let get = |key: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(key))?;
        Some(line.trim().trim_matches('"').to_owned()).filter(|v| !v.is_empty())
    };
    match (get("language"), get("territory")) {
        (Some(language), Some(land)) => format!("{language} · {land}"),
        _ => id.to_owned(),
    }
}

pub fn page() -> Result<Page, String> {
    let zones = ask("timedatectl", &["list-timezones"]).unwrap_or_default();
    let zone = CLOCK.text("Timezone");
    let by_itself = CLOCK.is("NTP");
    let now = ask("date", &["+%Y-%m-%d %H:%M"]).unwrap_or_default();
    let mut clock = vec![Row::switch("ntp", "Set by itself", by_itself).note("From the internet")];
    if by_itself {
        clock.push(Row::info("Now", now.trim()));
    } else {
        clock.push(Row::text(
            "time",
            "Date and time",
            now.trim(),
            "2027-01-31 18:30",
        ));
    }
    clock.push(Row::choice(
        "zone",
        "Time zone",
        zone,
        zones.lines().map(|z| (z, z.replace('_', " "))),
    ));
    let known = locales(&ask("locale", &["-a"]).unwrap_or_default());
    let usual = FORMATS.or(
        "LANG",
        &std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".to_owned()),
    );
    let mut region = vec![Row::choice("LANG", "Region", &usual, known.clone())];
    for (key, label) in PARTS {
        let mut offered = vec![(String::new(), "As the region".to_owned())];
        offered.extend(known.clone());
        region.push(Row::choice(key, label, FORMATS.or(key, ""), offered));
    }
    let mut languages: Vec<(String, String)> = Vec::new();
    for (id, _) in &known {
        let id = id.trim_end_matches(".UTF-8");
        let short = id.split('_').next().unwrap_or(id);
        // Only what Plasma has been translated to here.
        let there = |name: &str| {
            std::path::Path::new(&format!("/usr/share/locale/{name}/LC_MESSAGES")).is_dir()
        };
        let name = if there(id) { id } else { short };
        if (there(name) || short == "en") && !languages.iter().any(|l| l.0 == name) {
            languages.push((name.to_owned(), title(id)));
        }
    }
    let spoken = SPOKEN.or("LANGUAGE", "");
    let spoken = spoken.split(':').next().unwrap_or_default().to_owned();
    languages.insert(0, (String::new(), "As the region".to_owned()));
    region.push(Row::choice(
        "LANGUAGE",
        "Language of Plasma",
        spoken,
        languages,
    ));
    Ok(Page {
        sections: vec![
            Section::new("Clock", clock),
            Section::new("Region and language", region)
                .note("Counts from the next sign-in. More languages come with their packages, for example language-pack-ta."),
        ],
        live: false,
    })
}

/// Seconds since 1970, by the clock of this PC.
fn moment(text: &str) -> Result<String, String> {
    let right = "It looks like 2027-01-31 18:30";
    if !text.starts_with(|c: char| c.is_ascii_digit()) || text.len() < 10 {
        return Err(right.to_owned());
    }
    ask("date", &["-d", text, "+%s"])
        .map(|s| format!("{}000000", s.trim()))
        .map_err(|_| right.to_owned())
}

pub fn act(what: &Use) -> Done {
    match what.row {
        "ntp" => drop(CLOCK.call("SetNTP", &["bb", what.value, "true"])?),
        "zone" => drop(CLOCK.call("SetTimezone", &["sb", what.value, "true"])?),
        "time" => drop(CLOCK.call(
            "SetTime",
            &["xbb", &moment(what.value.trim())?, "false", "true"],
        )?),
        "LANGUAGE" if what.value.is_empty() => SPOKEN.remove("LANGUAGE")?,
        "LANGUAGE" => SPOKEN.set("LANGUAGE", what.value)?,
        "LANG" => FORMATS.set("LANG", what.value)?,
        key if PARTS.iter().any(|p| p.0 == key) => {
            if what.value.is_empty() {
                FORMATS.remove(key)?;
            } else {
                FORMATS.set(key, what.value)?;
            }
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_are_named_as_plasma_does() {
        let all = locales("C\nC.utf8\nen_US.utf8\nta_IN\nta_IN.utf8\nPOSIX\n");
        let ids: Vec<&str> = all.iter().map(|l| l.0.as_str()).collect();
        assert_eq!(ids, ["en_US.UTF-8", "ta_IN.UTF-8"]);
        assert_eq!(title("xx_XX"), "xx_XX");
    }

    #[test]
    fn only_a_real_moment_is_set() {
        assert!(moment("tomorrow").is_err());
        assert!(moment("2027-13-45 99:99").is_err());
        assert!(moment("2027-01-31 18:30").unwrap().ends_with("000000"));
    }
}
