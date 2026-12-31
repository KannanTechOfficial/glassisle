// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Size, place and turn of every screen. A change that leaves the screen dark
//! goes back by itself.

use serde_json::Value;

use super::tools::ask;
use super::{Done, Use, done, unknown};
use crate::{Page, Row, Section, trial};

#[derive(Debug, Clone, PartialEq)]
struct Mode {
    id: String,
    size: (i64, i64),
    rate: f64,
}

#[derive(Debug, Clone, PartialEq)]
struct Screen {
    name: String,
    on: bool,
    mode: String,
    modes: Vec<Mode>,
    scale: f64,
    rotation: i64,
    at: (i64, i64),
    priority: i64,
    vrr: i64,
}

const TURNS: [(i64, &str, &str); 4] = [
    (1, "none", "Not turned"),
    (2, "left", "To the left"),
    (4, "inverted", "Upside down"),
    (8, "right", "To the right"),
];

fn read(said: &str) -> Vec<Screen> {
    let all: Value = serde_json::from_str(said).unwrap_or_default();
    let number = |v: &Value| v.as_i64().unwrap_or(0);
    all["outputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["connected"].as_bool() == Some(true))
        .map(|o| Screen {
            name: o["name"].as_str().unwrap_or_default().to_owned(),
            on: o["enabled"].as_bool() == Some(true),
            mode: o["currentModeId"].as_str().unwrap_or_default().to_owned(),
            modes: o["modes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| Mode {
                    id: m["id"].as_str().unwrap_or_default().to_owned(),
                    size: (number(&m["size"]["width"]), number(&m["size"]["height"])),
                    rate: m["refreshRate"].as_f64().unwrap_or(0.0),
                })
                .collect(),
            scale: o["scale"].as_f64().unwrap_or(1.0),
            rotation: number(&o["rotation"]),
            at: (number(&o["pos"]["x"]), number(&o["pos"]["y"])),
            priority: number(&o["priority"]),
            vrr: o["vrrPolicy"].as_i64().unwrap_or(-1),
        })
        .collect()
}

impl Screen {
    fn now(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.id == self.mode)
    }
    fn turn(&self) -> &'static str {
        let known = TURNS.iter().find(|t| t.0 == self.rotation);
        known.map_or("none", |t| t.1)
    }
    /// As wide and high as it is on the desktop.
    fn room(&self) -> (i64, i64) {
        let (w, h) = self.now().map_or((0, 0), |m| m.size);
        let (w, h) = if [2, 8].contains(&self.rotation) {
            (h, w)
        } else {
            (w, h)
        };
        let small = |n: i64| (n as f64 / self.scale).round() as i64;
        (small(w), small(h))
    }
    /// What brings it back to how it is.
    fn whole(&self) -> Vec<String> {
        let name = &self.name;
        if !self.on {
            return vec![format!("output.{name}.disable")];
        }
        vec![
            format!("output.{name}.enable"),
            format!("output.{name}.mode.{}", self.mode),
            format!("output.{name}.scale.{}", self.scale),
            format!("output.{name}.rotation.{}", self.turn()),
            format!("output.{name}.position.{},{}", self.at.0, self.at.1),
            format!("output.{name}.priority.{}", self.priority.max(1)),
        ]
    }
}

fn screens() -> Result<Vec<Screen>, String> {
    let said = ask("kscreen-doctor", &["-j"])?;
    let all = read(&said);
    if all.is_empty() {
        return Err("No screen was found".to_owned());
    }
    Ok(all)
}

/// The sizes, the largest first, each once.
fn sizes(screen: &Screen) -> Vec<(i64, i64)> {
    let mut all: Vec<_> = screen.modes.iter().map(|m| m.size).collect();
    all.sort_by_key(|(w, h)| std::cmp::Reverse((w * h, *w)));
    all.dedup();
    all
}

