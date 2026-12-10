//! Hytale: Infinite's animated logo, built into Hytale's own menus while the game runs from here:
//! the main menu and the pause menu.
//!
//! Hytale's home page (`MainMenu/HomePage.ui` among the game's interface files) and its pause menu
//! (`InGame/Overlays/MenuOverlay.ui`) draw its logo as `Group #Logo` with a background image, and
//! its menus can play sprite sheets (`Sprite`, the element of Hytale's own loading spinner and event
//! banners). So while the game runs from here, `#Logo` is emptied and shrunk to nothing (in case the
//! game changes its picture at runtime) and a group of ours plays our sheet in its place. The sheet
//! goes beside Hytale's own, in `BigSpriteSheets`.
//!
//! The game reads its interface files once, as it starts (it logs "Interface loaded."), so the
//! change is made as soon as its process appears, once the official launcher is done with the
//! files, and undone when it exits. The changed page carries Hytale's original group, hex-encoded
//! in a comment, so it can always be put back exactly, even after a crash.
//!
//! Only the player's own copy of the game changes, and the only file added is our own image:
//! nothing of Hytale's is ever shipped (the EULA allows making and using mods, §3.1, but not
//! sharing the game's files, §3.3).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::atomic_write;
use crate::ui_files::{element_span, interface_dir, newline};

/// Our sheet's file, beside Hytale's own sheets. Like those, only the "@2x" file exists.
const SHEET_FILE: &str = "HytaleInfiniteLogo@2x.png";
/// How the home page refers to the sheet: from its own folder, without the "@2x" (the game adds it).
const SHEET_REF: &str = "../BigSpriteSheets/HytaleInfiniteLogo.png";
/// How the pause menu refers to it, from its folder two levels down.
const PAUSE_SHEET_REF: &str = "../../BigSpriteSheets/HytaleInfiniteLogo.png";

/// Starts our part of the home page; Hytale's own group follows it, hex-encoded.
const BEGIN: &str =
    "// Hytale: Infinite's logo, while the game runs from Hytale: Infinite. Hytale's own, hex-encoded: ";
/// Ends our part of the home page.
const END: &str = "// End of Hytale: Infinite's logo";
/// Hytale's logo on its home page.
const LOGO_GROUP: &str = "Group #Logo";

/// How far below the bottom of Hytale's logo ours may reach, in menu units (the menu is laid out
/// for a window 1080 high; its buttons start 30 units below the logo).
const BELOW_HYTALES: f64 = 10.0;

/// How wide Hytale's logo is on its home page, where our sheet's size was chosen. Its pause menu
/// shows the same logo smaller, and ours shrinks with it.
const HOME_LOGO_WIDTH: f64 = 588.0;

/// A sprite sheet of our logo, the way Hytale's menus play them.
#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    /// The PNG, made like Hytale's own "@2x" images: it is shown on the menu at one pixel per
    /// screen pixel in a window 1080 high.
    pub png: &'a [u8],
    /// A frame's size in the PNG, in pixels. Frames run left to right, then down.
    pub frame_width: u32,
    pub frame_height: u32,
    pub per_row: u32,
    pub frames: u32,
    pub fps: u32,
    /// How far into a frame the emblem's left edge is, in pixels (menu units): the room left for
    /// what flies round it. The frame is placed so the emblem lines up with Hytale's logo.
    pub inset_left: u32,
}

fn home_page_path(game_dir: &Path) -> PathBuf {
    interface_dir(game_dir).join("MainMenu").join("HomePage.ui")
}

fn pause_menu_path(game_dir: &Path) -> PathBuf {
    interface_dir(game_dir).join("InGame").join("Overlays").join("MenuOverlay.ui")
}

fn sheet_path(game_dir: &Path) -> PathBuf {
    interface_dir(game_dir).join("BigSpriteSheets").join(SHEET_FILE)
}

/// Put our logo on Hytale's home page and its pause menu, in the install at `game_dir`.
/// `Ok(false)` if the home page isn't laid out as expected (an update changed it), and then nothing
/// was changed. A pause menu an update changed keeps Hytale's logo.
pub fn apply(game_dir: &Path, sheet: &Sheet) -> Result<bool> {
    let home = home_page_path(game_dir);
    // Left over from a session that was cut short: start again from Hytale's own.
    let page = fs::read_to_string(&home).at(&home)?;
    let page = unpatch(&page).unwrap_or(page);
    let Some(patched_home) = patch_home_page(&page, sheet) else { return Ok(false) };
    let pause = pause_menu_path(game_dir);
    let patched_pause = match fs::read_to_string(&pause) {
        Ok(page) => patch_pause_menu(&unpatch(&page).unwrap_or(page), sheet),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(source) => return Err(Error::Io { path: pause, source }),
    };
    // The image first, so no page ever points at one that isn't there.
    atomic_write(&sheet_path(game_dir), sheet.png)?;
    atomic_write(&home, patched_home.as_bytes())?;
    if let Some(patched) = patched_pause {
        atomic_write(&pause, patched.as_bytes())?;
    }
    Ok(true)
}

