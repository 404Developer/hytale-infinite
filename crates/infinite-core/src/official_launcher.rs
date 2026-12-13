//! Driving the official Hytale Launcher, so one click on PLAY in Hytale: Infinite starts the game.
//!
//! The EULA requires Hytale to be installed and signed in to through the official Hytale
//! Launcher, and the game only gets its sign-in from it. So we never start the game ourselves:
//! we start the official launcher out of sight and press its PLAY button the way a screen reader
//! would, through Windows UI Automation. Sign-in, updates and starting the game all stay with the
//! official launcher. When it needs the player (to sign in, say) it is brought on screen instead.
//!
//! Only Windows is supported. Elsewhere [`SUPPORTED`] is false and the official launcher is shown
//! as usual for the player to press PLAY.

/// Whether this platform can drive the official launcher.
pub const SUPPORTED: bool = cfg!(windows);

/// The official launcher's executable name.
pub const EXE_NAME: &str = "hytale-launcher.exe";
/// Window class of the official launcher's main window (it's a Wails app).
pub const WINDOW_CLASS: &str = "WailsWebviewWindow";
/// HTML class of the main part of its PLAY / UPDATE split button.
const MAIN_BUTTON_CLASS: &str = "hybutton-split__main";

/// What the official launcher is showing, as far as starting the game goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LauncherView {
    /// Nothing we recognise yet (still loading, or a screen we don't know).
    Unknown,
    /// Signed out: it shows "Sign in".
    SignIn,
    /// The game screen, with its main button.
    Main(MainButton),
}

/// The official launcher's main button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MainButton {
    /// PLAY, ready to press.
    Play,
    /// UPDATE: Hytale needs an update before it can start.
    Update,
    /// Working: disabled, or offering to cancel an install or update in progress.
    Busy,
    /// Anything else, such as INSTALL.
    Other(String),
}

impl MainButton {
    pub fn classify(label: &str, enabled: bool) -> Self {
        let label = label.trim().to_ascii_uppercase();
        if !enabled {
            return MainButton::Busy;
        }
        match label.as_str() {
            "PLAY" => MainButton::Play,
            "UPDATE" | "INSTALL UPDATE" => MainButton::Update,
            "CANCEL" | "CANCELLING" | "PAUSE" | "RESUME" => MainButton::Busy,
            _ => MainButton::Other(label),
        }
    }
}

/// One accessible element of the official launcher's page: its HTML classes, name and state.
#[derive(Debug, Clone, Default)]
pub struct Control {
    pub class: String,
    pub name: String,
    pub enabled: bool,
}

impl Control {
    fn has_class(&self, wanted: &str) -> bool {
        self.class.split_whitespace().any(|c| c == wanted)
    }
}

/// Work out what the official launcher shows from its page's controls. Returns the view and the
/// index of the main button, if there is one.
pub fn classify(controls: &[Control]) -> (LauncherView, Option<usize>) {
    if let Some(i) = controls.iter().position(|c| c.has_class(MAIN_BUTTON_CLASS)) {
        let c = &controls[i];
        return (LauncherView::Main(MainButton::classify(&c.name, c.enabled)), Some(i));
    }
    if controls.iter().any(|c| c.name.trim().eq_ignore_ascii_case("sign in")) {
        return (LauncherView::SignIn, None);
    }
    (LauncherView::Unknown, None)
}