pub fn page() -> Result<Page, String> {
    let all = screens()?;
    let mut sections: Vec<Section> = trial::section().into_iter().collect();
    let several = all.len() > 1;
    let first = all
        .iter()
        .filter(|s| s.on)
        .min_by_key(|s| s.priority.max(1));
    for s in &all {
        let id = |what: &str| format!("{what}:{}", s.name);
        let mut rows = Vec::new();
        if several {
            rows.push(Row::switch(id("on"), "Use this screen", s.on));
        }
        if s.on {
            let is_first = first.is_some_and(|f| f.name == s.name);
            if several {
                rows.push(Row::switch(id("first"), "Main screen", is_first));
            }
            let size = s.now().map_or((0, 0), |m| m.size);
            let named = |(w, h): (i64, i64)| (format!("{w}x{h}"), format!("{w} × {h}"));
            rows.push(Row::choice(
                id("size"),
                "Resolution",
                named(size).0,
                sizes(s).into_iter().map(named),
            ));
            let mut rates: Vec<&Mode> = s.modes.iter().filter(|m| m.size == size).collect();
            rates.sort_by(|a, b| b.rate.total_cmp(&a.rate));
            rows.push(Row::choice(
                id("rate"),
                "Refresh rate",
                &s.mode,
                rates
                    .iter()
                    .map(|m| (m.id.clone(), format!("{:.0} Hz", m.rate))),
            ));
            let scales = [100, 110, 120, 125, 135, 150, 175, 200, 225, 250, 300];
            rows.push(Row::choice(
                id("scale"),
                "Size of everything",
                format!("{:.0}", s.scale * 100.0),
                scales.map(|n| (n.to_string(), format!("{n} %"))),
            ));
            rows.push(Row::choice(
                id("turn"),
                "Turned",
                s.turn(),
                TURNS.map(|t| (t.1, t.2)),
            ));
            if s.vrr >= 0 {
                let ways = [("0", "Never"), ("2", "By itself"), ("1", "Always")];
                rows.push(
                    Row::choice(id("vrr"), "Adaptive sync", s.vrr.to_string(), ways)
                        .note("The screen waits for games, if it can"),
                );
            }
            if let Some(f) = first.filter(|f| f.name != s.name) {
                let sides = [
                    ("right", "Right of the main one"),
                    ("left", "Left of it"),
                    ("above", "Above it"),
                    ("below", "Below it"),
                ];
                rows.push(Row::choice(id("side"), "Place", side(f, s), sides));
            }
        }
        sections.push(Section::new(&s.name, rows));
    }
    Ok(Page {
        sections,
        live: trial::runs(),
    })
}

fn side(first: &Screen, other: &Screen) -> &'static str {
    let (w, h) = first.room();
    let (x, y) = (other.at.0 - first.at.0, other.at.1 - first.at.1);
    match () {
        () if x >= w => "right",
        () if x < 0 && x.abs() >= other.room().0 => "left",
        () if y >= h => "below",
        () => "above",
    }
}

/// Where the other one is on that side. No place may be below zero.
fn beside(first: &Screen, other: &Screen, side: &str) -> [(i64, i64); 2] {
    let ((fw, fh), (ow, oh)) = (first.room(), other.room());
    match side {
        "left" => [(ow, 0), (0, 0)],
        "above" => [(0, oh), (0, 0)],
        "below" => [(0, 0), (0, fh)],
        _ => [(0, 0), (fw, 0)],
    }
}

fn apply(orders: &[String]) -> Result<(), String> {
    let orders: Vec<&str> = orders.iter().map(String::as_str).collect();
    ask("kscreen-doctor", &orders).map(drop)
}

/// Does it, and goes back unless somebody says that it is good.
fn try_out(all: &[Screen], orders: &[String]) -> Done {
    let before: Vec<String> = all.iter().flat_map(Screen::whole).collect();
    apply(orders)?;
    trial::start(move || apply(&before));
    done()
}

