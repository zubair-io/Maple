//! Every command in one table: its menu, its label and its key. The keymap, the macOS
//! menu bar and the in-window menu bar on Windows and Linux are all built from it, so a
//! command can't have a key without a menu entry or show a key it doesn't answer to.
use std::rc::Rc;

use gpui::{actions, Action, App, KeyBinding, KeyBindingContextPredicate, Menu, MenuItem};

actions!(
    maple_desktop,
    [
        OpenFolder,
        Quit,
        Undo,
        Redo,
        ShowBrowse,
        ShowPreview,
        ToggleSidebar,
        ShowSettings,
        ZoomToFit,
        ActualSize,
        ZoomIn,
        ZoomOut,
        NextPhoto,
        PreviousPhoto,
        RowUp,
        RowDown,
        ExtendNext,
        ExtendPrevious,
        ExtendRowUp,
        ExtendRowDown,
        SelectAll,
        Rate0,
        Rate1,
        Rate2,
        Rate3,
        Rate4,
        Rate5,
        Pick,
        Reject,
        Unflag,
        LabelRed,
        LabelOrange,
        LabelYellow,
        LabelGreen,
        LabelBlue,
        LabelPurple,
        ClearLabel,
        MoveToTrash,
        RenamePhoto,
        FilterFolder,
    ]
);

pub const CONTEXT: &str = "Browser";
/// The window's context while a confirmation is up: only Escape is bound, so no
/// command reaches the photos behind the question.
pub const ASKING_CONTEXT: &str = "BrowserAsking";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuName {
    File,
    Edit,
    View,
    /// The View menu's "Zoom" submenu, as on the Mac.
    Zoom,
    Photo,
}

impl MenuName {
    pub const ALL: [MenuName; 4] = [
        MenuName::File,
        MenuName::Edit,
        MenuName::View,
        MenuName::Photo,
    ];

    pub fn title(self) -> &'static str {
        match self {
            MenuName::File => "File",
            MenuName::Edit => "Edit",
            MenuName::View => "View",
            MenuName::Zoom => "Zoom",
            MenuName::Photo => "Photo",
        }
    }
}

