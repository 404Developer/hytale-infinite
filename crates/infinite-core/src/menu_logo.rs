//! Hytale: Infinite's animated logo, built into Hytale's own main menu while the game runs from
//! here.
//!
//! Hytale's home page (`MainMenu/HomePage.ui` among the game's interface files) draws its logo as
//! `Group #Logo` with a background image, and its menus can play sprite sheets (`Sprite`, the
//! element of Hytale's own loading spinner and event banners). So while the game runs from here,
//! `#Logo` is emptied and shrunk to nothing (in case the game changes its picture at runtime) and a
//! group of ours plays our sheet in its place. The sheet goes beside Hytale's own, in
//! `BigSpriteSheets`.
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

/// Our sheet's file, beside Hytale's own sheets. Like those, only the "@2x" file exists.
const SHEET_FILE: &str = "HytaleInfiniteLogo@2x.png";
/// How the home page refers to the sheet: from its own folder, without the "@2x" (the game adds it).
const SHEET_REF: &str = "../BigSpriteSheets/HytaleInfiniteLogo.png";

/// Starts our part of the home page; Hytale's own group follows it, hex-encoded.
const BEGIN: &str =
    "// Hytale: Infinite's logo, while the game runs from Hytale: Infinite. Hytale's own, hex-encoded: ";
/// Ends our part of the home page.
const END: &str = "// End of Hytale: Infinite's logo";

/// How far below the bottom of Hytale's logo ours may reach, in menu units (the menu is laid out
/// for a window 1080 high; its buttons start 30 units below the logo).
const BELOW_HYTALES: f64 = 10.0;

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
}

fn interface_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("Client").join("Data").join("Game").join("Interface")
}

fn home_page_path(game_dir: &Path) -> PathBuf {
    interface_dir(game_dir).join("MainMenu").join("HomePage.ui")
}

fn sheet_path(game_dir: &Path) -> PathBuf {
    interface_dir(game_dir).join("BigSpriteSheets").join(SHEET_FILE)
}

/// Put our logo on Hytale's home page, in the install at `game_dir`. `Ok(false)` if the page isn't
/// laid out as expected (an update changed it), and then nothing was changed.
pub fn apply(game_dir: &Path, sheet: &Sheet) -> Result<bool> {
    let path = home_page_path(game_dir);
    let page = fs::read_to_string(&path).at(&path)?;
    // Left over from a session that was cut short: start again from Hytale's own.
    let page = unpatch_home_page(&page).unwrap_or(page);
    let Some(patched) = patch_home_page(&page, sheet) else { return Ok(false) };
    // The image first, so the page never points at one that isn't there.
    atomic_write(&sheet_path(game_dir), sheet.png)?;
    atomic_write(&path, patched.as_bytes())?;
    Ok(true)
}

