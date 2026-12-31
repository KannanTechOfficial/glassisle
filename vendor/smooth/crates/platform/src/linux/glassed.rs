/// The file name of a program, in small letters.
pub fn file_of(exe: &str) -> String {
    exe.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase()
}

/// Does a program with a window on the taskbar count among the others?
pub fn is_other(_exe: &str) -> bool {
    // Glass behind the windows of others is a thing of Windows.
    false
}

/// Where the shops for games put them.
const GAMES: [&str; 9] =
    ["\\steamapps\\common\\", "\\epic games\\", "\\riot games\\", "\\ea games\\", "\\origin games\\", "\\ubisoft game launcher\\games\\", "\\gog games\\", "\\gog galaxy\\games\\", "\\xboxgames\\"];
/// The windows of what most games are made with: Unreal, Unity, Source, GTA and FiveM, Minecraft.
const ENGINES: [&str; 8] = ["UnrealWindow", "UnityWndClass", "Valve001", "SDL_app", "SDL_Window", "grcWindow", "GLFW30", "LWJGL"];

/// Games are left alone: they need every frame, and some look for programs that change their windows.
pub fn is_game(class: &str, exe: &str, known: &[String]) -> bool {
    let exe = exe.replace('/', "\\").to_lowercase();
    if class.starts_with("steam_app_") {
        return true;
    }
    // The shop itself is not a game.
    let shop = exe.contains("\\epic games\\launcher\\") || exe.contains("\\riot games\\riot client\\");
    ENGINES.contains(&class) || !shop && GAMES.iter().any(|g| exe.contains(g)) || known.iter().any(|g| exe.ends_with(&g.to_lowercase()))
}
