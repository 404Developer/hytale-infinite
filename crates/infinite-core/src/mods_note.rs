//! A note on the Mods tab of Hytale's world settings, while the official Hytale: Infinite pack plays.
//!
//! Hytale's world settings (`MainMenu/Adventure/WorldSettings.ui` among the game's interface files,
//! used both to create a world and to change one) list the mods with an Enabled box each, and its
//! create screen starts every box off (its code sets them: a layout can't start them ticked). The
//! launcher turns the pack's mods on in a new world itself ([`crate::world_mods`]), and gives the
//! pack an All mods row that ticks every mod at once ([`crate::all_mods`]). Two lines under the list
//! say how that works, so the empty boxes don't look broken.
//!
//! Like the menu logo ([`crate::menu_logo`]), the lines go in as the game's process appears, before
//! it reads its interface files, and come out when it exits. They are only ever added, between two
//! comments of ours ([`Patch`]), so taking them out leaves the file exactly as it shipped, even after
//! a crash. Nothing of Hytale's is added or shipped: the text is our own.

use std::path::Path;

use crate::error::Result;
use crate::ui_files::{Patch, Place};

/// The note, under the list of mods.
const NOTE: Patch = Patch {
    file: "MainMenu/Adventure/WorldSettings.ui",
    element: "Group #ModsListContainer",
    place: Place::After,
    begin: "// Hytale: Infinite's note on the Mods tab, while the Hytale: Infinite pack plays",
    end: "// End of Hytale: Infinite's note",
    lines: &[
        "Group {",
        "  LayoutMode: Top;",
        "  Anchor: (Height: 44, Top: 8);",
        "",
        "  Label {",
        "    Anchor: (Height: 20);",
        "    Style: (TextColor: #96a9be, FontSize: 14);",
        "    Text: \"Creating a world? Leave the boxes empty for every mod, or tick All mods, then untick the ones to leave out.\";",
        "  }",
        "",
        "  Label {",
        "    Anchor: (Height: 20);",
        "    Style: (TextColor: #96a9be, FontSize: 14);",
        "    Text: \"A world keeps your choices: a mod you untick here stays off in that world.\";",
        "  }",
        "}",
    ],
};

/// Add the note to Hytale's world settings, in the install at `game_dir`. `Ok(false)` if they
/// aren't laid out as expected (an update changed them), and then nothing was changed.
pub fn apply(game_dir: &Path) -> Result<bool> {
    NOTE.apply(game_dir)
}

/// Take the note out of Hytale's world settings. `Ok(true)` if there was one.
pub fn restore(game_dir: &Path) -> Result<bool> {
    NOTE.restore(game_dir)
}

/// Whether Hytale's world settings in the install at `game_dir` carry the note.
pub fn is_applied(game_dir: &Path) -> bool {
    NOTE.is_applied(game_dir)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// The Mods tab in Hytale's own `WorldSettings.ui` (0.7.7), shortened.
    const SETTINGS: &str = "$Common = \"../../Common.ui\";\n\nGroup {\n  Group #Content {\n    \
        Group #ModManagementTabContent {\n      LayoutMode: Top;\n      FlexWeight: 1;\n      Visible: false;\n\n      \
        Group {\n        LayoutMode: Left;\n        Anchor: (Height: 20, Bottom: 4);\n\n        Label {\n          \
        Text: %client.mainMenu.worlds.modColumn.enabled;\n        }\n      }\n\n      \
        Group #ModsListContainer {\n        FlexWeight: 1;\n        LayoutMode: TopScrolling;\n        \
        ScrollbarStyle: $Common.@DefaultScrollbarStyle;\n      }\n    }\n\n    \
        Group #BackupManagementTabContent {\n      Visible: false;\n    }\n  }\n}\n";

    #[test]
    fn the_note_goes_under_the_list_of_mods() {
        let patched = NOTE.patch(SETTINGS).unwrap();
        let list_end = "ScrollbarStyle: $Common.@DefaultScrollbarStyle;\n      }\n";
        let note = &patched[patched.find(list_end).unwrap() + list_end.len()..];
        assert!(note.starts_with(&format!("      {}\n      Group {{\n        LayoutMode: Top;\n", NOTE.begin)));
        assert_eq!(note.matches("\n        Label {\n          Anchor: (Height: 20);\n").count(), 2);
        assert!(
            note.contains(&format!("\n      }}\n      {}\n    }}\n\n    Group #BackupManagementTabContent", NOTE.end))
        );
        assert_eq!(NOTE.unpatch(&patched).as_deref(), Some(SETTINGS));
    }

    #[test]
    fn the_note_is_plain_text_that_fits() {
        let texts: Vec<&str> =
            NOTE.lines.iter().filter_map(|line| line.trim().strip_prefix("Text: \"")?.strip_suffix("\";")).collect();
        assert_eq!(texts.len(), 2);
        for text in &texts {
            assert!(
                text.chars().all(|c| c.is_ascii() && !c.is_ascii_control() && !matches!(c, '"' | '\\' | '{' | '}'))
            );
            assert!(text.len() <= 110, "one line on the Mods tab: {text}");
        }
        assert!(texts[0].contains(crate::all_mods::NAME), "names the row as Hytale lists it");
    }

    #[test]
    fn applies_and_restores_in_an_install() {
        let game = tempfile::tempdir().unwrap();
        let path = NOTE.path(game.path());
        assert!(path.ends_with("Client/Data/Game/Interface/MainMenu/Adventure/WorldSettings.ui"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, SETTINGS).unwrap();

        assert!(!is_applied(game.path()));
        assert!(apply(game.path()).unwrap());
        assert!(is_applied(game.path()));
        assert!(restore(game.path()).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), SETTINGS);
        assert!(!is_applied(game.path()));
        assert!(!restore(game.path()).unwrap(), "nothing left to undo");
    }
}
