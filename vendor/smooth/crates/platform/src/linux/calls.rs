/// Somebody is calling.
#[derive(Clone, Debug, PartialEq)]
pub struct Ringing {
    /// For as long as it rings.
    pub id: u64,
    /// "Discord", "WhatsApp", "Teams", "Phone Link".
    pub app: String,
    /// Its application id or the path of its program, for the icon and to open it.
    pub source: String,
    /// Who calls, as the program says it.
    pub name: String,
    /// The picture of the caller, if there is one.
    pub face: Option<crate::image::Pixels>,
    /// What the two buttons can really do. Without `answer` the green one opens the program.
    pub answer: bool,
    pub decline: bool,
}

pub enum Cmd {
    /// Whether anybody wants to know.
    On(bool),
    /// A notification came: its application, title and lines, id and picture. The notch passes them on.
    Note {
        id: u32,
        aumid: String,
        title: String,
        body: String,
        face: Option<crate::image::Pixels>,
    },
    NoteGone(u32),
    Answer(u64),
    Decline(u64),
}

use crate::calling::{bare, caller_in, has_video, is_phrase, kind_by_id, kind_by_name, Kind};
use crate::notify::Note;
use serde_json::Value;
use std::sync::mpsc::Sender;
use std::sync::Mutex;

/// The call that rings now, by the number of its notification, and what its buttons are called by its program.
struct Rings {
    id: u32,
    answer: Option<String>,
    decline: Option<String>,
}
static NOW: Mutex<Option<Rings>> = Mutex::new(None);

/// Is this notification a call? Programs say so themselves, or it has the words that only a call has.
pub(crate) fn of(n: &Note, asked: &Value) -> Option<Ringing> {
    let said = asked[6]["category"]["data"].as_str().unwrap_or_default();
    let buttons: Vec<(&str, &str)> = asked[5].as_array()?.chunks_exact(2).filter_map(|b| Some((b[0].as_str()?, b[1].as_str()?))).collect();
    let find = |kind| {
        // What does not agree, or would turn on a camera, counts for nothing.
        let fits = |b: &&(&str, &str)| [kind_by_id(b.0), kind_by_name(b.1)].into_iter().flatten().collect::<Vec<_>>();
        let mut all = buttons.iter().filter(|b| fits(b).first() == Some(&kind) && fits(b).iter().all(|k| *k == kind) && !(kind == Kind::Answer && (has_video(b.0) || has_video(b.1))));
        let first = all.next()?;
        all.next().is_none().then(|| first.0.to_string())
    };
    let (answer, decline) = (find(Kind::Answer), find(Kind::Decline));
    let (title, body) = (n.title.trim(), n.body.trim());
    let pair = answer.is_some() && decline.is_some();
    let caller = caller_in(title).or_else(|| caller_in(body));
    let is = match said {
        "call.incoming" | "x-kde.call.incoming" => true,
        "call.ended" | "call.unanswered" => false,
        "call" => pair,
        // A message is the whole of what somebody wrote, so it must be all of it.
        _ => is_phrase(body, pair) || body.is_empty() && is_phrase(title, pair) || pair && (caller.is_some() || is_phrase(title, true)),
    };
    if !is {
        return None;
    }
    let generic = |s: &str| s.is_empty() || is_phrase(s, true) || bare(s) == bare(&n.app);
    let line = || body.lines().map(str::trim).find(|l| !generic(l)).map(str::to_string);
    let name = caller.or_else(|| (!generic(title)).then(|| title.to_string())).or_else(line).unwrap_or_else(|| n.app.clone());
    let face = n.face.as_ref().and_then(|f| crate::image::load(&f.path, 128).ok());
    let r = Ringing { id: n.id.into(), app: n.app.clone(), source: n.aumid.clone(), name, face, answer: answer.is_some(), decline: decline.is_some() };
    *NOW.lock().ok()? = Some(Rings { id: n.id, answer, decline });
    Some(r)
}
/// What its program calls that button.
pub(crate) fn button(id: u32, yes: bool) -> Option<String> {
    let r = NOW.lock().ok()?.take_if(|r| r.id == id)?;
    if yes {
        r.answer
    } else {
        r.decline
    }
}
/// `false`: its program has no such button, so it is only not shown any more.
pub fn answer(to: &Sender<crate::notify::Cmd>, id: u64, yes: bool) -> bool {
    let id = id as u32;
    let can = NOW.lock().is_ok_and(|n| n.as_ref().is_some_and(|r| r.id == id && if yes { r.answer.is_some() } else { r.decline.is_some() }));
    let _ = to.send(crate::notify::Cmd::Call(id, yes));
    can
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn call(title: &str, body: &str, buttons: &[&str], category: &str) -> Option<Ringing> {
        let asked = json!(["Chat", 0, "", title, body, buttons, {"category": {"data": category}}]);
        of(&crate::notify::note(&asked, 1)?, &asked)
    }
    #[test]
    fn calls_and_what_is_none() {
        let pair = ["a", "Accept", "d", "Decline"];
        let c = call("Anna", "Incoming voice call", &pair, "").expect("a call");
        assert_eq!((c.name.as_str(), c.answer, c.decline), ("Anna", true, true));
        assert_eq!(call("Anna is calling", "", &pair, "").map(|c| c.name).as_deref(), Some("Anna"));
        assert_eq!(call("Anna", "", &[], "call.incoming").map(|c| c.answer), Some(false));
        // An invitation, a message, and one that was missed.
        assert_eq!(call("Meeting at 5", "Room 2", &pair, ""), None);
        assert_eq!(call("Anna", "incoming call", &[], "im.received"), None);
        assert_eq!(call("Anna", "Missed", &pair, "call.unanswered"), None);
        // Not with a camera.
        assert_eq!(call("Anna", "Incoming video call", &["v", "Answer with video", "d", "Decline"], "").map(|c| c.answer), Some(false));
    }
}
