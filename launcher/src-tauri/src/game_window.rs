//! While the official Hytale: Infinite pack plays (Windows): calls Hytale's window "Hytale:
//! Infinite", builds our animated logo into its main and pause menus, and adds a note to the Mods tab of its
//! world settings, for as long as it runs (see `infinite_core::menu_logo` and
//! `infinite_core::mods_note`). The plain game and other packs keep Hytale's own look.

use infinite_core::menu_logo::{self, Sheet};
use infinite_core::mods_note;

use crate::state::AppState;

/// Our logo as a sprite sheet for Hytale's menus: the emblem with the airship flying round it, at 12
/// frames a second. Made from `src/assets/logo/orbit.webm` by `scripts/menu-logo-sheet.mjs`; change
/// both together.
pub const MENU_LOGO: Sheet<'static> = Sheet {
    png: include_bytes!("../assets/menu-logo@2x.png"),
    frame_width: 528,
    frame_height: 346,
    per_row: 9,
    frames: 90,
    fps: 12,
    inset_left: 47,
};

/// Put Hytale's menus back if a session that was cut short (a crash, a power cut) left our changes
/// on them: the logo, and the note on the Mods tab. For when the official pack isn't playing.
pub fn restore_menus(state: &AppState) {
    let Some(game) = state.environment().game else { return };
    match menu_logo::restore(&game.game_dir) {
        Ok(true) => tracing::info!("put Hytale's menus back after an interrupted session"),
        Ok(false) => {}
        Err(e) => tracing::warn!("couldn't put Hytale's menus back: {e}"),
    }
    match mods_note::restore(&game.game_dir) {
        Ok(true) => tracing::info!("took our note off Hytale's Mods tab after an interrupted session"),
        Ok(false) => {}
        Err(e) => tracing::warn!("couldn't take our note off Hytale's Mods tab: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::MENU_LOGO;

    #[test]
    fn the_sheet_matches_its_description() {
        let png = MENU_LOGO.png;
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        let rows = MENU_LOGO.frames.div_ceil(MENU_LOGO.per_row);
        assert_eq!((width, height), (MENU_LOGO.per_row * MENU_LOGO.frame_width, rows * MENU_LOGO.frame_height));
    }
}

#[cfg(windows)]
pub use watch::spawn;

#[cfg(windows)]
mod watch {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use infinite_core::game_window::{GameWindow, branded_title};
    use infinite_core::launch::VANILLA_TARGET;
    use infinite_core::settings::Settings;
    use infinite_core::{hytale, menu_logo, mods_note};
    use tauri::{AppHandle, Manager};

    use super::MENU_LOGO;
    use crate::state::AppState;

    const BRAND: &str = "Hytale: Infinite";

    /// Whether launching `target` wears our branding in the game: only the official pack does.
    fn is_branded(state: &AppState, target: &str) -> bool {
        target != VANILLA_TARGET && state.store.load(target).is_ok_and(|i| i.is_official_pack())
    }

    const TICK: Duration = Duration::from_millis(100);
    /// While the game is starting and its window isn't there yet: often, so the window is renamed
    /// as soon as it exists, before its own title is seen.
    const QUICK_TICK: Duration = Duration::from_millis(15);
    /// For how long after the game starts to look for its window that often.
    const QUICK_FOR: Duration = Duration::from_secs(60);
    /// How often to re-read the settings and check the game is still running.
    const SLOW_EVERY: Duration = Duration::from_secs(1);

    /// Follow the game for the launch session that started at `session`, if it is the official
    /// pack's. Any other launch looks like the plain game: changes an interrupted session left on
    /// Hytale's menus come off, and the window keeps its own title.
    pub fn spawn(app: AppHandle, session: u64) {
        let state = app.state::<AppState>();
        let branded = state
            .active_session()
            .filter(|a| a.session.started_at == session)
            .is_some_and(|a| is_branded(&state, &a.session.target));
        if !branded {
            super::restore_menus(&state);
            return;
        }
        std::thread::spawn(move || Watch::new(app, session).run());
    }

    fn due(last: &mut Option<Instant>, every: Duration) -> bool {
        if last.is_some_and(|t| t.elapsed() < every) {
            return false;
        }
        *last = Some(Instant::now());
        true
    }

    struct Watch {
        app: AppHandle,
        session: u64,
        title: String,
        game_dir: Option<PathBuf>,
        settings: Settings,
        /// The game's process at the last look, and since when it has been running.
        process: Option<(u32, Instant)>,
        looked: bool,
        /// Our logo is on Hytale's menu, to be put back when the game exits.
        logo_applied: bool,
        /// Our note is on the Mods tab of Hytale's world settings, to be taken out when it exits.
        note_applied: bool,
        window: Option<GameWindow>,
        /// The game's own title, to put back if renaming is turned off meanwhile.
        original_title: Option<String>,
        last_slow: Option<Instant>,
    }

    impl Watch {
        fn new(app: AppHandle, session: u64) -> Self {
            let state = app.state::<AppState>();
            let pack = state
                .active_session()
                .map(|a| a.session.target)
                .filter(|t| t != VANILLA_TARGET)
                .and_then(|t| state.store.load(&t).ok())
                .map(|i| i.name);
            let game_dir = state.environment().game.map(|g| g.game_dir);
            Self {
                session,
                title: branded_title(BRAND, pack.as_deref()),
                // A session picked up again after a restart may have our changes in place already.
                logo_applied: game_dir.as_deref().is_some_and(menu_logo::is_applied),
                note_applied: game_dir.as_deref().is_some_and(mods_note::is_applied),
                game_dir,
                settings: state.settings(),
                process: None,
                looked: false,
                window: None,
                original_title: None,
                last_slow: None,
                app,
            }
        }

        fn session_is_on(&self) -> bool {
            self.app.state::<AppState>().active_session().is_some_and(|a| a.session.started_at == self.session)
        }

        fn run(mut self) {
            while self.session_is_on() {
                let soon = self.tick();
                std::thread::sleep(if soon { QUICK_TICK } else { TICK });
            }
            self.finish();
        }

        /// One look. `true` to look again soon: the game is starting and its window isn't there yet.
        fn tick(&mut self) -> bool {
            let slow = due(&mut self.last_slow, SLOW_EVERY);
            if slow {
                self.settings = self.app.state::<AppState>().settings();
            }

            // The game's process, looked at closely until it starts: our changes must be on its
            // menus before it reads its interface files, a few seconds in.
            if slow || self.process.is_none() {
                let pid = hytale::game_pid();
                if pid != self.process.map(|(p, _)| p) {
                    if self.process.is_some() {
                        self.restore_menus();
                    }
                    self.process = pid.map(|p| (p, Instant::now()));
                    // Running at the first look, it started before the app did (the app restarted
                    // mid-session): too late for the menus.
                    if pid.is_some() && self.looked {
                        self.game_started();
                    }
                }
                self.looked = true;
            }

            // The game's window, as soon as it exists (before it shows, if we're quick), and its
            // title. The game renames it when it next handles its messages.
            if self.window.is_some_and(|w| !w.is_alive()) {
                self.window = None;
                self.original_title = None;
            }
            if self.window.is_none()
                && let Some((pid, _)) = self.process
            {
                self.window = GameWindow::of_process(pid);
            }
            if let Some(window) = self.window {
                self.retitle(window);
            }
            self.window.is_none() && self.process.is_some_and(|(_, since)| since.elapsed() < QUICK_FOR)
        }

        fn game_started(&mut self) {
            let Some(game_dir) = self.game_dir.clone() else { return };
            if self.settings.show_menu_logo {
                match menu_logo::apply(&game_dir, &MENU_LOGO) {
                    Ok(true) => {
                        self.logo_applied = true;
                        tracing::info!("our logo is on Hytale's main and pause menus while it runs");
                    }
                    Ok(false) => {
                        tracing::warn!("Hytale's home page isn't laid out as expected, so it keeps its own logo")
                    }
                    Err(e) => tracing::warn!("couldn't put our logo on Hytale's menus: {e}"),
                }
            }
            // Not a look but how the pack's mods work, so it doesn't depend on the settings.
            match mods_note::apply(&game_dir) {
                Ok(true) => {
                    self.note_applied = true;
                    tracing::info!("our note is on the Mods tab of Hytale's world settings while it runs");
                }
                Ok(false) => {
                    tracing::warn!("Hytale's world settings aren't laid out as expected, so the Mods tab has no note")
                }
                Err(e) => tracing::warn!("couldn't add our note to Hytale's Mods tab: {e}"),
            }
        }

        /// Undo our changes to Hytale's menus. What can't be undone yet is tried again when the
        /// session ends, and at the next start.
        fn restore_menus(&mut self) {
            let Some(game_dir) = self.game_dir.clone() else { return };
            if self.logo_applied {
                match menu_logo::restore(&game_dir) {
                    Ok(_) => self.logo_applied = false,
                    Err(e) => tracing::warn!("couldn't put Hytale's menus back yet: {e}"),
                }
            }
            if self.note_applied {
                match mods_note::restore(&game_dir) {
                    Ok(_) => self.note_applied = false,
                    Err(e) => tracing::warn!("couldn't take our note off Hytale's Mods tab yet: {e}"),
                }
            }
        }

        fn retitle(&mut self, window: GameWindow) {
            let current = window.title();
            if self.settings.rename_game_window {
                if current != self.title {
                    if !current.is_empty() {
                        self.original_title.get_or_insert(current);
                    }
                    window.set_title(&self.title);
                }
            } else if let Some(original) = self.original_title.take()
                && current == self.title
            {
                window.set_title(&original);
            }
        }

        fn finish(mut self) {
            self.restore_menus();
            // Hytale still open (the session ended some other way): give it its title back.
            if let (Some(window), Some(original)) = (self.window, self.original_title.take())
                && window.is_alive()
                && window.title() == self.title
            {
                window.set_title(&original);
            }
        }
    }
}
