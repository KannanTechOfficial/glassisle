//! The key that opens Start. Plasma has it already and tells everybody when it is pressed, so nothing has to be set for it.
use crate::Post;

pub fn start(post: Post<()>) {
    let args = &[
        "--user",
        "--json=short",
        "monitor",
        "--match",
        "type='signal',interface='org.kde.kglobalaccel.Component',member='globalShortcutPressed',arg0='plasmashell',arg1='activate application launcher'",
    ];
    super::run::follow("busctl", args, move |l| {
        if l.contains("globalShortcutPressed") {
            post(());
        }
    });
}
