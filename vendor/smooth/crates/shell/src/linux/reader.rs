//! Utility: what is on the bar and its panels, for screen readers such as Orca. Nothing is put together while none runs.
use crate::app::{App, Msg, Post};
use crate::state::{Act, Field, What};
use crate::ui::{Role as Kind, Spot};
use crate::views::topic;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Live, Node, NodeId, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_unix::Adapter;
use smooth_core::Rect;

use std::hash::{Hash, Hasher};
use std::time::Instant;

const ROOT: NodeId = NodeId(1);
const NEWS: NodeId = NodeId(2);

/// What a reader wants done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Press,
    Focus,
    More,
    Less,
}
struct Ask(Post);
impl ActivationHandler for Ask {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        // It is told with the next picture.
        (self.0)(Msg::Reader(0, Wish::Focus));
        None
    }
}
impl ActionHandler for Ask {
    fn do_action(&mut self, r: ActionRequest) {
        let wish = match r.action {
            Action::Click => Wish::Press,
            Action::Focus => Wish::Focus,
            Action::Increment => Wish::More,
            Action::Decrement => Wish::Less,
            _ => return,
        };
        (self.0)(Msg::Reader(r.target_node.0, wish));
    }
}
impl DeactivationHandler for Ask {
    fn deactivate_accessibility(&mut self) {}
}
pub fn start(post: &Post) -> Adapter {
    Adapter::new(Ask(post.clone()), Ask(post.clone()), Ask(post.clone()))
}

