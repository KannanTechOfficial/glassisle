// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What plays where and how loud, and the microphone. Effects of other
//! programs, such as Easy Effects, are left as they are.

use serde_json::Value;

use super::tools::ask;
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section};

fn list(what: &str) -> Vec<Value> {
    ask("pactl", &["--format=json", "list", what])
        .ok()
        .and_then(|said| serde_json::from_str(&said).ok())
        .unwrap_or_default()
}
fn text<'a>(of: &'a Value, key: &str) -> &'a str {
    of[key].as_str().unwrap_or_default()
}
fn percent(of: &Value) -> f64 {
    let all = of["volume"].as_object().into_iter().flatten();
    all.filter_map(|(_, v)| {
        v["value_percent"]
            .as_str()?
            .trim_end_matches('%')
            .parse()
            .ok()
    })
    .fold(0.0, f64::max)
}
/// Not what listens to an output, and not what an effect has put in between.
fn real(of: &Value) -> bool {
    let name = text(of, "name");
    !name.ends_with(".monitor") && !name.starts_with("easyeffects_")
}
fn named(all: &[Value]) -> Vec<(String, String)> {
    all.iter()
        .filter(|v| real(v))
        .map(|v| {
            (
                text(v, "name").to_owned(),
                text(v, "description").to_owned(),
            )
        })
        .collect()
}

pub fn page() -> Result<Page, String> {
    let default = |what: &str| ask("pactl", &[what]).map(|name| name.trim().to_owned());
    let sink = default("get-default-sink").map_err(|_| "PipeWire is not running".to_owned())?;
    let source = default("get-default-source").unwrap_or_default();
    let (sinks, sources) = (list("sinks"), list("sources"));
    let mut sections = Vec::new();
    for (title, all, chosen, kind) in [
        ("Output", &sinks, &sink, "sink"),
        ("Microphone", &sources, &source, "source"),
    ] {
        let Some(now) = all.iter().find(|v| text(v, "name") == chosen) else {
            continue;
        };
        let mut rows = vec![
            Row::choice(kind, "Device", chosen, named(all)),
            Row::slider(
                format!("{kind}-volume"),
                "Volume",
                percent(now),
                [0.0, 100.0, 1.0],
                " %",
            ),
            Row::switch(
                format!("{kind}-mute"),
                "Mute",
                now["mute"].as_bool() == Some(true),
            ),
        ];
        let ports: Vec<_> = now["ports"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| text(p, "availability") != "not available")
            .map(|p| {
                (
                    text(p, "name").to_owned(),
                    text(p, "description").to_owned(),
                )
            })
            .collect();
        if ports.len() > 1 {
            rows.push(Row::choice(
                format!("{kind}-port"),
                "Socket",
                text(now, "active_port"),
                ports,
            ));
        }
        sections.push(Section::new(title, rows));
    }
    let playing = list("sink-inputs");
    let mut rows = Vec::new();
    for v in playing.iter().filter(|v| {
        let id = text(&v["properties"], "application.id");
        !id.contains("easyeffects") && !text(&v["properties"], "application.name").is_empty()
    }) {
        let index = v["index"].as_u64().unwrap_or(0);
        let name = text(&v["properties"], "application.name");
        let at = sinks
            .iter()
            .find(|s| s["index"] == v["sink"])
            .map(|s| text(s, "name"))
            .unwrap_or_default();
        rows.push(Row::slider(
            format!("app-volume:{index}"),
            name,
            percent(v),
            [0.0, 100.0, 1.0],
            " %",
        ));
        let mut places = named(&sinks);
        if !places.iter().any(|(id, _)| id == at) {
            places.insert(0, (at.to_owned(), "As usual".to_owned()));
        }
        rows.push(Row::choice(
            format!("app-place:{index}"),
            format!("{name} plays on"),
            at,
            places,
        ));
    }
    if !rows.is_empty() {
        sections.push(Section::new("Programs", rows));
    }
    let cards: Vec<Row> = list("cards")
        .iter()
        .filter_map(|card| {
            let profiles: Vec<_> = card["profiles"]
                .as_object()?
                .iter()
                .filter(|(_, p)| p["available"].as_bool() != Some(false))
                .map(|(id, p)| (id.clone(), text(p, "description").to_owned()))
                .collect();
            let name = text(&card["properties"], "device.description");
            (profiles.len() > 1).then(|| {
                Row::choice(
                    format!("card:{}", text(card, "name")),
                    name,
                    text(card, "active_profile"),
                    profiles,
                )
            })
        })
        .collect();
    if !cards.is_empty() {
        sections.push(
            Section::new("How devices are used", cards)
                .note("For Bluetooth headphones: better sound, or a microphone"),
        );
    }
    Ok(Page {
        sections,
        live: true,
    })
}

pub fn act(what: &Use) -> Done {
    let (row, id) = what.row.split_once(':').unwrap_or((what.row, ""));
    let level = || what.number().map(|n| format!("{}%", n.clamp(0.0, 100.0)));
    let mute = if what.on() { "1" } else { "0" };
    match row {
        "sink" => ask("pactl", &["set-default-sink", what.value])?,
        "source" => ask("pactl", &["set-default-source", what.value])?,
        "sink-volume" => ask("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &level()?])?,
        "source-volume" => ask(
            "pactl",
            &["set-source-volume", "@DEFAULT_SOURCE@", &level()?],
        )?,
        "sink-mute" => ask("pactl", &["set-sink-mute", "@DEFAULT_SINK@", mute])?,
        "source-mute" => ask("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", mute])?,
        "sink-port" => ask("pactl", &["set-sink-port", "@DEFAULT_SINK@", what.value])?,
        "source-port" => ask(
            "pactl",
            &["set-source-port", "@DEFAULT_SOURCE@", what.value],
        )?,
        "app-volume" => ask("pactl", &["set-sink-input-volume", id, &level()?])?,
        "app-place" => ask("pactl", &["move-sink-input", id, what.value])?,
        "card" => ask("pactl", &["set-card-profile", id, what.value])?,
        _ => return unknown(),
    };
    done()
}
