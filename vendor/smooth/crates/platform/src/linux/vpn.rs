#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub connected: bool,
}

/// Those NetworkManager knows.
pub fn list() -> Vec<Vpn> {
    parse(&super::run::ask("nmcli", &["-t", "-f", "ACTIVE,TYPE,NAME", "connection", "show"]).unwrap_or_default())
}
fn parse(said: &str) -> Vec<Vpn> {
    let one = |l: &str| {
        let mut f = l.splitn(3, ':');
        let (on, kind, name) = (f.next()?, f.next()?, f.next()?);
        // Colons in names have a stroke in front of them.
        matches!(kind, "vpn" | "wireguard").then(|| Vpn { name: name.replace("\\:", ":").replace("\\\\", "\\"), connected: on == "yes" })
    };
    said.lines().filter_map(one).collect()
}
pub fn switch(name: &str, on: bool) -> bool {
    super::run::tell("nmcli", &["connection", if on { "up" } else { "down" }, "id", name])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_those_that_are_one() {
        let v = parse("yes:802-11-wireless:Home\nno:vpn:Work\\: Berlin\nyes:wireguard:wg0\n");
        assert_eq!(v, [Vpn { name: "Work: Berlin".into(), connected: false }, Vpn { name: "wg0".into(), connected: true }]);
    }
}