/// Put Hytale's home page back as it shipped and take our image away. `Ok(true)` if there was
/// anything to undo.
pub fn restore(game_dir: &Path) -> Result<bool> {
    let path = home_page_path(game_dir);
    let mut undone = false;
    match fs::read_to_string(&path) {
        Ok(page) => {
            if let Some(original) = unpatch_home_page(&page) {
                atomic_write(&path, original.as_bytes())?;
                undone = true;
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(source) => return Err(Error::Io { path, source }),
    }
    // After the page, so the page never points at an image that isn't there.
    let sheet = sheet_path(game_dir);
    match fs::remove_file(&sheet) {
        Ok(()) => undone = true,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(source) => return Err(Error::Io { path: sheet, source }),
    }
    Ok(undone)
}

/// Whether Hytale's home page in the install at `game_dir` carries our logo.
pub fn is_applied(game_dir: &Path) -> bool {
    fs::read_to_string(home_page_path(game_dir)).is_ok_and(|page| page.contains(BEGIN))
}

/// `page` (Hytale's `HomePage.ui`) with our logo in place of Hytale's, or `None` if it has no
/// `Group #Logo` with an anchor, or carries ours already.
pub fn patch_home_page(page: &str, sheet: &Sheet) -> Option<String> {
    if page.contains(BEGIN) {
        return None;
    }
    let (start, end) = logo_group(page)?;
    let theirs = parse_anchor(&page[start..end])?;
    let nl = if page.contains("\r\n") { "\r\n" } else { "\n" };
    let (width, height) = (sheet.frame_width, sheet.frame_height);
    // Ours starts where Hytale's does on the left and ends near its bottom, above the buttons.
    let left = theirs.left.round();
    let top = (theirs.top + theirs.height + BELOW_HYTALES - f64::from(height)).max(0.0).round();
    let block = [
        format!("{BEGIN}{}", hex::encode(&page[start..end])),
        "Group #Logo {".to_string(),
        format!("  Anchor: (Left: {left}, Top: {top}, Width: 0, Height: 0);"),
        "}".to_string(),
        String::new(),
        "Group {".to_string(),
        format!("  Anchor: (Left: {left}, Top: {top}, Width: {width}, Height: {height});"),
        "  Sprite {".to_string(),
        format!("    Anchor: (Left: 0, Top: 0, Width: {width}, Height: {height});"),
        format!("    TexturePath: \"{SHEET_REF}\";"),
        // The frame in menu units: half its size in the "@2x" PNG.
        format!(
            "    Frame: (Width: {}, Height: {}, PerRow: {}, Count: {});",
            width / 2,
            height / 2,
            sheet.per_row,
            sheet.frames
        ),
        format!("    FramesPerSecond: {};", sheet.fps),
        "  }".to_string(),
        "}".to_string(),
        END.to_string(),
    ]
    .join(nl);
    Some(format!("{}{block}{}", &page[..start], &page[end..]))
}

/// `page` as Hytale shipped it, if it carries our logo.
pub fn unpatch_home_page(page: &str) -> Option<String> {
    let begin = page.find(BEGIN)?;
    let hex_start = begin + BEGIN.len();
    let hex_end = hex_start + page[hex_start..].find(|c: char| !c.is_ascii_hexdigit())?;
    let original = String::from_utf8(hex::decode(&page[hex_start..hex_end]).ok()?).ok()?;
    let end = hex_end + page[hex_end..].find(END)? + END.len();
    Some(format!("{}{original}{}", &page[..begin], &page[end..]))
}

/// Where `Group #Logo { … }` starts and ends in `page`: at the start of a line, and up to its
/// matching brace (braces in strings and comments don't count).
fn logo_group(page: &str) -> Option<(usize, usize)> {
    let start = page.match_indices("Group #Logo").map(|(i, _)| i).find(|&i| {
        let line_start = page[..i].rfind('\n').map_or(0, |n| n + 1);
        page[line_start..i].trim().is_empty()
            && !page[i + "Group #Logo".len()..].starts_with(|c: char| c.is_alphanumeric())
    })?;
    let open = start + page[start..].find('{')?;
    let (mut depth, mut in_string, mut in_comment) = (0usize, false, false);
    let mut chars = page[open..].char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\n' => in_comment = false,
            _ if in_comment => {}
            '"' => in_string = !in_string,
            _ if in_string => {}
            '/' if chars.peek().is_some_and(|&(_, next)| next == '/') => in_comment = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((start, open + i + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// Hytale's logo's anchor, in menu units.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// The anchor of a group: `Anchor: (Left: 50, Top: 90, Width: 588, Height: 310);`.
fn parse_anchor(group: &str) -> Option<Anchor> {
    let anchor = &group[group.find("Anchor:")?..];
    let inner = &anchor[anchor.find('(')? + 1..anchor.find(')')?];
    let (mut left, mut top, mut width, mut height) = (None, None, None, None);
    for part in inner.split(',') {
        let Some((key, value)) = part.split_once(':') else { continue };
        let Ok(value) = value.trim().parse::<f64>() else { continue };
        match key.trim() {
            "Left" => left = Some(value),
            "Top" => top = Some(value),
            "Width" => width = Some(value),
            "Height" => height = Some(value),
            _ => {}
        }
    }
    let anchor = Anchor { left: left?, top: top?, width: width?, height: height? };
    (anchor.width > 0.0 && anchor.height > 0.0).then_some(anchor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: Sheet<'static> =
        Sheet { png: b"\x89PNG sheet", frame_width: 480, frame_height: 360, per_row: 8, frames: 84, fps: 12 };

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
        assert_eq!(unpatch_home_page(&patched).as_deref(), Some(PAGE));
        assert_eq!(unpatch_home_page(PAGE), None);

        let crlf = PAGE.replace('\n', "\r\n");
        let patched = patch_home_page(&crlf, &SHEET).unwrap();
        assert!(!patched.replace("\r\n", "").contains('\n'), "keeps the page's line endings");
        assert_eq!(unpatch_home_page(&patched), Some(crlf));
    }

    #[test]
    fn finds_the_logo_group_only() {
        // Braces in strings and comments, a lookalike id, and a mention in a comment.
        let page = "// Group #Logo is below\nGroup #LogoText {\n}\nGroup #Logo {\n  \
                    Anchor: (Left: 10, Top: 400, Width: 100, Height: 50); // }\n  Text: \"{0}\";\n  Group { }\n}\nend\n";
        let (start, end) = logo_group(page).unwrap();
        assert!(page[start..end].starts_with("Group #Logo {\n  Anchor: (Left: 10"));
        assert!(page[start..end].ends_with("Group { }\n}"));
        // Low on the page: ours keeps to its bottom.
        let patched = patch_home_page(page, &SHEET).unwrap();
        assert!(patched.contains("Anchor: (Left: 10, Top: 100, Width: 480, Height: 360);"));
        assert_eq!(unpatch_home_page(&patched).as_deref(), Some(page));
    }

    #[test]
    fn leaves_pages_it_doesnt_know_alone() {
        assert_eq!(patch_home_page("Group #Banner {\n}\n", &SHEET), None);
        assert_eq!(patch_home_page("Group #Logo {\n  Background: \"x.png\";\n}\n", &SHEET), None, "no anchor");
        assert_eq!(patch_home_page("Group #Logo {\n  Anchor: (Left: 1, Top: 2, Width: 3, Height: 4);\n", &SHEET), None);
    }

    #[test]
    fn applies_and_restores_in_an_install() {
        let game = tempfile::tempdir().unwrap();
        let page_path = home_page_path(game.path());
        fs::create_dir_all(page_path.parent().unwrap()).unwrap();
        fs::write(&page_path, PAGE).unwrap();

        assert!(!is_applied(game.path()));
        assert!(apply(game.path(), &SHEET).unwrap());
        assert!(is_applied(game.path()));
        assert_eq!(fs::read(sheet_path(game.path())).unwrap(), SHEET.png);
        // Applied again (a session cut short): still one logo of ours, from Hytale's page.
        assert!(apply(game.path(), &SHEET).unwrap());
        assert_eq!(fs::read_to_string(&page_path).unwrap().matches(BEGIN).count(), 1);

        assert!(restore(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&page_path).unwrap(), PAGE);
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
