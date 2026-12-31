use std::collections::HashMap;

/// What to write on the badge of an app, by its id in small letters. Empty for a sign that only wants to be noticed.
pub type Numbers = HashMap<String, String>;

/// What an app has said about its button: a number, and how far it is with something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// Its id in small letters.
    pub app: String,
    pub count: i64,
    /// 0–1.
    pub progress: Option<f64>,
    pub urgent: bool,
}
/// Hear what apps say about their buttons, as docks do.
pub fn start(post: crate::Post<Said>) {
    use zbus::blocking::{Connection, MessageIterator};
    std::thread::spawn(move || {
        let Ok(c) = Connection::session() else { return };
        let Ok(rule) = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).interface("com.canonical.Unity.LauncherEntry").and_then(|r| r.member("Update")).map(|r| r.build()) else { return };
        let Ok(all) = MessageIterator::for_match_rule(rule, &c, Some(64)) else { return };
        // They tell only what is new.
        let mut known: HashMap<String, (i64, bool, f64, bool, bool)> = HashMap::new();
        for m in all.flatten() {
            let body = m.body();
            let Ok((app, says)) = body.deserialize::<(String, HashMap<String, zbus::zvariant::Value>)>() else { continue };
            let app = app.trim_start_matches("application://");
            let app = app.strip_suffix(".desktop").unwrap_or(app).to_lowercase();
            let k = known.entry(app.clone()).or_default();
            for (name, v) in says {
                use zbus::zvariant::Value as V;
                match (name.as_str(), v) {
                    ("count", V::I64(n)) => k.0 = n,
                    ("count", V::I32(n)) => k.0 = n.into(),
                    ("count-visible", V::Bool(b)) => k.1 = b,
                    ("progress", V::F64(p)) => k.2 = p,
                    ("progress-visible", V::Bool(b)) => k.3 = b,
                    ("urgent", V::Bool(b)) => k.4 = b,
                    _ => {}
                }
            }
            post(Said { app, count: if k.1 { k.0 } else { 0 }, progress: k.3.then_some(k.2.clamp(0.0, 1.0)), urgent: k.4 });
        }
    });
}
