// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! What the pages of every system have in common.

pub type Done = Result<String, String>;

/// What was asked for: the row, its button (or none) and the value.
pub struct Use<'a> {
    pub row: &'a str,
    pub action: &'a str,
    pub value: &'a str,
}

impl Use<'_> {
    pub fn on(&self) -> bool {
        self.value == "true"
    }
    pub fn number(&self) -> Result<f64, String> {
        self.value
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| "That is not a number".to_owned())
    }
}

pub fn done() -> Done {
    Ok(String::new())
}
pub fn unknown() -> Done {
    Err("That is not there any more".to_owned())
}
