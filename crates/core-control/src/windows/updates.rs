// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! The updates of Windows. Looking takes up to some minutes, so it is only
//! done when somebody asks for it.

use std::sync::{Mutex, PoisonError};

use super::tools::{admin, objects};
use super::{Done, Use, done, unknown};
use crate::{Button, Page, Row, Section, task};

const PAGE: &str = "updates";
const LOOK: &str = "(New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher().Search('IsInstalled=0 and IsHidden=0').Updates | ForEach-Object { [pscustomobject]@{name=$_.Title;size=[double]$_.MaxDownloadSize} }";
const INSTALL: &str = "$s=New-Object -ComObject Microsoft.Update.Session;$all=New-Object -ComObject Microsoft.Update.UpdateColl;foreach($u in $s.CreateUpdateSearcher().Search('IsInstalled=0 and IsHidden=0').Updates){if(-not $u.EulaAccepted){$u.AcceptEula()};[void]$all.Add($u)};if($all.Count -gt 0){$d=$s.CreateUpdateDownloader();$d.Updates=$all;[void]$d.Download();$i=$s.CreateUpdateInstaller();$i.Updates=$all;if($i.Install().ResultCode -notin 2,3){throw 'no'}}";

static FOUND: Mutex<Option<Vec<(String, f64)>>> = Mutex::new(None);

fn keep(found: Option<Vec<(String, f64)>>) {
    *FOUND.lock().unwrap_or_else(PoisonError::into_inner) = found;
}

pub fn page() -> Result<Page, String> {
    let live = task::runs(PAGE);
    let mut sections: Vec<Section> = task::section(PAGE).into_iter().collect();
    if live {
        return Ok(Page { sections, live });
    }
    sections.push(Section::new(
        "",
        vec![Row::item(
            "look",
            "Look for updates",
            "search",
            "Takes up to some minutes",
            false,
            vec![Button::new("look", "Look").main()],
        )],
    ));
    let found = FOUND.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match found {
        None => {}
        Some(all) if all.is_empty() => sections.push(Section::new(
            "Windows",
            vec![Row::info("Everything is up to date", "")],
        )),
        Some(all) => {
            let install = Button::new("install", "Install all").main().sure(
                "Install all of them? That also accepts their licence terms. The PC may have to be restarted afterwards.",
            );
            let mut rows = vec![Row::item(
                "windows",
                format!("{} found", all.len()),
                "update",
                "",
                true,
                vec![install],
            )];
            rows.extend(
                all.iter()
                    .map(|(name, size)| Row::info(name, format!("{:.0} MB", size / 1_048_576.0))),
            );
            sections.push(Section::new("Windows", rows));
        }
    }
    Ok(Page { sections, live })
}

pub fn act(what: &Use) -> Done {
    match what.row {
        "look" => task::start(PAGE, "Looking for updates", None, || {
            let found = objects(LOOK)?;
            let read = |one: &serde_json::Value| {
                let name = one["name"].as_str()?.to_owned();
                Some((name, one["size"].as_f64().unwrap_or(0.0)))
            };
            keep(Some(found.iter().filter_map(read).collect()));
            Ok("This is what is there now".to_owned())
        })?,
        "windows" => task::start(PAGE, "Installing updates", None, || {
            admin(INSTALL)?;
            keep(None);
            Ok("Installed. Restart the PC if Windows asks for it.".to_owned())
        })?,
        _ => return unknown(),
    }
    done()
}