/// A key with the platform's command modifier (Cmd on macOS, Ctrl elsewhere), or a plain key.
#[derive(Clone, Copy, Debug)]
pub enum Key {
    Plain(&'static str),
    Primary(&'static str),
}

impl Key {
    pub fn keystroke(self) -> String {
        match self {
            Key::Plain(key) => key.to_owned(),
            Key::Primary(key) if cfg!(target_os = "macos") => format!("cmd-{key}"),
            Key::Primary(key) => format!("ctrl-{key}"),
        }
    }

    pub fn shown(self) -> String {
        match self {
            Key::Plain(key) => key_name(key),
            Key::Primary(key) if cfg!(target_os = "macos") => format!("⌘{}", key_name(key)),
            Key::Primary(key) => format!("Ctrl+{}", key_name(key)),
        }
    }
}

fn key_name(key: &str) -> String {
    match key {
        "escape" => "Esc".to_owned(),
        "backspace" if cfg!(target_os = "macos") => "⌫".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "delete" => "Del".to_owned(),
        "enter" => "Enter".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        shifted if shifted.starts_with("shift-") => format!("Shift+{}", key_name(&shifted[6..])),
        other => other.to_uppercase(),
    }
}

pub struct Command {
    pub label: &'static str,
    pub menu: Option<MenuName>,
    pub keys: &'static [Key],
    pub action: fn() -> Box<dyn Action>,
}

pub const COMMANDS: &[Command] = &[
    Command {
        label: "Open Folder…",
        menu: Some(MenuName::File),
        keys: &[Key::Primary("o")],
        action: || Box::new(OpenFolder),
    },
    Command {
        label: "Settings…",
        menu: Some(MenuName::File),
        keys: &[Key::Primary(",")],
        action: || Box::new(ShowSettings),
    },
    Command {
        label: "Quit Maple",
        menu: Some(MenuName::File),
        keys: &[Key::Primary("q")],
        action: || Box::new(Quit),
    },
    Command {
        label: "Undo",
        menu: Some(MenuName::Edit),
        keys: &[Key::Primary("z")],
        action: || Box::new(Undo),
    },
    Command {
        label: "Redo",
        menu: Some(MenuName::Edit),
        keys: &[Key::Primary("shift-z")],
        action: || Box::new(Redo),
    },
    Command {
        label: "Browse",
        menu: Some(MenuName::View),
        keys: &[Key::Plain("escape")],
        action: || Box::new(ShowBrowse),
    },
    Command {
        label: "Preview",
        menu: Some(MenuName::View),
        keys: &[Key::Plain("enter")],
        action: || Box::new(ShowPreview),
    },
    Command {
        label: "Toggle Sidebar",
        menu: Some(MenuName::View),
        keys: &[Key::Primary("\\")],
        action: || Box::new(ToggleSidebar),
    },
    Command {
        label: "Zoom to Fit",
        menu: Some(MenuName::Zoom),
        keys: &[Key::Primary("0")],
        action: || Box::new(ZoomToFit),
    },
    Command {
        label: "Actual Size (100%)",
        menu: Some(MenuName::Zoom),
        keys: &[Key::Primary("1")],
        action: || Box::new(ActualSize),
    },
    Command {
        label: "Zoom In",
        menu: Some(MenuName::Zoom),
        keys: &[Key::Primary("=")],
        action: || Box::new(ZoomIn),
    },
    Command {
        label: "Zoom Out",
        menu: Some(MenuName::Zoom),
        keys: &[Key::Primary("-")],
        action: || Box::new(ZoomOut),
    },
    Command {
        label: "Next Photo",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("right")],
        action: || Box::new(NextPhoto),
    },
    Command {
        label: "Previous Photo",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("left")],
        action: || Box::new(PreviousPhoto),
    },
    Command {
        label: "Row Up",
        menu: None,
        keys: &[Key::Plain("up")],
        action: || Box::new(RowUp),
    },
    Command {
        label: "Row Down",
        menu: None,
        keys: &[Key::Plain("down")],
        action: || Box::new(RowDown),
    },
    Command {
        label: "Extend Selection Right",
        menu: None,
        keys: &[Key::Plain("shift-right")],
        action: || Box::new(ExtendNext),
    },
    Command {
        label: "Extend Selection Left",
        menu: None,
        keys: &[Key::Plain("shift-left")],
        action: || Box::new(ExtendPrevious),
    },
    Command {
        label: "Extend Selection Up",
        menu: None,
        keys: &[Key::Plain("shift-up")],
        action: || Box::new(ExtendRowUp),
    },
    Command {
        label: "Extend Selection Down",
        menu: None,
        keys: &[Key::Plain("shift-down")],
        action: || Box::new(ExtendRowDown),
    },
    Command {
        label: "Select All",
        menu: Some(MenuName::Photo),
        keys: &[Key::Primary("a")],
        action: || Box::new(SelectAll),
    },
    Command {
        label: "No Stars",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("0")],
        action: || Box::new(Rate0),
    },
    Command {
        label: "1 Star",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("1")],
        action: || Box::new(Rate1),
    },
    Command {
        label: "2 Stars",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("2")],
        action: || Box::new(Rate2),
    },
    Command {
        label: "3 Stars",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("3")],
        action: || Box::new(Rate3),
    },
    Command {
        label: "4 Stars",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("4")],
        action: || Box::new(Rate4),
    },
    Command {
        label: "5 Stars",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("5")],
        action: || Box::new(Rate5),
    },
    Command {
        label: "Pick",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("p")],
        action: || Box::new(Pick),
    },
    Command {
        label: "Reject",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("x")],
        action: || Box::new(Reject),
    },
    Command {
        label: "Unflag",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("u")],
        action: || Box::new(Unflag),
    },
    Command {
        label: "Red Label",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("6")],
        action: || Box::new(LabelRed),
    },
    Command {
        label: "Orange Label",
        menu: Some(MenuName::Photo),
        keys: &[],
        action: || Box::new(LabelOrange),
    },
    Command {
        label: "Yellow Label",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("7")],
        action: || Box::new(LabelYellow),
    },
    Command {
        label: "Green Label",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("8")],
        action: || Box::new(LabelGreen),
    },
    Command {
        label: "Blue Label",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("9")],
        action: || Box::new(LabelBlue),
    },
    Command {
        label: "Purple Label",
        menu: Some(MenuName::Photo),
        keys: &[],
        action: || Box::new(LabelPurple),
    },
    Command {
        label: "No Label",
        menu: Some(MenuName::Photo),
        keys: &[],
        action: || Box::new(ClearLabel),
    },
    Command {
        label: "Filter This Folder\u{2026}",
        menu: Some(MenuName::Photo),
        keys: &[Key::Primary("f")],
        action: || Box::new(FilterFolder),
    },
    Command {
        label: "Rename\u{2026}",
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("f2")],
        action: || Box::new(RenamePhoto),
    },
    Command {
        label: crate::trash::LABEL,
        menu: Some(MenuName::Photo),
        keys: &[Key::Plain("backspace"), Key::Plain("delete")],
        action: || Box::new(MoveToTrash),
    },
];

