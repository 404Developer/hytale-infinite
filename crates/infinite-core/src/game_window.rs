//! Hytale's window while it runs from Hytale: Infinite, and its title. The title is set the way any
//! program can retitle another's window (`WM_SETTEXT`); the player can turn it off in Settings.

/// What Hytale's window is called while it runs from Hytale: Infinite: `brand`, plus the pack
/// unless it is named after the brand itself.
pub fn branded_title(brand: &str, pack: Option<&str>) -> String {
    match pack.map(str::trim).filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(brand)) {
        Some(pack) => format!("{brand} — {pack}"),
        None => brand.to_string(),
    }
}

#[cfg(windows)]
pub use win::GameWindow;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetClassNameW, GetClientRect, GetWindow, GetWindowTextW, GetWindowThreadProcessId,
        IsWindow, IsWindowVisible, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTEXT,
    };
    use windows::core::BOOL;

    /// The window class SDL makes its windows with, Hytale's among them. SDL also gives it, as a
    /// title, to a hidden window it makes for a moment while setting up graphics.
    const SDL_CLASS: &str = "SDL_app";

    /// The game's main window.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct GameWindow(isize);

    impl GameWindow {
        fn hwnd(self) -> HWND {
            HWND(self.0 as *mut c_void)
        }

        /// The main window of process `pid` (the game's) as soon as it exists: its largest
        /// top-level window that is shown, or that SDL made for the game (titled) and is about to
        /// show. Found early, it can be renamed before its own title is seen.
        pub fn of_process(pid: u32) -> Option<Self> {
            struct Search {
                pid: u32,
                best: Option<(isize, i64)>,
            }
            unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
                // SAFETY: lparam is the `Search` passed to EnumWindows below.
                let search = unsafe { &mut *(lparam.0 as *mut Search) };
                // SAFETY: plain window queries on a handle EnumWindows gave us.
                unsafe {
                    let mut owner = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut owner));
                    if owner != search.pid || GetWindow(hwnd, GW_OWNER).is_ok() {
                        return BOOL(1);
                    }
                    if !IsWindowVisible(hwnd).as_bool() {
                        let mut class = [0u16; 32];
                        let n = GetClassNameW(hwnd, &mut class);
                        let title = GameWindow(hwnd.0 as isize).title();
                        if String::from_utf16_lossy(&class[..n.max(0) as usize]) != SDL_CLASS
                            || title.is_empty()
                            || title == SDL_CLASS
                        {
                            return BOOL(1);
                        }
                    }
                    let mut r = RECT::default();
                    let _ = GetClientRect(hwnd, &mut r);
                    let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
                    if search.best.is_none_or(|(_, a)| area > a) {
                        search.best = Some((hwnd.0 as isize, area));
                    }
                }
                BOOL(1)
            }
            let mut search = Search { pid, best: None };
            // SAFETY: `search` outlives the enumeration.
            let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
            search.best.map(|(h, _)| GameWindow(h))
        }

        /// Still there (the game hasn't closed it).
        pub fn is_alive(self) -> bool {
            // SAFETY: plain window query.
            unsafe { IsWindow(Some(self.hwnd())).as_bool() }
        }

        pub fn title(self) -> String {
            let mut buf = [0u16; 512];
            // SAFETY: the buffer outlives the call. For another program's window this reads the
            // title Windows keeps, without waiting on the game.
            let n = unsafe { GetWindowTextW(self.hwnd(), &mut buf) };
            String::from_utf16_lossy(&buf[..n.max(0) as usize])
        }

        /// Retitle the window, as its title bar and the taskbar show it. Gives up after half a
        /// second if the game isn't responding.
        pub fn set_title(self, title: &str) -> bool {
            let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
            let mut result = 0usize;
            // SAFETY: Windows copies the string over to the game; the buffer outlives the call.
            unsafe {
                SendMessageTimeoutW(
                    self.hwnd(),
                    WM_SETTEXT,
                    WPARAM(0),
                    LPARAM(wide.as_ptr() as isize),
                    SMTO_ABORTIFHUNG,
                    500,
                    Some(&mut result),
                )
                .0 != 0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(branded_title("Hytale: Infinite", None), "Hytale: Infinite");
        assert_eq!(branded_title("Hytale: Infinite", Some("Skyblock")), "Hytale: Infinite — Skyblock");
        assert_eq!(branded_title("Hytale: Infinite", Some(" hytale: infinite ")), "Hytale: Infinite");
        assert_eq!(branded_title("Hytale: Infinite", Some("  ")), "Hytale: Infinite");
    }
}