#[cfg(windows)]
pub use win::{Automation, LauncherWindow, Screen, Tucked, spawn_hidden};

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Threading::{
        CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern, TreeScope_Descendants,
        UIA_InvokePatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE,
        SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };
    use windows::core::{BOOL, PCWSTR, PWSTR};

    use super::{Control, EXE_NAME, LauncherView, WINDOW_CLASS, classify};
    use crate::error::{Error, IoContext, Result};

    /// Far left of and above any monitor: a window here is live but nobody sees it.
    const OUT_OF_SIGHT: i32 = -20000;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    fn win_err(e: windows::core::Error) -> Error {
        Error::Other(format!("Windows: {e}"))
    }

    /// Start the official launcher without showing its window.
    pub fn spawn_hidden(path: &Path) -> Result<()> {
        let app = wide(path.as_os_str());
        let mut cmdline: Vec<u16> = format!("\"{}\"", path.display()).encode_utf16().chain(Some(0)).collect();
        let dir = path.parent().map(|d| wide(d.as_os_str()));
        let startup = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_HIDE.0 as u16,
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: every pointer refers to a live, NUL-terminated buffer or struct of the right type.
        unsafe {
            CreateProcessW(
                PCWSTR(app.as_ptr()),
                Some(PWSTR(cmdline.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                &startup,
                &mut info,
            )
            .map_err(std::io::Error::from)
            .at(path)?;
            let _ = CloseHandle(info.hProcess);
            let _ = CloseHandle(info.hThread);
        }
        Ok(())
    }

    fn process_is_official_launcher(pid: u32) -> bool {
        crate::win32::process_exe_is(pid, EXE_NAME)
    }

    /// Where the window was before we moved it out of sight.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Tucked {
        x: i32,
        y: i32,
        ex_style: isize,
    }

    /// The official launcher's main window.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LauncherWindow(isize);

    impl LauncherWindow {
        fn hwnd(self) -> HWND {
            HWND(self.0 as *mut c_void)
        }

        /// The official launcher's main window, shown or not.
        pub fn find() -> Option<Self> {
            unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
                // SAFETY: lparam is the `Option<isize>` passed to EnumWindows below.
                let found = unsafe { &mut *(lparam.0 as *mut Option<isize>) };
                let mut class = [0u16; 64];
                // SAFETY: plain window queries on a handle EnumWindows gave us.
                let n = unsafe { GetClassNameW(hwnd, &mut class) };
                if n > 0 && String::from_utf16_lossy(&class[..n as usize]) == WINDOW_CLASS {
                    let mut pid = 0u32;
                    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
                    if process_is_official_launcher(pid) {
                        *found = Some(hwnd.0 as isize);
                        return BOOL(0);
                    }
                }
                BOOL(1)
            }
            let mut found: Option<isize> = None;
            // SAFETY: `found` outlives the enumeration. EnumWindows reports an error when the
            // callback stops early, which is expected.
            let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut found as *mut Option<isize> as isize)) };
            found.map(LauncherWindow)
        }

        fn rect(self) -> RECT {
            let mut r = RECT::default();
            // SAFETY: `r` is a valid out pointer.
            let _ = unsafe { GetWindowRect(self.hwnd(), &mut r) };
            r
        }

        /// Shown and not minimized (it may still be out of sight).
        pub fn is_open(self) -> bool {
            // SAFETY: plain window queries.
            unsafe { IsWindowVisible(self.hwnd()).as_bool() && !IsIconic(self.hwnd()).as_bool() }
        }

        /// Moved out of sight by us (possibly by an earlier run that didn't get to put it back).
        pub fn is_out_of_sight(self) -> bool {
            let r = self.rect();
            r.right <= OUT_OF_SIGHT / 2 && r.bottom <= OUT_OF_SIGHT / 2
        }

        /// Make its page live without the player seeing it: shown, but off screen, without a
        /// taskbar button and without taking focus. Returns how to put it back.
        pub fn tuck_away(self) -> Tucked {
            let h = self.hwnd();
            // SAFETY: plain window calls on the launcher's top-level window.
            unsafe {
                if IsIconic(h).as_bool() {
                    // Restoring a minimized window would flash it on screen; hide it first.
                    let _ = ShowWindow(h, SW_HIDE);
                }
                let r = self.rect();
                let ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE);
                self.tuck(ex_style);
                Tucked { x: r.left, y: r.top, ex_style }
            }
        }

        /// Tuck it away again if it has hidden itself, and say whether it had. Started hidden, it
        /// hides itself once more when its page has loaded, which can be after we tucked it away;
        /// a hidden window shows no page to read. A minimized one is left be: shown again, it
        /// would come back where it was, on screen.
        pub fn keep_tucked(self) -> bool {
            let h = self.hwnd();
            // SAFETY: plain window calls on the launcher's top-level window.
            unsafe {
                if IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                    return false;
                }
                self.tuck(GetWindowLongPtrW(h, GWL_EXSTYLE));
            }
            true
        }

        /// Off screen, shown, without a taskbar button and without taking focus.
        fn tuck(self, ex_style: isize) {
            let h = self.hwnd();
            // SAFETY: plain window calls on the launcher's top-level window.
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
                SetWindowLongPtrW(
                    h,
                    GWL_EXSTYLE,
                    (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize),
                );
                let _ =
                    SetWindowPos(h, None, OUT_OF_SIGHT, OUT_OF_SIGHT, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
        }

        /// Put it on screen, centred on the monitor the player is using, in front.
        pub fn bring_out(self, tucked: Option<Tucked>) {
            let h = self.hwnd();
            // SAFETY: plain window calls; out pointers are valid locals.
            unsafe {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                    let _ = SetForegroundWindow(h);
                    return;
                }
                let _ = ShowWindow(h, SW_HIDE);
                if let Some(t) = tucked {
                    SetWindowLongPtrW(h, GWL_EXSTYLE, t.ex_style);
                } else {
                    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
                    SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_TOOLWINDOW.0 as isize));
                }
                let r = self.rect();
                let (w, ht) = (r.right - r.left, r.bottom - r.top);
                let mut cursor = POINT::default();
                let _ = GetCursorPos(&mut cursor);
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                    let wa = mi.rcWork;
                    let x = wa.left + ((wa.right - wa.left) - w).max(0) / 2;
                    let y = wa.top + ((wa.bottom - wa.top) - ht).max(0) / 2;
                    let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
                let _ = ShowWindow(h, SW_SHOWNORMAL);
                let _ = SetForegroundWindow(h);
            }
        }

        /// Ask it to quit, the same as its own close button. A tucked-away window is put back
        /// first, so nothing odd is remembered for next time.
        pub fn close(self, tucked: Option<Tucked>) {
            let h = self.hwnd();
            // SAFETY: plain window calls.
            unsafe {
                if let Some(t) = tucked {
                    let _ = ShowWindow(h, SW_HIDE);
                    SetWindowLongPtrW(h, GWL_EXSTYLE, t.ex_style);
                    let _ = SetWindowPos(h, None, t.x, t.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Initialises COM for the current thread and undoes it when dropped.
    struct ComGuard;

    impl Drop for ComGuard {
        fn drop(&mut self) {
            // SAFETY: balances the successful CoInitializeEx in `Automation::new`.
            unsafe { CoUninitialize() };
        }
    }

    /// Windows UI Automation, for reading and pressing the official launcher's buttons. Create it
    /// on the thread that uses it.
    pub struct Automation {
        uia: IUIAutomation,
        _com: ComGuard,
    }

    impl Automation {
        pub fn new() -> Result<Self> {
            // SAFETY: COM is initialised before creating the object and uninitialised after it is
            // released (fields drop in order).
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(win_err)?;
                let com = ComGuard;
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(win_err)?;
                Ok(Self { uia, _com: com })
            }
        }

        /// Read what the window shows. A window that is hidden or minimized has no readable page.
        pub fn read(&self, window: LauncherWindow) -> Screen {
            match self.controls(window) {
                Ok((controls, elements)) => {
                    let (view, main) = classify(&controls);
                    Screen { view, main: main.map(|i| elements[i].clone()) }
                }
                Err(err) => {
                    tracing::debug!("reading the Hytale Launcher failed: {err}");
                    Screen { view: LauncherView::Unknown, main: None }
                }
            }
        }

        fn controls(&self, window: LauncherWindow) -> windows::core::Result<(Vec<Control>, Vec<IUIAutomationElement>)> {
            // SAFETY: COM calls on objects created on this thread.
            unsafe {
                let root = self.uia.ElementFromHandle(window.hwnd())?;
                let all = root.FindAll(TreeScope_Descendants, &self.uia.CreateTrueCondition()?)?;
                let n = all.Length()?.max(0);
                let mut controls = Vec::with_capacity(n as usize);
                let mut elements = Vec::with_capacity(n as usize);
                for i in 0..n {
                    let el = all.GetElement(i)?;
                    controls.push(Control {
                        class: el.CurrentClassName().map(|s| s.to_string()).unwrap_or_default(),
                        name: el.CurrentName().map(|s| s.to_string()).unwrap_or_default(),
                        enabled: el.CurrentIsEnabled().map(|b| b.as_bool()).unwrap_or(false),
                    });
                    elements.push(el);
                }
                Ok((controls, elements))
            }
        }
    }

    /// What the official launcher shows, with a handle on its main button.
    pub struct Screen {
        pub view: LauncherView,
        main: Option<IUIAutomationElement>,
    }

    impl Screen {
        /// Press the main button (PLAY or UPDATE), like a click.
        pub fn press_main(&self) -> Result<bool> {
            let Some(el) = &self.main else { return Ok(false) };
            // SAFETY: COM calls on an element read on this thread.
            unsafe {
                let invoke: IUIAutomationInvokePattern =
                    el.GetCurrentPatternAs(UIA_InvokePatternId).map_err(win_err)?;
                invoke.Invoke().map_err(win_err)?;
            }
            Ok(true)
        }
    }

    #[cfg(test)]
    mod tests {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SW_MINIMIZE, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
        };
        use windows::core::w;

        use super::*;

        /// A hidden window of our own, standing in for the official launcher's.
        struct StandIn(LauncherWindow);

        impl StandIn {
            fn new() -> Self {
                // SAFETY: a top-level window of a built-in class, with no parent, menu or data.
                let h = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("STATIC"),
                        w!("stand-in"),
                        WS_OVERLAPPEDWINDOW,
                        100,
                        100,
                        400,
                        300,
                        None,
                        None,
                        None,
                        None,
                    )
                }
                .expect("a window");
                Self(LauncherWindow(h.0 as isize))
            }
        }

        impl Drop for StandIn {
            fn drop(&mut self) {
                // SAFETY: destroyed on the thread that made it.
                let _ = unsafe { DestroyWindow(self.0.hwnd()) };
            }
        }

        #[test]
        fn a_window_that_hides_itself_is_tucked_away_again() {
            let stand_in = StandIn::new();
            let w = stand_in.0;
            let tucked = w.tuck_away();
            assert!(w.is_open() && w.is_out_of_sight());
            assert!(!w.keep_tucked(), "nothing to do while it shows");

            // As the official launcher does when its page has loaded: it hides itself, and may
            // move back on screen meanwhile.
            // SAFETY: plain window calls on our own window.
            unsafe {
                let _ = ShowWindow(w.hwnd(), SW_HIDE);
                let _ = SetWindowPos(w.hwnd(), None, 100, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            assert!(w.keep_tucked());
            assert!(w.is_open() && w.is_out_of_sight());
            // SAFETY: a plain window query.
            let ex_style = unsafe { GetWindowLongPtrW(w.hwnd(), GWL_EXSTYLE) };
            assert_ne!(ex_style & WS_EX_TOOLWINDOW.0 as isize, 0, "still no taskbar button");
            assert_eq!((tucked.x, tucked.y), (100, 100), "where it goes back to is kept");
        }

        #[test]
        fn a_minimized_window_is_left_be() {
            let stand_in = StandIn::new();
            let w = stand_in.0;
            w.tuck_away();
            // SAFETY: plain window calls on our own window.
            unsafe {
                let _ = ShowWindow(w.hwnd(), SW_MINIMIZE);
                let _ = ShowWindow(w.hwnd(), SW_HIDE);
            }
            assert!(!w.keep_tucked());
            // SAFETY: a plain window query.
            assert!(!unsafe { IsWindowVisible(w.hwnd()) }.as_bool());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(class: &str, name: &str, enabled: bool) -> Control {
        Control { class: class.into(), name: name.into(), enabled }
    }

    #[test]
    fn main_button_labels() {
        assert_eq!(MainButton::classify("PLAY", true), MainButton::Play);
        assert_eq!(MainButton::classify(" Play ", true), MainButton::Play);
        assert_eq!(MainButton::classify("PLAY", false), MainButton::Busy);
        assert_eq!(MainButton::classify("Update", true), MainButton::Update);
        assert_eq!(MainButton::classify("CANCEL", true), MainButton::Busy);
        assert_eq!(MainButton::classify("Install", true), MainButton::Other("INSTALL".into()));
    }

    #[test]
    fn classify_screens() {
        // As read from the official launcher's game screen.
        let main = [
            c("window-header__button window-header__button--close", "Close", true),
            c("hybutton-split hybutton-split--primary play-hytale__button", "", true),
            c("hybutton-split__main", "PLAY", true),
            c("hybutton-split__action", "Settings", true),
        ];
        assert_eq!(classify(&main), (LauncherView::Main(MainButton::Play), Some(2)));

        let signed_out = [c("button button--primary", "Sign in", true)];
        assert_eq!(classify(&signed_out), (LauncherView::SignIn, None));

        // Class names must match whole tokens.
        let other = [c("hybutton-split__main-icon", "PLAY", true)];
        assert_eq!(classify(&other), (LauncherView::Unknown, None));
        assert_eq!(classify(&[]), (LauncherView::Unknown, None));
    }
}
