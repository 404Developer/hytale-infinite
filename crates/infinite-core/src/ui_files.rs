//! Hytale's interface files: the `.ui` layouts its menus are built from, which the launcher changes
//! for as long as the official pack plays (see [`crate::menu_logo`] and [`crate::mods_note`]).
//!
//! A [`Patch`] adds lines of our own to a layout, between two comments of ours, as the game starts,
//! and takes them out when it exits. Only ever adding whole lines means that taking them out leaves
//! the file byte for byte as it shipped, even after a crash.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::error::{Error, IoContext, Result};
use crate::fsutil::atomic_write;

/// The game's interface files, in the install at `game_dir`.
pub fn interface_dir(game_dir: &Path) -> PathBuf {
    game_dir.join("Client").join("Data").join("Game").join("Interface")
}

/// The line break `page` uses.
pub fn newline(page: &str) -> &'static str {
    if page.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Where the line holding `at` starts.
fn line_start(page: &str, at: usize) -> usize {
    page[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// Where the element that starts with `header` (such as `Group #Logo`) starts and ends in `page`:
/// from `header` at the start of a line to the brace that closes the element (braces in strings
/// and comments don't count). `None` if there is no such element.
pub fn element_span(page: &str, header: &str) -> Option<(usize, usize)> {
    let start = page.match_indices(header).map(|(i, _)| i).find(|&i| {
        page[line_start(page, i)..i].trim().is_empty()
            && !page[i + header.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
    })?;
    let open = start + page[start..].find('{')?;
    if !page[start + header.len()..open].trim().is_empty() {
        return None;
    }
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

/// Where a patch's lines go, next to the element it is placed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On the lines after the element, as deep as it is.
    After,
    /// On the element's last lines, before its closing brace, a level deeper.
    Inside,
}

/// Lines of our own added to one of Hytale's layouts, between two comments of ours.
#[derive(Debug)]
pub struct Patch {
    /// The layout, under the game's interface files, with `/` between folders.
    pub file: &'static str,
    /// The element the lines are placed by, such as `Group #ModsListContainer`.
    pub element: &'static str,
    pub place: Place,
    /// Our comment before the lines: how our lines are told from Hytale's.
    pub begin: &'static str,
    /// Our comment after them.
    pub end: &'static str,
    /// The lines, indented two spaces a level from where they go. Blank lines are empty.
    pub lines: &'static [&'static str],
}

impl Patch {
    /// The layout in the install at `game_dir`.
    pub fn path(&self, game_dir: &Path) -> PathBuf {
        self.file.split('/').fold(interface_dir(game_dir), |path, part| path.join(part))
    }

    /// `page` with our lines in, or `None` if it has no such element (an update changed it), or
    /// has our lines already.
    pub fn patch(&self, page: &str) -> Option<String> {
        if page.contains(self.begin) {
            return None;
        }
        let (start, end) = element_span(page, self.element)?;
        let indent = &page[line_start(page, start)..start];
        let (at, indent) = match self.place {
            Place::After => {
                // The line after the element's: nothing else may follow its closing brace.
                let line_end = end + page[end..].find('\n')?;
                if !page[end..line_end].trim().is_empty() {
                    return None;
                }
                (line_end + 1, indent.to_string())
            }
            Place::Inside => {
                // The closing brace's own line.
                let close = line_start(page, end - 1);
                if close <= start || !page[close..end - 1].trim().is_empty() {
                    return None;
                }
                (close, format!("{indent}  "))
            }
        };
        let nl = newline(page);
        let mut block = String::new();
        for line in std::iter::once(&self.begin).chain(self.lines).chain(std::iter::once(&self.end)) {
            if !line.is_empty() {
                block.push_str(&indent);
                block.push_str(line);
            }
            block.push_str(nl);
        }
        Some(format!("{}{block}{}", &page[..at], &page[at..]))
    }

    /// `page` as Hytale shipped it, if it has our lines.
    pub fn unpatch(&self, page: &str) -> Option<String> {
        let begin = page.find(self.begin)?;
        let from = line_start(page, begin);
        if !page[from..begin].trim().is_empty() {
            return None;
        }
        let end = begin + page[begin..].find(self.end)? + self.end.len();
        let to = page[end..].find('\n').map_or(page.len(), |n| end + n + 1);
        Some(format!("{}{}", &page[..from], &page[to..]))
    }

    /// Add our lines to the layout in the install at `game_dir`. `Ok(false)` if it isn't laid out
    /// as expected (an update changed it), and then nothing was changed.
    pub fn apply(&self, game_dir: &Path) -> Result<bool> {
        let path = self.path(game_dir);
        let page = fs::read_to_string(&path).at(&path)?;
        // Left over from a session that was cut short: start again from Hytale's own.
        let page = self.unpatch(&page).unwrap_or(page);
        let Some(patched) = self.patch(&page) else { return Ok(false) };
        atomic_write(&path, patched.as_bytes())?;
        Ok(true)
    }

    /// Take our lines out of the layout. `Ok(true)` if it had them.
    pub fn restore(&self, game_dir: &Path) -> Result<bool> {
        let path = self.path(game_dir);
        let page = match fs::read_to_string(&path) {
            Ok(page) => page,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(source) => return Err(Error::Io { path, source }),
        };
        let Some(original) = self.unpatch(&page) else { return Ok(false) };
        atomic_write(&path, original.as_bytes())?;
        Ok(true)
    }

    /// Whether the layout in the install at `game_dir` has our lines.
    pub fn is_applied(&self, game_dir: &Path) -> bool {
        fs::read_to_string(self.path(game_dir)).is_ok_and(|page| page.contains(self.begin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_element_only() {
        // Braces in strings and comments, lookalike ids, and a mention in a comment.
        let page = "// Group #Logo is below\nGroup #LogoText {\n}\nGroup #Logo_2 {\n}\nGroup #Logo {\n  \
                    Anchor: (Left: 10, Top: 400, Width: 100, Height: 50); // }\n  Text: \"{0}\";\n  Group { }\n}\nend\n";
        let (start, end) = element_span(page, "Group #Logo").unwrap();
        assert!(page[start..end].starts_with("Group #Logo {\n  Anchor: (Left: 10"));
        assert!(page[start..end].ends_with("Group { }\n}"));
    }

    #[test]
    fn needs_a_whole_element() {
        assert_eq!(element_span("Group #List {\n  Group {\n}\n", "Group #List"), None, "never closed");
        assert_eq!(element_span("Label #List;\nGroup {\n}\n", "Label #List"), None, "no braces of its own");
        assert_eq!(element_span("  Text: Group #List {\n}\n", "Group #List"), None, "not at a line's start");
        assert_eq!(element_span("\tGroup #List {}\n", "Group #List"), Some((1, 15)));
    }

    #[test]
    fn tells_line_breaks_apart() {
        assert_eq!(newline("a\r\nb"), "\r\n");
        assert_eq!(newline("a\nb"), "\n");
        assert_eq!(newline("a"), "\n");
    }

    const PAGE: &str = "Group {\n  Group #List {\n    FlexWeight: 1;\n  }\n\n  Label #After {\n  }\n}\n";

    fn patch(place: Place) -> Patch {
        Patch {
            file: "Menu/Page.ui",
            element: "Group #List",
            place,
            begin: "// Ours",
            end: "// End of ours",
            lines: &["Group {", "  Visible: true;", "", "}"],
        }
    }

    #[test]
    fn adds_lines_after_an_element() {
        let patched = patch(Place::After).patch(PAGE).unwrap();
        assert_eq!(
            patched,
            "Group {\n  Group #List {\n    FlexWeight: 1;\n  }\n  // Ours\n  Group {\n    Visible: true;\n\n  }\n  \
             // End of ours\n\n  Label #After {\n  }\n}\n"
        );
    }

    #[test]
    fn adds_lines_inside_an_element() {
        let patched = patch(Place::Inside).patch(PAGE).unwrap();
        assert_eq!(
            patched,
            "Group {\n  Group #List {\n    FlexWeight: 1;\n    // Ours\n    Group {\n      Visible: true;\n\n    }\n    \
             // End of ours\n  }\n\n  Label #After {\n  }\n}\n"
        );
    }

    #[test]
    fn takes_the_lines_out_exactly() {
        for place in [Place::After, Place::Inside] {
            let p = patch(place);
            let patched = p.patch(PAGE).unwrap();
            assert_eq!(p.unpatch(&patched).as_deref(), Some(PAGE));
            assert_eq!(p.patch(&patched), None, "never added twice");
            assert_eq!(p.unpatch(PAGE), None);

            let crlf = PAGE.replace('\n', "\r\n");
            let patched = p.patch(&crlf).unwrap();
            assert!(!patched.replace("\r\n", "").contains('\n'), "keeps the page's line breaks");
            assert_eq!(p.unpatch(&patched), Some(crlf));
        }
    }

    #[test]
    fn leaves_pages_it_doesnt_know_alone() {
        for place in [Place::After, Place::Inside] {
            let p = patch(place);
            assert_eq!(p.patch("Group #Other {\n}\n"), None);
            assert_eq!(p.patch("Group #List {\n"), None, "never closed");
        }
        // Something after the closing brace, or a brace that shares a line with the element's insides.
        assert_eq!(patch(Place::After).patch("Group #List {\n} Label {}\n"), None);
        assert_eq!(patch(Place::After).patch("Group #List {\n}"), None, "no line after it");
        assert_eq!(patch(Place::Inside).patch("Group #List {\n  A: 1; }\n"), None);
        assert_eq!(patch(Place::Inside).patch("Group #List {}\n"), None);
    }

    #[test]
    fn applies_and_restores_in_an_install() {
        let game = tempfile::tempdir().unwrap();
        let p = patch(Place::Inside);
        let path = p.path(game.path());
        assert!(path.ends_with("Client/Data/Game/Interface/Menu/Page.ui"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, PAGE).unwrap();

        assert!(!p.is_applied(game.path()));
        assert!(p.apply(game.path()).unwrap());
        assert!(p.is_applied(game.path()));
        // Applied again (a session cut short): still one copy of our lines, on Hytale's page.
        assert!(p.apply(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap().matches(p.begin).count(), 1);

        assert!(p.restore(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), PAGE);
        assert!(!p.is_applied(game.path()));
        assert!(!p.restore(game.path()).unwrap(), "nothing left to undo");

        // A page an update changed: left alone.
        fs::write(&path, "Group #Something {\n}\n").unwrap();
        assert!(!p.apply(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Group #Something {\n}\n");
        // No install there at all.
        assert!(!p.restore(tempfile::tempdir().unwrap().path()).unwrap());
    }
}
