#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Only that of the computer.
    First,
    /// The same on all.
    Same,
    Extend,
    /// Only the other one.
    Second,
}

impl Show {
    pub const ALL: [Show; 4] = [Show::First, Show::Same, Show::Extend, Show::Second];
}

use serde_json::Value;

struct Output {
    name: String,
    on: bool,
    /// The number of the one it shows the same as.
    copies: u64,
    width: u64,
    x: i64,
}
impl Output {
    fn inside(&self) -> bool {
        ["eDP", "LVDS", "DSI"].iter().any(|p| self.name.starts_with(p))
    }
}
/// Connected ones, that of the computer first.
fn outputs() -> Vec<Output> {
    let said = super::run::ask("kscreen-doctor", &["-j"]).unwrap_or_default();
    parse(&serde_json::from_str(said.get(said.find('{').unwrap_or(0)..).unwrap_or_default()).unwrap_or_default())
}
fn parse(v: &Value) -> Vec<Output> {
    let one = |o: &Value| {
        let scale = o["scale"].as_f64().unwrap_or(1.0).max(0.1);
        Some(Output { name: o["name"].as_str()?.into(), on: o["enabled"] == true, copies: o["replicationSource"].as_u64().unwrap_or(0), width: (o["size"]["width"].as_f64().unwrap_or(0.0) / scale).round() as u64, x: o["pos"]["x"].as_i64().unwrap_or(0) })
    };
    let mut all: Vec<Output> = v["outputs"].as_array().into_iter().flatten().filter(|o| o["connected"] == true).filter_map(one).collect();
    all.sort_by_key(|o| (!o.inside(), o.x));
    all
}
/// The name of the main one, as Plasma has it.
pub fn first() -> Option<String> {
    let said = super::run::ask("timeout", &["3", "kscreen-doctor", "-j"])?;
    let v: Value = serde_json::from_str(said.get(said.find('{')?..)?).ok()?;
    let on = v["outputs"].as_array()?.iter().filter(|o| o["enabled"] == true && o["priority"].as_u64().is_some_and(|p| p > 0));
    on.min_by_key(|o| o["priority"].as_u64())?["name"].as_str().map(str::to_string)
}
/// How Plasma counts the screen with that name: 0 is the main one.
pub fn number(name: &str) -> Option<u32> {
    let said = super::run::ask("timeout", &["3", "kscreen-doctor", "-j"])?;
    let v: Value = serde_json::from_str(said.get(said.find('{')?..)?).ok()?;
    placed(&v, name)
}
/// Not every screen that is on has a priority: those without one come last.
fn placed(v: &Value, name: &str) -> Option<u32> {
    let mut on: Vec<&Value> = v["outputs"].as_array()?.iter().filter(|o| o["enabled"] == true).collect();
    on.sort_by_key(|o| o["priority"].as_u64().filter(|p| *p > 0).unwrap_or(u64::MAX));
    on.iter().position(|o| o["name"] == name)?.try_into().ok()
}
#[cfg(test)]
#[test]
fn screens_are_counted_as_plasma_does() {
    let v = serde_json::json!({"outputs": [{"name": "A", "enabled": true, "priority": 0}, {"name": "B", "enabled": true, "priority": 1}, {"name": "C", "enabled": false, "priority": 2}]});
    assert_eq!((placed(&v, "B"), placed(&v, "A"), placed(&v, "C")), (Some(0), Some(1), None));
}
fn shown(all: &[Output]) -> Option<Show> {
    let first = all.first()?;
    match (first.on, all[1..].iter().any(|o| o.on)) {
        (true, false) => Some(Show::First),
        (false, true) => Some(Show::Second),
        (true, true) if all.iter().any(|o| o.on && o.copies != 0) => Some(Show::Same),
        (true, true) => Some(Show::Extend),
        _ => None,
    }
}
/// What the screens show, and how many are connected.
pub fn now() -> (Option<Show>, usize) {
    let all = outputs();
    (shown(&all), all.len())
}
fn orders(all: &[Output], show: Show) -> Vec<String> {
    let mut args = vec![];
    let mut x = 0;
    for (k, o) in all.iter().enumerate() {
        let on = match show {
            Show::First => k == 0,
            Show::Second => k > 0,
            _ => true,
        };
        let name = &o.name;
        if !on {
            continue;
        }
        args.push(format!("output.{name}.enable"));
        args.push(format!("output.{name}.mirror.{}", if show == Show::Same && k > 0 { all[0].name.as_str() } else { "none" }));
        if show != Show::Same {
            args.push(format!("output.{name}.position.{x},0"));
            x += o.width.max(1);
        }
    }
    // First on, then off: never all of them dark.
    let off = |k: usize| matches!((show, k), (Show::First, 1..) | (Show::Second, 0));
    args.extend(all.iter().enumerate().filter(|(k, _)| off(*k)).map(|(_, o)| format!("output.{}.disable", o.name)));
    args
}
pub fn set(show: Show) -> bool {
    let all = outputs();
    // With one there is nothing to choose.
    if all.len() < 2 {
        return false;
    }
    let args = orders(&all, show);
    super::run::tell("kscreen-doctor", &args.iter().map(String::as_str).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn two(second: bool) -> Vec<Output> {
        parse(&serde_json::json!({"outputs": [
            {"id": 2, "name": "HDMI-A-1", "connected": true, "enabled": second, "replicationSource": 0, "scale": 1, "size": {"width": 2560}, "pos": {"x": 1920}},
            {"id": 1, "name": "eDP-1", "connected": true, "enabled": true, "replicationSource": 0, "scale": 1, "size": {"width": 1920}, "pos": {"x": 0}},
            {"id": 3, "name": "DP-1", "connected": false}]}))
    }
    #[test]
    fn what_they_show() {
        assert_eq!((shown(&two(true)), shown(&two(false))), (Some(Show::Extend), Some(Show::First)));
        assert_eq!(shown(&[]), None);
    }
    #[test]
    fn never_all_dark() {
        let last = |s| orders(&two(true), s).last().cloned().unwrap();
        assert_eq!((last(Show::First), last(Show::Second)), ("output.HDMI-A-1.disable".to_string(), "output.eDP-1.disable".to_string()));
        assert!(orders(&two(true), Show::Extend).contains(&"output.HDMI-A-1.position.1920,0".to_string()));
        assert!(!orders(&two(true), Show::Extend).iter().any(|a| a.ends_with("disable")));
    }
}