pub fn act(what: &Use) -> Done {
    if what.row == "trial" {
        trial::answer(what.action)?;
        return done();
    }
    let all = screens()?;
    let Some((kind, name)) = what.row.split_once(':') else {
        return unknown();
    };
    let Some(s) = all.iter().find(|s| s.name == name) else {
        return unknown();
    };
    let set = |key: &str, value: &str| vec![format!("output.{name}.{key}.{value}")];
    let orders = match kind {
        "on" if what.on() => vec![format!("output.{name}.enable")],
        "on" if all.iter().filter(|s| s.on).count() < 2 => {
            return Err("One screen has to stay on".to_owned());
        }
        "on" => vec![format!("output.{name}.disable")],
        "first" => {
            let mut others = 1;
            all.iter()
                .filter(|o| o.on)
                .map(|o| {
                    let place = if o.name == name {
                        1
                    } else {
                        others += 1;
                        others
                    };
                    format!("output.{}.priority.{place}", o.name)
                })
                .collect()
        }
        "size" => {
            let found = s
                .modes
                .iter()
                .filter(|m| format!("{}x{}", m.size.0, m.size.1) == what.value)
                .max_by(|a, b| a.rate.total_cmp(&b.rate));
            let Some(mode) = found else { return unknown() };
            set("mode", &mode.id)
        }
        "rate" => set("mode", what.value),
        "scale" => set(
            "scale",
            &(what.number()?.clamp(50.0, 300.0) / 100.0).to_string(),
        ),
        "turn" => set("rotation", what.value),
        "vrr" => {
            let way = match what.value {
                "0" => "never",
                "1" => "always",
                _ => "automatic",
            };
            apply(&set("vrrpolicy", way))?;
            return done();
        }
        "side" => {
            let first = all
                .iter()
                .filter(|o| o.on)
                .min_by_key(|o| o.priority.max(1));
            let Some(first) = first else { return unknown() };
            let [f, o] = beside(first, s, what.value);
            vec![
                format!("output.{}.position.{},{}", first.name, f.0, f.1),
                format!("output.{name}.position.{},{}", o.0, o.1),
            ]
        }
        _ => return unknown(),
    };
    try_out(&all, &orders)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &str = r#"{"outputs":[
        {"name":"eDP-1","connected":true,"enabled":true,"currentModeId":"1","scale":1,"rotation":1,"pos":{"x":0,"y":0},"priority":1,"vrrPolicy":2,
         "modes":[{"id":"1","refreshRate":120.0,"size":{"width":1920,"height":1080}},{"id":"2","refreshRate":60.0,"size":{"width":1920,"height":1080}},{"id":"3","refreshRate":60.0,"size":{"width":1280,"height":720}}]},
        {"name":"HDMI-1","connected":true,"enabled":true,"currentModeId":"9","scale":2,"rotation":2,"pos":{"x":1920,"y":0},"priority":2,
         "modes":[{"id":"9","refreshRate":60.0,"size":{"width":3840,"height":2160}}]},
        {"name":"DP-1","connected":false}]}"#;

    #[test]
    fn screens_are_read_as_they_stand() {
        let all = read(SAID);
        assert_eq!(all.len(), 2);
        assert_eq!(sizes(&all[0]), [(1920, 1080), (1280, 720)]);
        // Turned, and everything twice as large.
        assert_eq!(all[1].room(), (1080, 1920));
        assert_eq!(side(&all[0], &all[1]), "right");
        assert_eq!(all[1].whole()[3], "output.HDMI-1.rotation.left");
    }

    #[test]
    fn no_screen_is_put_below_zero() {
        let all = read(SAID);
        assert_eq!(beside(&all[0], &all[1], "left"), [(1080, 0), (0, 0)]);
        assert_eq!(beside(&all[0], &all[1], "right"), [(0, 0), (1920, 0)]);
        assert_eq!(beside(&all[0], &all[1], "above"), [(0, 1920), (0, 0)]);
    }
}
