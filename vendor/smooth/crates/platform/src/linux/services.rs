#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Running,
    Stopped,
    /// On the way from one to the other.
    Changing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub name: String,
    pub title: String,
    pub status: Status,
    /// Of the process it runs in; 0 while stopped.
    pub pid: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Start,
    Stop,
    Restart,
}

/// Those of the system.
pub fn list() -> Vec<Service> {
    let said = super::run::ask("systemctl", &["show", "*.service", "--all", "--property=Id,Description,ActiveState,MainPID"]).unwrap_or_default();
    let mut v = parse(&said);
    v.sort_by_key(|s| s.title.to_lowercase());
    v
}
fn parse(said: &str) -> Vec<Service> {
    let one = |b: &str| {
        let of = |k: &str| b.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or_default();
        let name = of("Id").strip_suffix(".service")?.to_string();
        let status = match of("ActiveState") {
            "active" | "reloading" => Status::Running,
            "activating" | "deactivating" => Status::Changing,
            _ => Status::Stopped,
        };
        Some(Service { title: Some(of("Description")).filter(|d| !d.is_empty()).unwrap_or(&name).to_string(), name, status, pid: of("MainPID").parse().unwrap_or(0) })
    };
    said.split("\n\n").filter_map(one).collect()
}
/// The system asks for a password if it has to. Waits until it is done.
pub fn order(name: &str, what: Order) -> bool {
    let verb = match what {
        Order::Start => "start",
        Order::Stop => "stop",
        Order::Restart => "restart",
    };
    super::run::tell("systemctl", &[verb, "--", &format!("{name}.service")])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_systemd_says() {
        let v = parse("MainPID=12\nId=a.service\nDescription=The A\nActiveState=active\n\nMainPID=0\nId=b.service\nDescription=\nActiveState=failed\n");
        assert_eq!(v, [Service { name: "a".into(), title: "The A".into(), status: Status::Running, pid: 12 }, Service { name: "b".into(), title: "b".into(), status: Status::Stopped, pid: 0 }]);
    }
}

/// Start a service of the user again.
pub fn again(name: &str) {
    super::run::start(("systemctl", vec!["--user".into(), "restart".into(), name.into()]));
}