pub fn in_menu(menu: MenuName) -> impl Iterator<Item = &'static Command> {
    COMMANDS
        .iter()
        .filter(move |command| command.menu == Some(menu))
}

/// What the in-window menu lists under `menu`: its own commands, then any submenu's.
pub fn listed_under(menu: MenuName) -> impl Iterator<Item = &'static Command> {
    let submenu = (menu == MenuName::View).then_some(MenuName::Zoom);
    in_menu(menu).chain(submenu.into_iter().flat_map(in_menu))
}

pub fn bind_keys(cx: &mut App) {
    let context = KeyBindingContextPredicate::parse(CONTEXT).ok().map(Rc::new);
    let bindings: Vec<KeyBinding> = COMMANDS
        .iter()
        .flat_map(|command| command.keys.iter().map(move |key| (command, key)))
        .filter_map(|(command, key)| {
            KeyBinding::load(
                &key.keystroke(),
                (command.action)(),
                context.clone(),
                false,
                None,
                cx,
            )
            .ok()
        })
        .collect();
    cx.bind_keys(bindings);
    cx.bind_keys([KeyBinding::new("escape", ShowBrowse, Some(ASKING_CONTEXT))]);
    crate::text_field::bind_keys(cx);
    cx.on_action(|_: &Quit, cx| cx.quit());
}

fn menu_items(menu: MenuName) -> impl Iterator<Item = MenuItem> {
    in_menu(menu).map(|command| MenuItem::Action {
        name: command.label.into(),
        action: (command.action)(),
        os_action: None,
        checked: false,
        disabled: false,
    })
}

/// The macOS menu bar; Windows and Linux draw the same menus inside the window.
pub fn native_menus() -> Vec<Menu> {
    MenuName::ALL
        .into_iter()
        .map(|menu| Menu {
            name: menu.title().into(),
            items: menu_items(menu)
                .chain((menu == MenuName::View).then(|| {
                    MenuItem::Submenu(Menu {
                        name: MenuName::Zoom.title().into(),
                        items: menu_items(MenuName::Zoom).collect(),
                        disabled: false,
                    })
                }))
                .collect(),
            disabled: false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_has_commands_and_every_keystroke_parses() {
        for menu in MenuName::ALL {
            assert!(in_menu(menu).next().is_some(), "{} is empty", menu.title());
        }
        for command in COMMANDS {
            for key in command.keys {
                let keystroke: &'static str = Box::leak(key.keystroke().into_boxed_str());
                assert!(
                    gpui::Keystroke::parse(keystroke).is_ok(),
                    "{}",
                    command.label
                );
            }
        }
    }

    #[test]
    fn the_command_modifier_follows_the_platform() {
        let open = Key::Primary("o");
        if cfg!(target_os = "macos") {
            assert_eq!(
                (open.keystroke(), open.shown()),
                ("cmd-o".into(), "⌘O".into())
            );
        } else {
            assert_eq!(
                (open.keystroke(), open.shown()),
                ("ctrl-o".into(), "Ctrl+O".into())
            );
        }
        assert_eq!(Key::Plain("escape").shown(), "Esc");
    }
}