/// The same thing keeps its number, also if there is more or less around it.
fn number(what: impl std::fmt::Debug, label: &str, nth: usize) -> NodeId {
    let mut h = std::hash::DefaultHasher::new();
    (format!("{what:?}"), label, nth).hash(&mut h);
    NodeId(h.finish() | 1 << 63)
}
/// The island at the top and the cards on the desktop have windows of their own.
fn beside(app: &App) -> Vec<(NodeId, String, Spot, Rect)> {
    let mut seen = std::collections::HashMap::<(String, String), usize>::new();
    let all = app.top_spots().into_iter().chain(app.cards_spots()).filter(|(_, s, _)| !matches!(s.act, Act::None) && !s.label.is_empty());
    let one = |(place, s, r): (String, Spot, Rect)| {
        let nth = seen.entry((place.clone(), s.label.clone())).or_default();
        *nth += 1;
        (number(&place, &s.label, *nth - 1), place, s, r)
    };
    all.map(one).collect()
}
/// All that does something, with its number and its page.
fn all(app: &App) -> Vec<(NodeId, usize, &Spot)> {
    let mut out: Vec<(NodeId, usize, &Spot)> = vec![];
    for (n, p) in app.pieces.iter().enumerate() {
        let mut seen = std::collections::HashMap::<&str, usize>::new();
        for s in p.page.out.spots.iter().filter(|s| !matches!(s.act, Act::None) && !s.label.is_empty()) {
            let nth = seen.entry(&s.label).or_default();
            out.push((number(&p.what, &s.label, *nth), n, s));
            *nth += 1;
        }
    }
    out
}
fn node(app: &App, s: &Spot) -> Node {
    let mut n = Node::new(match s.role {
        Kind::Button => Role::Button,
        Kind::Toggle(_) => Role::Switch,
        Kind::Radio(_) => Role::RadioButton,
        Kind::Slider => Role::Slider,
        Kind::Field => Role::TextInput,
    });
    n.set_label(s.label.as_str());
    if !s.detail.is_empty() {
        n.set_description(s.detail.as_str());
    }
    match (s.role, &s.act) {
        (Kind::Toggle(on) | Kind::Radio(on), _) => n.set_toggled(if on { Toggled::True } else { Toggled::False }),
        (Kind::Slider, _) => {
            n.set_numeric_value(f64::from((s.value * 100.0).round()));
            n.set_min_numeric_value(0.0);
            n.set_max_numeric_value(100.0);
            n.set_numeric_value_step(5.0);
            n.add_action(Action::Increment);
            n.add_action(Action::Decrement);
        }
        // A password is not read out.
        (Kind::Field, Act::Field(f)) if *f != Field::WifiPassword => n.set_value(app.st.draft(*f)),
        _ => {}
    }
    n.add_action(Action::Click);
    n.add_action(Action::Focus);
    n
}
pub fn tree(app: &App) -> TreeUpdate {
    let now = Instant::now();
    let mut root = Node::new(Role::Window);
    root.set_label(smooth_core::NAME);
    let mut nodes = vec![];
    let mut focus = ROOT;
    let on = app.focused();
    let places = all(app);
    for (n, p) in app.pieces.iter().enumerate() {
        let own: Vec<_> = places.iter().filter(|x| x.1 == n).collect();
        if own.is_empty() {
            continue;
        }
        let at = p.on(now, p.page.size);
        let id = number(&p.what, "", usize::MAX);
        let mut group = Node::new(Role::Group);
        for (id, _, s) in own {
            let mut one = node(app, s);
            let r = s.r.offset(at.0, at.1 - app.up()).scale(app.factor());
            one.set_bounds(accesskit::Rect { x0: r.x.into(), y0: r.y.into(), x1: r.right().into(), y1: r.bottom().into() });
            let here = match &on {
                Some((k, f)) => *k == n && f.label == s.label && f.r.x == s.r.x && f.r.y == s.r.y,
                None => matches!(s.act, Act::Field(f) if app.st.field == Some(f)),
            };
            if here {
                focus = *id;
            }
            group.push_child(*id);
            nodes.push((*id, one));
        }
        root.push_child(id);
        nodes.push((id, group));
    }
    let mut group: Option<(String, Node)> = None;
    let mut close = |g: Option<(String, Node)>, nodes: &mut Vec<(NodeId, Node)>| {
        if let Some((place, g)) = g {
            let id = number(&place, "", usize::MAX);
            root.push_child(id);
            nodes.push((id, g));
        }
    };
    for (id, place, s, r) in beside(app) {
        if group.as_ref().is_none_or(|g| g.0 != place) {
            close(group.take(), &mut nodes);
            group = Some((place, Node::new(Role::Group)));
        }
        let mut one = node(app, &s);
        let r = r.scale(app.factor());
        one.set_bounds(accesskit::Rect { x0: r.x.into(), y0: r.y.into(), x1: r.right().into(), y1: r.bottom().into() });
        if let Some(g) = &mut group {
            g.1.push_child(id);
        }
        nodes.push((id, one));
    }
    close(group, &mut nodes);
    // What the pill says for a moment is read out as well.
    let mut news = Node::new(Role::Label);
    news.set_live(Live::Polite);
    news.set_value(app.st.toast.as_ref().map_or(String::new(), |t| format!("{} {}", t.note.title, t.note.body).trim().to_string()));
    root.push_child(NEWS);
    nodes.push((NEWS, news));
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}
impl App {
    pub fn reader_wants(&mut self, id: u64, wish: Wish, now: Instant) {
        let Some((n, s)) = all(self).into_iter().find(|x| x.0 .0 == id).map(|x| (x.1, x.2.clone())) else {
            if let Some((_, _, s, r)) = beside(self).into_iter().find(|x| x.0 .0 == id) {
                match (wish, s.act) {
                    (Wish::More, Act::Slide(to)) => self.slide(&to, (s.value + 0.05).min(1.0)),
                    (Wish::Less, Act::Slide(to)) => self.slide(&to, (s.value - 0.05).max(0.0)),
                    (Wish::Press, Act::Slide(_)) => {}
                    (Wish::Press, act) => self.act(act, r, now),
                    _ => {}
                }
                self.touch(topic::VIEW);
                return self.arrange(now);
            }
            // Somebody begins to listen: all is told with the next picture.
            self.fresh = true;
            return;
        };
        self.focus_on(n, &s, now);
        match wish {
            Wish::Focus => {}
            Wish::More => drop(self.nudge(0.05)),
            Wish::Less => drop(self.nudge(-0.05)),
            Wish::Press => {
                let at = self.pieces[n].on(now, self.pieces[n].page.size);
                if !matches!(s.act, Act::Slide(_)) {
                    self.act(s.act, s.r.offset(at.0, at.1), now);
                }
            }
        }
        self.arrange(now);
    }
}
#[cfg(test)]
#[test]
fn the_same_thing_keeps_its_number() {
    let a = number(&What::Home, "Mute", 0);
    assert_eq!(a, number(&What::Home, "Mute", 0));
    assert!(a != number(&What::Home, "Mute", 1) && a != number(&What::Day, "Mute", 0) && a.0 > NEWS.0);
}
