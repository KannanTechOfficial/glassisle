// Copyright 2026 Tahsan Ahmed Rafat and contributors
// SPDX-License-Identifier: Apache-2.0

//! Prints every page, or those that are named. It only reads.

fn main() {
    let named: Vec<String> = std::env::args().skip(1).collect();
    let all = core_control::PAGES.iter().map(|p| (*p).to_owned());
    for id in if named.is_empty() {
        all.collect()
    } else {
        named
    } {
        let start = std::time::Instant::now();
        let page = core_control::page(&id);
        println!("== {id} ({} ms)", start.elapsed().as_millis());
        match page {
            Err(why) => println!("   ! {why}"),
            Ok(page) => {
                for section in page.sections {
                    println!(" # {}", section.title);
                    for row in section.rows {
                        let kind = format!("{:?}", row.kind);
                        println!(
                            "   {} | {} | {}",
                            row.id,
                            row.label,
                            kind.chars().take(150).collect::<String>()
                        );
                    }
                }
            }
        }
    }
}
