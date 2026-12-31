//! Fetching small things from the web, with the program for it that every system has.
use super::run;
use std::io::{Error, Result};

const MOST: &str = "8000000";

/// Only from addresses that nobody on the way can read or change.
pub fn bytes(url: &str) -> Result<Vec<u8>> {
    let args = ["--fail", "--silent", "--location", "--proto", "=https", "--proto-redir", "=https", "--max-time", "20", "--max-filesize", MOST, "--", url];
    run::raw("curl", &args).ok_or_else(|| Error::other("could not be fetched"))
}
pub fn get(url: &str) -> Result<String> {
    String::from_utf8(bytes(url)?).map_err(Error::other)
}
