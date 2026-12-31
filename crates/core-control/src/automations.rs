// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! "When this happens, do that." What can be done is everything the other
//! pages offer, so nothing has to be written twice.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::system::now;
use crate::used::{Done, Use, done, unknown};
use crate::{Button, Kind, Page, Row, Section};

/// A minute must not be missed.
const EVERY: Duration = Duration::from_secs(10);
/// Between the row, its button and the value.
const BETWEEN: char = '\u{1f}';

const WHENS: [(&str, &str); 9] = [
    ("plugged", "The charger is plugged in"),
    ("unplugged", "The charger is pulled out"),
    ("below", "The battery falls below"),
    ("above", "The battery rises above"),
    ("time", "It is this time"),
    ("wifi", "It connects to this Wi-Fi"),
    ("away", "It leaves this Wi-Fi"),
    ("opens", "This program starts"),
    ("closes", "This program ends"),
];
const DAYS: [(&str, &str); 3] = [
    ("all", "Every day"),
    ("work", "Monday to Friday"),
    ("rest", "Weekend"),
];

/// The pages with something to do on them. Not those that ask for a password
/// each time, and not the screens: a change there wants to be confirmed.
const PAGES: [(&str, &str); 13] = [
    ("sound", "Sound"),
    ("network", "Network"),
    ("bluetooth", "Bluetooth"),
    ("hotspot", "Hotspot"),
    ("battery", "Battery and sleep"),
    ("night", "Night light"),
    ("looks", "Look"),
    ("lock", "Lock screen"),
    ("mouse", "Mouse and touchpad"),
    ("keyboard", "Keyboard"),
    ("windows", "Windows and desktops"),
    ("access", "Accessibility"),
    ("containers", "Containers"),
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Rule {
    id: u64,
    on: bool,
    when: String,
    value: String,
    days: String,
    page: String,
    /// The row, its button and the value.
    deed: String,
    /// The deed in words, since the page may look different later.
    words: String,
}

#[derive(Default)]
struct Book {
    file: Option<PathBuf>,
    rules: Vec<Rule>,
    draft: Rule,
}
static BOOK: Mutex<Option<Book>> = Mutex::new(None);
type Tell = Box<dyn Fn(&str, &str) + Send + Sync>;
static TELL: OnceLock<Tell> = OnceLock::new();

fn with<T>(use_it: impl FnOnce(&mut Book) -> T) -> T {
    let mut book: MutexGuard<Option<Book>> = BOOK.lock().unwrap_or_else(PoisonError::into_inner);
    use_it(book.get_or_insert_with(|| Book {
        draft: Rule {
            when: "plugged".into(),
            days: "all".into(),
            page: "sound".into(),
            ..Rule::default()
        },
        ..Book::default()
    }))
}

fn save(file: &Path, rules: &[Rule]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(rules).map_err(|error| error.to_string())?;
    let new = file.with_extension("new");
    std::fs::write(&new, text)
        .and_then(|()| std::fs::rename(&new, file))
        .map_err(|error| format!("It could not be saved: {error}"))
}

/// Reads the rules and watches from now on. `tell` shows a title and a text.
pub fn start(folder: &Path, tell: impl Fn(&str, &str) + Send + Sync + 'static) {
    let file = folder.join("automations.json");
    let rules = std::fs::read(&file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    with(|book| (book.file, book.rules) = (Some(file), rules));
    if TELL.set(Box::new(tell)).is_err() {
        return;
    }
    std::thread::spawn(|| {
        let mut before = HashMap::new();
        loop {
            let rules: Vec<Rule> =
                with(|book| book.rules.iter().filter(|r| r.on).cloned().collect());
            for rule in due(&rules, &mut before, is_so) {
                std::thread::spawn(move || fire(&rule));
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// Those that became true just now. What is true when it is first looked at did
/// not happen now; what nobody can tell leaves everything as it was.
fn due(
    rules: &[Rule],
    before: &mut HashMap<u64, bool>,
    is_so: impl Fn(&Rule) -> Option<bool>,
) -> Vec<Rule> {
    before.retain(|id, _| rules.iter().any(|r| r.id == *id));
    let mut all = Vec::new();
    for rule in rules {
        let Some(so) = is_so(rule) else { continue };
        if before.insert(rule.id, so) == Some(false) && so {
            all.push(rule.clone());
        }
    }
    all
}

fn is_so(rule: &Rule) -> Option<bool> {
    let value = rule.value.trim();
    let level = || value.parse::<u32>().ok();
    Some(match rule.when.as_str() {
        "plugged" => now::plugged()?,
        "unplugged" => !now::plugged()?,
        "below" => now::battery()? < level()?,
        "above" => now::battery()? > level()?,
        "time" => {
            let (day, time) = now::clock()?;
            time == value && on_day(&rule.days, day)
        }
        "wifi" => now::wifi()? == value,
        "away" => now::wifi()? != value,
        "opens" => now::runs(value)?,
        "closes" => !now::runs(value)?,
        _ => return None,
    })
}

/// Monday is 1.
fn on_day(days: &str, day: u32) -> bool {
    match days {
        "work" => day <= 5,
        "rest" => day > 5,
        _ => true,
    }
}

fn run(rule: &Rule) -> Done {
    let mut parts = rule.deed.splitn(3, BETWEEN);
    let mut next = || parts.next().unwrap_or_default();
    let (row, action, value) = (next(), next(), next());
    crate::act(&rule.page, row, action, value)
}

fn fire(rule: &Rule) {
    let end = run(rule);
    if let Some(tell) = TELL.get() {
        match end {
            Ok(_) => tell(&rule.words, &when_words(rule)),
            Err(why) => tell(&format!("Did not work: {}", rule.words), &why),
        }
    }
}

fn when_words(rule: &Rule) -> String {
    let name = WHENS.iter().find(|w| w.0 == rule.when).map_or("", |w| w.1);
    let value = rule.value.trim();
    match rule.when.as_str() {
        "plugged" | "unplugged" => name.to_owned(),
        "below" | "above" => format!("{name} {value} %"),
        "time" => {
            let days = DAYS.iter().find(|d| d.0 == rule.days).map_or("", |d| d.1);
            format!("{value} · {days}")
        }
        _ => format!("{name}: {value}"),
    }
}

/// `7:5` is 07:05.
fn time(text: &str) -> Option<String> {
    let (hour, minute) = text.trim().split_once([':', '.'])?;
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?);
    (hour < 24 && minute < 60).then(|| format!("{hour:02}:{minute:02}"))
}

/// Everything a page offers that needs no further question.
fn deeds(page: &Page) -> Vec<(String, String)> {
    const NOT: [&str; 11] = [
        "pair", "remove", "forget", "scan", "search", "rename", "ask", "trust", "close", "keep",
        "back",
    ];
    let mut all = Vec::new();
    for row in page.sections.iter().flat_map(|s| &s.rows) {
        if row.id.is_empty() || row.id == "task" {
            continue;
        }
        let mut add = |action: &str, value: &str, words: String| {
            all.push((
                format!("{}{BETWEEN}{action}{BETWEEN}{value}", row.id),
                words,
            ));
        };
        match &row.kind {
            Kind::Switch { .. } => {
                add("", "true", format!("{}: on", row.label));
                add("", "false", format!("{}: off", row.label));
            }
            Kind::Choice { options, .. } if options.len() <= 40 => {
                for option in options.iter().filter(|o| !o.value.is_empty()) {
                    add(
                        "",
                        &option.value,
                        format!("{}: {}", row.label, option.label),
                    );
                }
            }
            Kind::Slider {
                min,
                max,
                step,
                suffix,
                ..
            } => {
                for part in 0..=4 {
                    let at = min + (max - min) * f64::from(part) / 4.0;
                    let at = if *step > 0.0 {
                        min + ((at - min) / step).round() * step
                    } else {
                        at
                    };
                    let text = format!("{}", (at.min(*max) * 1000.0).round() / 1000.0);
                    add("", &text, format!("{}: {text}{suffix}", row.label));
                }
            }
            Kind::Item { buttons, .. } => {
                for button in buttons {
                    if button.ask.is_empty()
                        && button.sure.is_empty()
                        && !NOT.contains(&button.id.as_str())
                    {
                        add(&button.id, "", format!("{}: {}", row.label, button.label));
                    }
                }
            }
            _ => {}
        }
    }
    all
}

pub fn page() -> Result<Page, String> {
    let (rules, draft) = with(|book| (book.rules.clone(), book.draft.clone()));
    let mut sections = Vec::new();
    if !rules.is_empty() {
        let rows = rules
            .iter()
            .map(|r| {
                let turn = if r.on { "Pause" } else { "Go on" };
                let state = if r.on {
                    when_words(r)
                } else {
                    format!("Paused · {}", when_words(r))
                };
                Row::item(
                    format!("rule:{}", r.id),
                    &r.words,
                    "automation",
                    state,
                    r.on,
                    vec![
                        Button::new("try", "Try now"),
                        Button::new("turn", turn),
                        Button::new("remove", "Remove"),
                    ],
                )
            })
            .collect();
        sections.push(Section::new("Yours", rows));
    }
    let mut rows = vec![Row::choice("when", "When", &draft.when, WHENS)];
    match draft.when.as_str() {
        "plugged" | "unplugged" => {}
        "below" | "above" => rows.push(Row::slider(
            "value",
            "Battery",
            draft.value.parse().unwrap_or(20.0),
            [5.0, 100.0, 5.0],
            " %",
        )),
        "time" => {
            rows.push(Row::text("value", "Time", &draft.value, "22:00"));
            rows.push(Row::choice("days", "Days", &draft.days, DAYS));
        }
        "wifi" | "away" => rows.push(Row::text(
            "value",
            "Name of the Wi-Fi",
            &draft.value,
            &now::wifi().unwrap_or_default(),
        )),
        _ => rows.push(
            Row::text("value", "Program", &draft.value, "firefox")
                .note("Its name as on the page Processes"),
        ),
    }
    rows.push(Row::choice("page", "Then change", &draft.page, PAGES));
    match crate::page(&draft.page) {
        Ok(page) => {
            let mut offered = vec![(String::new(), "Choose…".to_owned())];
            offered.extend(deeds(&page));
            rows.push(Row::choice("deed", "What", &draft.deed, offered));
        }
        Err(why) => rows.push(Row::info("What", why)),
    }
    rows.push(Row::item(
        "add",
        "Add this automation",
        "add",
        "",
        false,
        vec![Button::new("add", "Add").main()],
    ));
    sections.push(
        Section::new("A new one", rows)
            .note("Automations work while GlassIsle is open or in the tray"),
    );
    Ok(Page {
        sections,
        live: false,
    })
}

/// The draft, if it is complete.
fn finished(mut draft: Rule) -> Result<Rule, String> {
    draft.value = draft.value.trim().to_owned();
    match draft.when.as_str() {
        "plugged" | "unplugged" => draft.value.clear(),
        "below" | "above" => {
            let level = draft.value.parse::<f64>().unwrap_or(20.0);
            draft.value = format!("{level:.0}");
        }
        "time" => draft.value = time(&draft.value).ok_or("A time looks like 22:00")?,
        _ if draft.value.is_empty() => return Err("It needs a name".to_owned()),
        _ => {}
    }
    if draft.deed.is_empty() {
        return Err("Choose what it has to do".to_owned());
    }
    draft.on = true;
    Ok(draft)
}

pub fn act(what: &Use) -> Done {
    if let Some(id) = what.row.strip_prefix("rule:") {
        let id: u64 = id.parse().unwrap_or(0);
        if what.action == "try" {
            let rule = with(|book| book.rules.iter().find(|r| r.id == id).cloned());
            return rule.map_or_else(unknown, |r| {
                run(&r).map(|said| if said.is_empty() { "Done".into() } else { said })
            });
        }
        return change(|rules| match what.action {
            "turn" => rules
                .iter_mut()
                .filter(|r| r.id == id)
                .for_each(|r| r.on = !r.on),
            "remove" => rules.retain(|r| r.id != id),
            _ => {}
        });
    }
    let value = what.value.to_owned();
    match what.row {
        "when" => with(|book| (book.draft.when, book.draft.value) = (value, String::new())),
        "value" => with(|book| book.draft.value = value),
        "days" => with(|book| book.draft.days = value),
        "page" => with(|book| (book.draft.page, book.draft.deed) = (value, String::new())),
        "deed" => with(|book| book.draft.deed = value),
        "add" => {
            let mut rule = finished(with(|book| book.draft.clone()))?;
            let page = crate::page(&rule.page)?;
            let Some((_, words)) = deeds(&page).into_iter().find(|d| d.0 == rule.deed) else {
                return unknown();
            };
            rule.words = words;
            change(|rules| {
                rule.id = rules.iter().map(|r| r.id).max().unwrap_or(0) + 1;
                rules.push(rule);
            })?;
            with(|book| book.draft.deed.clear());
            return Ok("Added".to_owned());
        }
        _ => return unknown(),
    }
    done()
}

/// Nothing changes if it cannot be saved.
fn change(how: impl FnOnce(&mut Vec<Rule>)) -> Done {
    with(|book| {
        let mut rules = book.rules.clone();
        how(&mut rules);
        let file = book.file.as_ref().ok_or("It could not be saved")?;
        save(file, &rules)?;
        book.rules = rules;
        done()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: u64) -> Rule {
        Rule {
            id,
            ..Rule::default()
        }
    }

    #[test]
    fn it_happens_once_each_time_it_becomes_true() {
        let (rules, mut before) = (vec![rule(1)], HashMap::new());
        let mut look = |so: Option<bool>| due(&rules, &mut before, |_| so).len();
        assert_eq!(look(Some(true)), 0, "it was so before");
        assert_eq!(look(Some(false)), 0);
        assert_eq!(look(None), 0);
        assert_eq!(look(Some(true)), 1);
        assert_eq!(look(Some(true)), 0);
        assert_eq!(look(Some(false)), 0);
        assert_eq!(look(Some(true)), 1);
    }

    #[test]
    fn one_that_was_paused_starts_anew() {
        let mut before = HashMap::from([(1, false)]);
        assert!(due(&[], &mut before, |_| Some(true)).is_empty());
        assert!(due(&[rule(1)], &mut before, |_| Some(true)).is_empty());
    }

    #[test]
    fn times_and_days() {
        assert_eq!(time(" 7:5 ").as_deref(), Some("07:05"));
        assert_eq!(time("22.30").as_deref(), Some("22:30"));
        for bad in ["", "24:00", "7", "7:60", "a:b"] {
            assert_eq!(time(bad), None, "{bad}");
        }
        assert!(on_day("work", 5) && !on_day("work", 6) && on_day("rest", 7) && on_day("all", 1));
    }

    #[test]
    fn only_what_needs_no_question_is_offered() {
        let page = Page {
            sections: vec![Section::new(
                "",
                vec![
                    Row::switch("wifi", "Wi-Fi", true),
                    Row::slider("v", "Volume", 10.0, [0.0, 100.0, 5.0], " %"),
                    Row::item(
                        "home",
                        "Home",
                        "wifi",
                        "",
                        true,
                        vec![
                            Button::new("up", "Connect"),
                            Button::new("join", "Join").ask("Password", true),
                            Button::new("delete", "Delete").sure("Really?"),
                            Button::new("forget", "Forget"),
                        ],
                    ),
                    Row::info("Now", "x"),
                ],
            )],
            live: false,
        };
        let words: Vec<String> = deeds(&page).into_iter().map(|d| d.1).collect();
        assert_eq!(
            words,
            [
                "Wi-Fi: on",
                "Wi-Fi: off",
                "Volume: 0 %",
                "Volume: 25 %",
                "Volume: 50 %",
                "Volume: 75 %",
                "Volume: 100 %",
                "Home: Connect"
            ]
        );
    }

    #[test]
    fn a_draft_has_to_be_complete() {
        let draft = |when: &str, value: &str, deed: &str| {
            finished(Rule {
                when: when.into(),
                value: value.into(),
                deed: deed.into(),
                ..Rule::default()
            })
        };
        assert!(draft("plugged", "", "").is_err());
        assert!(draft("time", "late", "x").is_err());
        assert!(draft("wifi", " ", "x").is_err());
        assert_eq!(draft("time", "9:00", "x").unwrap().value, "09:00");
        assert_eq!(draft("below", "", "x").unwrap().value, "20");
    }

    #[test]
    fn rules_are_kept() {
        let file = std::env::temp_dir().join(format!("automations-{}.json", std::process::id()));
        let rules = vec![Rule {
            words: "Wi-Fi: on".into(),
            ..rule(3)
        }];
        save(&file, &rules).unwrap();
        let read: Vec<Rule> = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        std::fs::remove_file(&file).unwrap();
        assert_eq!(read, rules);
    }
}
