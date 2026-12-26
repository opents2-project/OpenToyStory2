//! Per-platform folders the engine and the launcher agree on.
//!
//! | | Windows | macOS | Linux |
//! |---|---|---|---|
//! | game (default) | `%APPDATA%\OpenToyStory2\game`, else `C:\Program Files\Disney Interactive\Toy Story 2` | `~/Library/Application Support/OpenToyStory2/game` | `$XDG_DATA_HOME/opents2/game` |
//! | saves | `%APPDATA%\ts2-rust` | `~/Library/Application Support/ts2-rust` | `$XDG_DATA_HOME/ts2-rust` |
//!
//! On every system the launcher can copy `toy2.exe` and `data/` from the player's disc (or
//! disc image) into the `game` folder (the launcher's `iso::copy_game`), so the original
//! installer isn't needed. On Windows a retail install still works: the copy is used when it
//! exists, else the retail install folder.
use std::path::PathBuf;

/// Where the retail installer puts the game on Windows.
pub const WINDOWS_GAME_DIR: &str = r"C:\Program Files\Disney Interactive\Toy Story 2";

/// The per-user application-data folder: `%APPDATA%`, `~/Library/Application Support`, or
/// `$XDG_DATA_HOME` (default `~/.local/share`). None when the variables it needs are unset.
pub fn app_data() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(all(unix, not(target_os = "macos")))]
    return std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    #[allow(unreachable_code)]
    None
}

/// The folder the launcher copies the game into on macOS and Linux.
pub fn imported_game_dir() -> PathBuf {
    let name = if cfg!(any(windows, target_os = "macos")) { "OpenToyStory2" } else { "opents2" };
    app_data().unwrap_or_else(|| PathBuf::from(".")).join(name).join("game")
}

/// The game folder used when neither the command line nor `TS2_GAME_DIR` names one: the
/// copy made from the disc, or on Windows, when there is no copy, the retail install.
pub fn default_game_dir() -> PathBuf {
    let imported = imported_game_dir();
    if cfg!(windows) && !imported.join("toy2.exe").is_file() { PathBuf::from(WINDOWS_GAME_DIR) } else { imported }
}

/// `TS2_GAME_DIR`, else [`default_game_dir`].
pub fn game_dir_from_env() -> PathBuf {
    std::env::var_os("TS2_GAME_DIR").map(PathBuf::from).unwrap_or_else(default_game_dir)
}

/// Where saves go when `TS2_SAVE_DIR` is unset.
pub fn default_save_dir() -> PathBuf {
    app_data().unwrap_or_else(|| PathBuf::from(".")).join("ts2-rust")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_per_user_off_windows() {
        if cfg!(windows) {
            assert!([PathBuf::from(WINDOWS_GAME_DIR), imported_game_dir()].contains(&default_game_dir()));
        } else {
            assert!(default_game_dir().ends_with("game"));
            assert!(!default_game_dir().to_string_lossy().contains('\\'));
        }
        assert!(default_save_dir().ends_with("ts2-rust"));
    }
}
