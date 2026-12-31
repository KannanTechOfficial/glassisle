// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The accounts of this PC. Windows asks for the permission of an
//! administrator.

use serde_json::Value;

use super::tools::{admin, objects, text};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

/// S-1-5-32-544 are the administrators, whatever they are called in this language.
const ALL: &str = "$a = @(Get-LocalGroupMember -SID 'S-1-5-32-544' -ErrorAction SilentlyContinue | ForEach-Object { [string]$_.SID }); Get-LocalUser | Where-Object { $_.Enabled } | ForEach-Object { @{ id = $_.Name; name = $_.FullName; admin = ($a -contains [string]$_.SID); online = ([string]$_.PrincipalSource -eq 'MicrosoftAccount') } }";

pub fn page() -> Result<Page, String> {
    let me = std::env::var("USERNAME").unwrap_or_default();
    let of = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let is = |v: &Value, key: &str| v[key].as_bool() == Some(true);
    let all = objects(&format!("$({ALL})"))?;
    let (own, others): (Vec<&Value>, Vec<&Value>) = all
        .iter()
        .partition(|u| of(u, "id").eq_ignore_ascii_case(&me));
    let mut you = Vec::new();
    if let Some(user) = own.first() {
        if is(user, "online") {
            you.push(
                Row::info("Name", of(user, "name")).note("It is that of your Microsoft account"),
            );
        } else {
            you.push(Row::text("name", "Name", of(user, "name"), ""));
        }
    }
    you.push(Row::info("Account", &me));
    let mut rest: Vec<Row> = others
        .iter()
        .map(|user| {
            let (id, admin) = (of(user, "id"), is(user, "admin"));
            let name = Some(of(user, "name"))
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| id.clone());
            let change = if admin {
                Button::new("standard", "Make standard")
            } else {
                Button::new("admin", "Make administrator")
            };
            let remove = Button::new("remove", "Remove").sure(format!(
                "Remove the account {id}? Its files stay in C:\\Users."
            ));
            Row::item(
                format!("user:{id}"),
                name,
                "user",
                if admin { "Administrator" } else { "Standard" },
                false,
                vec![change, remove],
            )
        })
        .collect();
    rest.push(Row::item(
        "new",
        "Another person",
        "add",
        "Without a password; they set one after they have signed in",
        false,
        vec![Button::new("add", "Add").ask("Their name", false).main()],
    ));
    Ok(Page {
        sections: vec![Section::new("You", you), Section::new("Others", rest)],
        live: false,
    })
}

/// Windows allows 20 signs, and none of these.
fn account(name: &str) -> String {
    let all: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !"\"/\\[]:;|=,+*?<>@".contains(*c))
        .take(20)
        .collect();
    all.trim_matches([' ', '.']).to_owned()
}

pub fn act(what: &Use) -> Done {
    const ADMINS: &str = "-SID 'S-1-5-32-544'";
    match what.row.split_once(':').unwrap_or((what.row, "")) {
        ("name", _) => {
            let me = std::env::var("USERNAME").unwrap_or_default();
            admin(&format!(
                "Set-LocalUser -Name {} -FullName {}",
                text(&me),
                text(what.value.trim())
            ))?;
        }
        ("new", _) => {
            let name = account(what.value);
            if name.is_empty() {
                return Err("The name needs a letter".to_owned());
            }
            let id = text(&name);
            admin(&format!(
                "New-LocalUser -Name {id} -NoPassword | Out-Null; Add-LocalGroupMember -SID 'S-1-5-32-545' -Member {id}"
            ))?;
            return Ok(format!("{name} was added"));
        }
        ("user", id) => {
            let id = text(id);
            admin(&match what.action {
                "admin" => format!("Add-LocalGroupMember {ADMINS} -Member {id}"),
                "standard" => format!("Remove-LocalGroupMember {ADMINS} -Member {id}"),
                "remove" => format!("Remove-LocalUser -Name {id}"),
                _ => return unknown(),
            })?;
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_has_a_name_windows_takes() {
        assert_eq!(account(" Anna/Maria. "), "AnnaMaria");
        assert_eq!(account("***"), "");
    }
}