/// Put Hytale's menus back as they shipped and take our image away. `Ok(true)` if there was
/// anything to undo.
pub fn restore(game_dir: &Path) -> Result<bool> {
    let mut undone = false;
    for path in [home_page_path(game_dir), pause_menu_path(game_dir)] {
        match fs::read_to_string(&path) {
            Ok(page) => {
                if let Some(original) = unpatch(&page) {
                    atomic_write(&path, original.as_bytes())?;
                    undone = true;
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(source) => return Err(Error::Io { path, source }),
        }
    }
    // After the pages, so no page ever points at an image that isn't there.
    let sheet = sheet_path(game_dir);
    match fs::remove_file(&sheet) {
        Ok(()) => undone = true,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(source) => return Err(Error::Io { path: sheet, source }),
    }
    Ok(undone)
}

/// Whether Hytale's menus in the install at `game_dir` carry our logo.
pub fn is_applied(game_dir: &Path) -> bool {
    [home_page_path(game_dir), pause_menu_path(game_dir)]
        .iter()
        .any(|path| fs::read_to_string(path).is_ok_and(|page| page.contains(BEGIN)))
}

/// `page` (Hytale's `HomePage.ui`) with our logo in place of Hytale's, or `None` if it has no
/// `Group #Logo` with an anchor, or carries ours already.
pub fn patch_home_page(page: &str, sheet: &Sheet) -> Option<String> {
    if page.contains(BEGIN) {
        return None;
    }
    let (start, end) = element_span(page, LOGO_GROUP)?;
    let theirs = parse_anchor(&page[start..end])?;
    let (width, height) = (f64::from(sheet.frame_width), f64::from(sheet.frame_height));
    // Our emblem starts where Hytale's logo does on the left, and our frame ends near its bottom,
    // above the buttons.
    let left = (theirs.left - f64::from(sheet.inset_left)).max(0.0).round();
    let top = (theirs.top? + theirs.height + BELOW_HYTALES - height).max(0.0).round();
    let logo = format!("Left: {left}, Top: {top}, Width: 0, Height: 0");
    let ours = format!("Left: {left}, Top: {top}, Width: {width}, Height: {height}");
    Some(replace_logo(page, (start, end), &logo, &ours, (width, height), SHEET_REF, sheet))
}

/// `page` (Hytale's `MenuOverlay.ui`, the pause menu) with our logo in place of Hytale's, or `None`
/// if it has no `Group #Logo` with a size, or carries ours already.
///
/// There the logo heads a column laid out from the top: our frame takes its place at the size the
/// pause menu gives Hytale's logo, and the column stays as long as it was, so its buttons don't
/// move.
pub fn patch_pause_menu(page: &str, sheet: &Sheet) -> Option<String> {
    if page.contains(BEGIN) {
        return None;
    }
    let (start, end) = element_span(page, LOGO_GROUP)?;
    let theirs = parse_anchor(&page[start..end])?;
    let scale = theirs.width / HOME_LOGO_WIDTH;
    let width = (f64::from(sheet.frame_width) * scale).round();
    let height = (f64::from(sheet.frame_height) * scale).round();
    let left = (theirs.left - f64::from(sheet.inset_left) * scale).round();
    let before = theirs.top.unwrap_or(0.0);
    let length = before + theirs.height + theirs.bottom;
    // The frame's bottom a little below where Hytale's logo ended; whatever is left of the column's
    // length goes under it.
    let top = (before + theirs.height + BELOW_HYTALES * scale - height).round();
    let bottom = length - top - height;
    let logo = "Width: 0, Height: 0".to_string();
    let ours = format!("Left: {left}, Top: {top}, Width: {width}, Height: {height}, Bottom: {bottom}");
    Some(replace_logo(page, (start, end), &logo, &ours, (width, height), PAUSE_SHEET_REF, sheet))
}

/// `page` with Hytale's logo group, at `span`, swapped for: the group emptied (with `logo` as its
/// anchor), then our sheet in a group anchored at `ours`, shown at `size`. Hytale's group goes in
/// a comment, so `unpatch` can put it back exactly.
fn replace_logo(
    page: &str,
    span: (usize, usize),
    logo: &str,
    ours: &str,
    size: (f64, f64),
    sheet_ref: &str,
    sheet: &Sheet,
) -> String {
    let (start, end) = span;
    let nl = newline(page);
    // Our lines indented like Hytale's group, which may sit inside others.
    let indent = &page[page[..start].rfind('\n').map_or(0, |n| n + 1)..start];
    let (width, height) = size;
    let lines = [
        format!("{BEGIN}{}", hex::encode(&page[start..end])),
        "Group #Logo {".to_string(),
        format!("  Anchor: ({logo});"),
        "}".to_string(),
        String::new(),
        "Group {".to_string(),
        format!("  Anchor: ({ours});"),
        "  Sprite {".to_string(),
        format!("    Anchor: (Left: 0, Top: 0, Width: {width}, Height: {height});"),
        format!("    TexturePath: \"{sheet_ref}\";"),
        // The frame in the sheet, in menu units: half its size in the "@2x" PNG. The sprite
        // stretches it to the group's size.
        format!(
            "    Frame: (Width: {}, Height: {}, PerRow: {}, Count: {});",
            sheet.frame_width / 2,
            sheet.frame_height / 2,
            sheet.per_row,
            sheet.frames
        ),
        format!("    FramesPerSecond: {};", sheet.fps),
        "  }".to_string(),
        "}".to_string(),
        END.to_string(),
    ];
    let block = lines
        .iter()
        .enumerate()
        .map(|(i, line)| if i == 0 || line.is_empty() { line.clone() } else { format!("{indent}{line}") })
        .collect::<Vec<_>>()
        .join(nl);
    format!("{}{block}{}", &page[..start], &page[end..])
}

/// `page` (a menu of Hytale's) as Hytale shipped it, if it carries our logo.
pub fn unpatch(page: &str) -> Option<String> {
    let begin = page.find(BEGIN)?;
    let hex_start = begin + BEGIN.len();
    let hex_end = hex_start + page[hex_start..].find(|c: char| !c.is_ascii_hexdigit())?;
    let original = String::from_utf8(hex::decode(&page[hex_start..hex_end]).ok()?).ok()?;
    let end = hex_end + page[hex_end..].find(END)? + END.len();
    Some(format!("{}{original}{}", &page[..begin], &page[end..]))
}

/// Hytale's logo's anchor, in menu units. In a column (the pause menu) `Top` and `Bottom` are the
/// space above and below it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    left: f64,
    top: Option<f64>,
    width: f64,
    height: f64,
    bottom: f64,
}

/// The anchor of a group: `Anchor: (Left: 50, Top: 90, Width: 588, Height: 310);`. It must have a
/// size; the rest is 0 when missing, but `top` says whether it was there.
fn parse_anchor(group: &str) -> Option<Anchor> {
    let anchor = &group[group.find("Anchor:")?..];
    let inner = &anchor[anchor.find('(')? + 1..anchor.find(')')?];
    let (mut left, mut top, mut width, mut height, mut bottom) = (None, None, None, None, None);
    for part in inner.split(',') {
        let Some((key, value)) = part.split_once(':') else { continue };
        let Ok(value) = value.trim().parse::<f64>() else { continue };
        match key.trim() {
            "Left" => left = Some(value),
            "Top" => top = Some(value),
            "Width" => width = Some(value),
            "Height" => height = Some(value),
            "Bottom" => bottom = Some(value),
            _ => {}
        }
    }
    let anchor =
        Anchor { left: left.unwrap_or(0.0), top, width: width?, height: height?, bottom: bottom.unwrap_or(0.0) };
    (anchor.width > 0.0 && anchor.height > 0.0).then_some(anchor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: Sheet<'static> = Sheet {
        png: b"\x89PNG sheet",
        frame_width: 480,
        frame_height: 360,
        per_row: 8,
        frames: 84,
        fps: 12,
        inset_left: 0,
    };

    /// The start of Hytale's own `HomePage.ui` (0.7), shortened.
    const PAGE: &str = "$Common = \"../Common.ui\";\n\n\
        Group {\n  Anchor: (Left: 0, Top: 0, Width: 750, Height: 1080);\n  Background: \"GradientOverlay.png\";\n}\n\n\
        Group #Logo {\n  Anchor: (Left: 50, Top: 90, Width: 588, Height: 310);\n  Background: \"../Common/Logo.png\";\n}\n\n\
        @PrimaryButton = TextButton {\n  Anchor: (Top: 10, Height: 60);\n};\n";

    #[test]
    fn swaps_hytales_logo_for_ours() {
        let patched = patch_home_page(PAGE, &SHEET).unwrap();
        assert!(patched.starts_with("$Common = \"../Common.ui\";\n\nGroup {\n  Anchor: (Left: 0, Top: 0, Width: 750"));
        assert!(patched.ends_with(
            "// End of Hytale: Infinite's logo\n\n@PrimaryButton = TextButton {\n  Anchor: (Top: 10, Height: 60);\n};\n"
        ));
        assert!(!patched.contains("Background: \"../Common/Logo.png\""), "Hytale's logo is gone");
        assert!(patched.contains("Group #Logo {\n  Anchor: (Left: 50, Top: 50, Width: 0, Height: 0);\n}\n"));
        assert!(patched.contains(
            "Group {\n  Anchor: (Left: 50, Top: 50, Width: 480, Height: 360);\n  Sprite {\n    \
             Anchor: (Left: 0, Top: 0, Width: 480, Height: 360);\n    \
             TexturePath: \"../BigSpriteSheets/HytaleInfiniteLogo.png\";\n    \
             Frame: (Width: 240, Height: 180, PerRow: 8, Count: 84);\n    FramesPerSecond: 12;\n  }\n}\n"
        ));
        assert_eq!(patch_home_page(&patched, &SHEET), None, "never patched twice");
    }

    #[test]
    fn puts_hytales_page_back_exactly() {
        let patched = patch_home_page(PAGE, &SHEET).unwrap();
        assert_eq!(unpatch(&patched).as_deref(), Some(PAGE));
        assert_eq!(unpatch(PAGE), None);

        let crlf = PAGE.replace('\n', "\r\n");
        let patched = patch_home_page(&crlf, &SHEET).unwrap();
        assert!(!patched.replace("\r\n", "").contains('\n'), "keeps the page's line endings");
        assert_eq!(unpatch(&patched), Some(crlf));
    }

    #[test]
    fn finds_the_logo_group_only() {
        // Braces in strings and comments, a lookalike id, and a mention in a comment.
        let page = "// Group #Logo is below\nGroup #LogoText {\n}\nGroup #Logo {\n  \
                    Anchor: (Left: 10, Top: 400, Width: 100, Height: 50); // }\n  Text: \"{0}\";\n  Group { }\n}\nend\n";
        let (start, end) = element_span(page, LOGO_GROUP).unwrap();
        assert!(page[start..end].starts_with("Group #Logo {\n  Anchor: (Left: 10"));
        assert!(page[start..end].ends_with("Group { }\n}"));
        // Low on the page: ours keeps to its bottom.
        let patched = patch_home_page(page, &SHEET).unwrap();
        assert!(patched.contains("Anchor: (Left: 10, Top: 100, Width: 480, Height: 360);"));
        assert_eq!(unpatch(&patched).as_deref(), Some(page));
    }

    #[test]
    fn lines_the_emblem_up_with_hytales_logo() {
        // A frame with room on the left for the airship: the frame starts that much further left,
        // so the emblem in it starts where Hytale's logo did.
        let wide = Sheet { frame_width: 528, frame_height: 346, inset_left: 47, ..SHEET };
        let patched = patch_home_page(PAGE, &wide).unwrap();
        assert!(patched.contains("Group {\n  Anchor: (Left: 3, Top: 64, Width: 528, Height: 346);"));
        // Never past the window's edge.
        let wider = Sheet { inset_left: 80, ..wide };
        assert!(patch_home_page(PAGE, &wider).unwrap().contains("Group {\n  Anchor: (Left: 0, Top: 64, Width: 528"));
    }

    /// The middle of Hytale's own `MenuOverlay.ui`, the pause menu, shortened.
    const PAUSE: &str = "Group #MenuPanel {\n  LayoutMode: Middle;\n\n  Group {\n    \
        Anchor: (Width: 600, Left: 125);\n    LayoutMode: Top;\n    Padding: (Bottom: 100);\n\n    \
        Group #Logo {\n      Anchor: (Left: -70, Width: 474, Height: 250, Bottom: 50);\n      \
        Background: \"../../Common/Logo.png\";\n    }\n\n    Group {\n      LayoutMode: Left;\n    }\n  }\n}\n";

    #[test]
    fn swaps_the_pause_menus_logo_for_ours() {
        let sheet = Sheet { frame_width: 528, frame_height: 346, inset_left: 47, ..SHEET };
        let patched = patch_pause_menu(PAUSE, &sheet).unwrap();
        assert!(!patched.contains("Common/Logo.png\";"), "Hytale's logo is gone");
        // Shown at the pause menu's size for Hytale's logo (474 of 588), the emblem where Hytale's
        // logo started, and the column as long as before: -21 + 279 + 42 = 250 + 50.
        assert!(patched.contains(
            "    Group #Logo {\n      Anchor: (Width: 0, Height: 0);\n    }\n\n    Group {\n      \
             Anchor: (Left: -108, Top: -21, Width: 426, Height: 279, Bottom: 42);\n      Sprite {\n        \
             Anchor: (Left: 0, Top: 0, Width: 426, Height: 279);\n        \
             TexturePath: \"../../BigSpriteSheets/HytaleInfiniteLogo.png\";\n        \
             Frame: (Width: 264, Height: 173, PerRow: 8, Count: 84);\n        FramesPerSecond: 12;\n      }\n    }\n"
        ));
        assert!(
            patched.ends_with(
                "// End of Hytale: Infinite's logo\n\n    Group {\n      LayoutMode: Left;\n    }\n  }\n}\n"
            )
        );
        assert_eq!(patch_pause_menu(&patched, &sheet), None, "never patched twice");
        assert_eq!(unpatch(&patched).as_deref(), Some(PAUSE));
    }

    #[test]
    fn leaves_pages_it_doesnt_know_alone() {
        assert_eq!(patch_home_page("Group #Banner {\n}\n", &SHEET), None);
        assert_eq!(patch_home_page("Group #Logo {\n  Background: \"x.png\";\n}\n", &SHEET), None, "no anchor");
        assert_eq!(patch_home_page("Group #Logo {\n  Anchor: (Left: 1, Top: 2, Width: 3, Height: 4);\n", &SHEET), None);
        assert_eq!(
            patch_home_page("Group #Logo {\n  Anchor: (Left: 1, Width: 3, Height: 4);\n}\n", &SHEET),
            None,
            "no top"
        );
        assert_eq!(patch_pause_menu("Group #Logo {\n  Anchor: (Left: 1, Top: 2);\n}\n", &SHEET), None, "no size");
    }

    #[test]
    fn applies_and_restores_in_an_install() {
        let game = tempfile::tempdir().unwrap();
        let page_path = home_page_path(game.path());
        let pause_path = pause_menu_path(game.path());
        fs::create_dir_all(page_path.parent().unwrap()).unwrap();
        fs::create_dir_all(pause_path.parent().unwrap()).unwrap();
        fs::write(&page_path, PAGE).unwrap();
        fs::write(&pause_path, PAUSE).unwrap();

        assert!(!is_applied(game.path()));
        assert!(apply(game.path(), &SHEET).unwrap());
        assert!(is_applied(game.path()));
        assert_eq!(fs::read(sheet_path(game.path())).unwrap(), SHEET.png);
        assert!(fs::read_to_string(&pause_path).unwrap().contains(BEGIN), "the pause menu too");
        // Applied again (a session cut short): still one logo of ours, from Hytale's page.
        assert!(apply(game.path(), &SHEET).unwrap());
        assert_eq!(fs::read_to_string(&page_path).unwrap().matches(BEGIN).count(), 1);
        assert_eq!(fs::read_to_string(&pause_path).unwrap().matches(BEGIN).count(), 1);

        // Left on the pause menu alone (a crash between two writes): still undone.
        fs::write(&page_path, PAGE).unwrap();
        assert!(is_applied(game.path()));

        assert!(restore(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&page_path).unwrap(), PAGE);
        assert_eq!(fs::read_to_string(&pause_path).unwrap(), PAUSE);
        assert!(!sheet_path(game.path()).exists());
        assert!(!is_applied(game.path()));
        assert!(!restore(game.path()).unwrap(), "nothing left to undo");

        // A page an update changed: left alone.
        fs::write(&page_path, "Group #Banner {\n}\n").unwrap();
        assert!(!apply(game.path(), &SHEET).unwrap());
        assert_eq!(fs::read_to_string(&page_path).unwrap(), "Group #Banner {\n}\n");
        assert!(!sheet_path(game.path()).exists());
    }
}
