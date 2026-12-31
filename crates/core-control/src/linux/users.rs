// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The accounts of this PC. The system asks for the password of an
//! administrator where it is needed.

use super::tools::{Bus, Object, ask, with_input};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section};

const SERVICE: &str = "org.freedesktop.Accounts";
const FACE: &str = "org.freedesktop.Accounts.User";
const ALL: Object = Object(Bus::System, SERVICE, "/org/freedesktop/Accounts", SERVICE);

fn me() -> String {
    ask("id", &["-u"]).unwrap_or_default().trim().to_owned()
}

pub fn page() -> Result<Page, String> {
    let list = ALL
        .call("ListCachedUsers", &[])
        .map_err(|_| "The service for accounts is not running".to_owned())?;
    let own = format!("/org/freedesktop/Accounts/User{}", me());
    let user = Object(Bus::System, SERVICE, &own, FACE);
    let mut sections = vec![Section::new(
        "You",
        vec![
            Row::text("name", "Name", user.text("RealName"), ""),
            Row::text(
                "picture",
                "Picture",
                user.text("IconFile"),
                "/home/…/me.jpg",
            ),
            Row::switch(
                "auto",
                "Sign in without a password",
                user.is("AutomaticLogin"),
            )
            .note("Whoever starts the PC can use it"),
            Row::item(
                "password",
                "Password",
                "key",
                "Opens a terminal, so that nobody but the system sees it",
                false,
                vec![Button::new("change", "Change")],
            ),
        ],
    )];
    let others: Vec<Row> = list
        .get(0)
        .and_then(|l| l.as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str())
        .filter(|p| *p != own)
        .map(|path| {
            let of = Object(Bus::System, SERVICE, path, FACE);
            let admin = of.get("AccountType").and_then(|v| v.as_i64()) == Some(1);
            let name = of.text("UserName");
            let real = of.text("RealName");
            Row::item(
                path,
                if real.is_empty() { name.clone() } else { real },
                "user",
                if admin { "Administrator" } else { "Standard" },
                false,
                vec![
                    if admin {
                        Button::new("standard", "Make standard")
                    } else {
                        Button::new("admin", "Make administrator")
                    },
                    Button::new("remove", "Remove").sure(format!(
                        "Remove the account {name}? Its files stay in /home/{name}."
                    )),
                ],
            )
        })
        .collect();
    let mut rest = others;
    rest.push(Row::item(
        "new",
        "Another person",
        "add",
        "They choose their password when they sign in the first time",
        false,
        vec![Button::new("add", "Add").ask("Their name", false).main()],
    ));
    sections.push(Section::new("Others", rest));
    Ok(Page {
        sections,
        live: false,
    })
}

/// The name of an account: small letters and digits.
fn account(name: &str) -> String {
    let all: String = name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    all.trim_start_matches(|c: char| c.is_ascii_digit())
        .chars()
        .take(30)
        .collect()
}

pub fn act(what: &Use) -> Done {
    let own = format!("/org/freedesktop/Accounts/User{}", me());
    let user = Object(Bus::System, SERVICE, &own, FACE);
    match what.row {
        "name" => drop(user.call("SetRealName", &["s", what.value.trim()])?),
        "picture" => {
            let path = what.value.trim();
            if !std::path::Path::new(path).is_file() {
                return Err("There is no such picture".to_owned());
            }
            user.call("SetIconFile", &["s", path])?;
        }
        "auto" => drop(user.call("SetAutomaticLogin", &["b", what.value])?),
        "password" => {
            let line = "passwd; echo; echo Press Enter to close; read _";
            // Its own window; nobody waits for it.
            with_input(
                "sh",
                &[
                    "-c",
                    "nohup konsole -e sh -c \"$0\" > /dev/null 2>&1 &",
                    line,
                ],
                None,
            )?;
        }
        "new" => {
            let name = account(what.value);
            if name.is_empty() {
                return Err("The name needs a letter from a to z".to_owned());
            }
            let made = ALL.call("CreateUser", &["ssi", &name, what.value.trim(), "0"])?;
            if let Some(path) = made.get(0).and_then(|v| v.as_str()) {
                // 1: it is set at the next sign-in.
                Object(Bus::System, SERVICE, path, FACE).call("SetPasswordMode", &["i", "1"])?;
            }
            return Ok(format!("{name} was added"));
        }
        path if path.starts_with("/org/freedesktop/Accounts/User") && path != own => {
            let id = path.trim_start_matches("/org/freedesktop/Accounts/User");
            let of = Object(Bus::System, SERVICE, path, FACE);
            match what.action {
                "admin" => of.call("SetAccountType", &["i", "1"])?,
                "standard" => of.call("SetAccountType", &["i", "0"])?,
                "remove" => ALL.call("DeleteUser", &["xb", id, "false"])?,
                _ => return unknown(),
            };
        }
        _ => return unknown(),
    }
    done()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_has_a_plain_name() {
        assert_eq!(account("Anna Maria 2"), "annamaria2");
        assert_eq!(account("2nd"), "nd");
        assert_eq!(account("அ"), "");
    }
}
