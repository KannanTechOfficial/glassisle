// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The settings of the system, without its settings app.
//!
//! A page is a list of rows that say what they are; the window draws all of
//! them the same way, and sends back which row was used and how. Nothing is
//! stored here: a page is read from the system each time it is asked for.

use serde::Serialize;

#[cfg(any(target_os = "linux", windows))]
mod automations;
#[cfg(any(target_os = "linux", windows))]
mod containers;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;
#[cfg(any(target_os = "linux", windows))]
mod task;
#[cfg(any(target_os = "linux", windows))]
mod trial;
#[cfg(any(target_os = "linux", windows))]
mod used;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub sections: Vec<Section>,
    /// It changes by itself, so it is read again while it is shown.
    pub live: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub title: String,
    pub note: String,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub label: String,
    pub note: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// A button. `ask` is what has to be typed first; `sure` is a question that
/// comes first.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Button {
    pub id: String,
    pub label: String,
    pub ask: String,
    pub secret: bool,
    pub sure: String,
    pub main: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Kind {
    Switch {
        on: bool,
    },
    Slider {
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        suffix: String,
    },
    Choice {
        value: String,
        options: Vec<Choice>,
    },
    Text {
        value: String,
        placeholder: String,
        secret: bool,
    },
    /// A thing with a state and what can be done with it. `page`: it has one of its own.
    Item {
        icon: String,
        state: String,
        on: bool,
        buttons: Vec<Button>,
        page: String,
    },
    Info {
        value: String,
    },
    Picture {
        svg: String,
    },
}

/// What a page of the system shows now. `id` may name one thing on it, as in
/// `network/<id of the connection>`.
pub fn page(id: &str) -> Result<Page, String> {
    #[cfg(any(target_os = "linux", windows))]
    return match id {
        "automations" => automations::page(),
        "containers" => containers::page(),
        _ => system::page(id),
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    Err(format!("There is no page {id} on this system"))
}

/// Uses a row. `action` is empty for a switch, slider, choice or text, and the
/// id of the button otherwise. The answer is what to tell, if anything.
pub fn act(page: &str, row: &str, action: &str, value: &str) -> Result<String, String> {
    #[cfg(any(target_os = "linux", windows))]
    {
        let what = used::Use { row, action, value };
        if row == "task" {
            task::close(page);
            return used::done();
        }
        match page {
            "automations" => automations::act(&what),
            "containers" => containers::act(&what),
            _ => system::act(page, row, action, value),
        }
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (row, action, value);
        Err(format!("There is no page {page} on this system"))
    }
}

/// Watches for what the automations wait for, until the program ends. They are
/// kept in `folder`; `tell` shows a title and a text.
pub fn start(folder: &std::path::Path, tell: impl Fn(&str, &str) + Send + Sync + 'static) {
    #[cfg(any(target_os = "linux", windows))]
    automations::start(folder, tell);
    #[cfg(not(any(target_os = "linux", windows)))]
    let _ = (folder, tell);
}

/// Every page there is, for the tests of the window.
pub const PAGES: &[&str] = &[
    "bluetooth",
    "network",
    "sound",
    "screens",
    "night",
    "battery",
    "mouse",
    "keyboard",
    "looks",
    "windows",
    "access",
    "lock",
    "defaults",
    "time",
    "printers",
    "users",
    "firewall",
    "about",
    "hotspot",
    "drives",
    "updates",
    "permissions",
    "containers",
    "snapshots",
    "automations",
];

impl Section {
    pub fn new(title: &str, rows: Vec<Row>) -> Self {
        Self {
            title: title.into(),
            note: String::new(),
            rows,
        }
    }
    pub fn note(mut self, note: &str) -> Self {
        self.note = note.into();
        self
    }
}

impl Row {
    fn of(id: impl Into<String>, label: impl Into<String>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            note: String::new(),
            kind,
        }
    }
    pub fn switch(id: impl Into<String>, label: impl Into<String>, on: bool) -> Self {
        Self::of(id, label, Kind::Switch { on })
    }
    pub fn slider(
        id: impl Into<String>,
        label: impl Into<String>,
        value: f64,
        [min, max, step]: [f64; 3],
        suffix: &str,
    ) -> Self {
        let value = value.clamp(min, max);
        let suffix = suffix.into();
        Self::of(
            id,
            label,
            Kind::Slider {
                value,
                min,
                max,
                step,
                suffix,
            },
        )
    }
    /// What is set now is offered even if it is none of the usual ones.
    pub fn choice<V: Into<String>, L: Into<String>>(
        id: impl Into<String>,
        label: impl Into<String>,
        value: impl Into<String>,
        options: impl IntoIterator<Item = (V, L)>,
    ) -> Self {
        let value = value.into();
        let mut options: Vec<Choice> = options
            .into_iter()
            .map(|(value, label)| Choice {
                value: value.into(),
                label: label.into(),
            })
            .collect();
        if !value.is_empty() && !options.iter().any(|o| o.value == value) {
            options.insert(
                0,
                Choice {
                    value: value.clone(),
                    label: value.clone(),
                },
            );
        }
        Self::of(id, label, Kind::Choice { value, options })
    }
    pub fn text(
        id: impl Into<String>,
        label: impl Into<String>,
        value: impl Into<String>,
        placeholder: &str,
    ) -> Self {
        Self::of(
            id,
            label,
            Kind::Text {
                value: value.into(),
                placeholder: placeholder.into(),
                secret: false,
            },
        )
    }
    pub fn item(
        id: impl Into<String>,
        label: impl Into<String>,
        icon: &str,
        state: impl Into<String>,
        on: bool,
        buttons: Vec<Button>,
    ) -> Self {
        Self::of(
            id,
            label,
            Kind::Item {
                icon: icon.into(),
                state: state.into(),
                on,
                buttons,
                page: String::new(),
            },
        )
    }
    pub fn info(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::of(
            "",
            label,
            Kind::Info {
                value: value.into(),
            },
        )
    }
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
    /// It opens a page of its own.
    pub fn opens(mut self, to: impl Into<String>) -> Self {
        if let Kind::Item { page, .. } = &mut self.kind {
            *page = to.into();
        }
        self
    }
}

impl Button {
    pub fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Default::default()
        }
    }
    pub fn main(mut self) -> Self {
        self.main = true;
        self
    }
    pub fn ask(mut self, what: &str, secret: bool) -> Self {
        (self.ask, self.secret) = (what.into(), secret);
        self
    }
    pub fn sure(mut self, question: impl Into<String>) -> Self {
        self.sure = question.into();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_set_can_always_be_chosen() {
        let row = Row::choice("a", "A", "odd", [("x", "X")]);
        let Kind::Choice { options, .. } = row.kind else {
            panic!()
        };
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].value, "odd");
    }

    #[test]
    fn a_slider_stays_within_its_ends() {
        let row = Row::slider("a", "A", 7.0, [0.0, 1.0, 0.1], "");
        assert!(matches!(row.kind, Kind::Slider { value: 1.0, .. }));
    }
}
