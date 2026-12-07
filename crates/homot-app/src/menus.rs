//! Pages and menus (MacMenu / NonMacMenuBar / MainNavBar in main.dart).
//!
//! macOS: a native menu bar built with `muda`.  winit's default menu is turned
//! off (see `disable_default_menu`), because its Quit item sends `terminate:`,
//! which exits without asking for confirmation or saving settings.
//! Elsewhere: an in-window egui menu bar with the same commands.

use egui::{Context, KeyboardShortcut, Modifiers, Ui};

/// The app's pages, in navigation-bar order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Data,
    Graph,
    AllStructure,
    AllEvalue,
    SubtreeStructure,
    SubtreeEvalue,
    Sequence,
    Settings,
}

impl Page {
    /// Pages in the navigation bar and View menu (Settings is separate).
    pub const NAV: [Page; 7] = [Page::Data, Page::Graph, Page::AllStructure, Page::AllEvalue, Page::SubtreeStructure, Page::SubtreeEvalue, Page::Sequence];

    pub fn label(self) -> &'static str {
        match self {
            Page::Data => "Select Data",
            Page::Graph => "Taxonomic Display",
            Page::AllStructure => "All Hits by Domain Structure",
            Page::AllEvalue => "All Hits by E-value",
            Page::SubtreeStructure => "Selected Subtree by Domain Structure",
            Page::SubtreeEvalue => "Selected Hits by E-value",
            Page::Sequence => "Selected Sequence",
            Page::Settings => "Settings",
        }
    }

    fn index(self) -> usize {
        Page::NAV.iter().position(|&p| p == self).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    About,
    Settings,
    Quit,
    OpenDatabase,
    AddResults,
    LoadData,
    Export,
    Show(Page),
}

impl Command {
    pub fn all() -> Vec<Command> {
        let mut v = vec![Command::About, Command::Settings, Command::Quit, Command::OpenDatabase, Command::AddResults, Command::LoadData, Command::Export];
        v.extend(Page::NAV.map(Command::Show));
        v
    }

    pub fn label(self) -> &'static str {
        match self {
            Command::About => "About Homot",
            Command::Settings => "Settings…",
            Command::Quit => "Quit Homot",
            Command::OpenDatabase => "Choose Annotations Database…",
            Command::AddResults => "Add Search Results Files…",
            Command::LoadData => "Load Data",
            Command::Export => "Export Page as CSV…",
            Command::Show(p) => p.label(),
        }
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn id(self) -> String {
        match self {
            Command::Show(p) => format!("show-{}", p.index()),
            other => format!("{other:?}"),
        }
    }

    /// Cmd on macOS, Ctrl elsewhere.
    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        use egui::Key;
        const DIGITS: [Key; 7] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7];
        let key = match self {
            Command::Settings => Key::Comma,
            Command::Quit => Key::Q,
            Command::OpenDatabase => Key::O,
            Command::LoadData => Key::L,
            Command::Export => Key::E,
            Command::Show(p) => DIGITS[p.index()],
            _ => return None,
        };
        Some(KeyboardShortcut::new(Modifiers::COMMAND, key))
    }
}

/// Menu layout shared by the native and egui menus: (title, items); None is a separator.
fn menus() -> Vec<(&'static str, Vec<Option<Command>>)> {
    vec![
        ("File", vec![Some(Command::OpenDatabase), Some(Command::AddResults), Some(Command::LoadData), None, Some(Command::Export)]),
        ("View", Page::NAV.iter().map(|&p| Some(Command::Show(p))).collect()),
        ("Help", vec![Some(Command::About)]),
    ]
}

/// Which commands are currently available.
pub type Enabled<'a> = &'a dyn Fn(Command) -> bool;

#[cfg(target_os = "macos")]
pub use native::{disable_default_menu, NativeMenu};

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use muda::accelerator::{Accelerator, Code, Modifiers as M};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use std::sync::mpsc;

    pub struct NativeMenu {
        _menu: Menu,
        items: Vec<(Command, MenuItem)>,
        rx: mpsc::Receiver<Command>,
    }

    fn accel(c: Command) -> Option<Accelerator> {
        const DIGITS: [Code; 7] = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7];
        let code = match c {
            Command::Settings => Code::Comma,
            Command::Quit => Code::KeyQ,
            Command::OpenDatabase => Code::KeyO,
            Command::LoadData => Code::KeyL,
            Command::Export => Code::KeyE,
            Command::Show(p) => DIGITS[p.index()],
            _ => return None,
        };
        Some(Accelerator::new(M::META, code))
    }

    impl NativeMenu {
        /// Must be called once the application (NSApp) exists, e.g. in the eframe app creator.
        pub fn install(ctx: &Context) -> Self {
            let menu = Menu::new();
            let mut items = Vec::new();
            let mut item = |c: Command| {
                let i = MenuItem::with_id(c.id(), c.label(), true, accel(c));
                items.push((c, i.clone()));
                i
            };
            let app = Submenu::new("Homot", true);
            app.append_items(&[
                &item(Command::About),
                &PredefinedMenuItem::separator(),
                &item(Command::Settings),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(None),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                &item(Command::Quit),
            ])
            .expect("app menu");
            menu.append(&app).expect("menu");
            for (title, entries) in menus() {
                if title == "Help" {
                    continue; // About is in the app menu on macOS
                }
                let sub = Submenu::new(title, true);
                for e in entries {
                    match e {
                        Some(c) => sub.append(&item(c)),
                        None => sub.append(&PredefinedMenuItem::separator()),
                    }
                    .expect("menu item");
                }
                menu.append(&sub).expect("menu");
            }
            let window = Submenu::new("Window", true);
            window.append_items(&[&PredefinedMenuItem::minimize(None), &PredefinedMenuItem::fullscreen(None)]).expect("window menu");
            menu.append(&window).expect("menu");
            menu.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();

            // Menu events arrive on the main thread outside egui's frame; forward
            // them and wake egui up.
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            let ids: Vec<(String, Command)> = Command::all().into_iter().map(|c| (c.id(), c)).collect();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                if let Some((_, c)) = ids.iter().find(|(id, _)| *id == e.id().0) {
                    let _ = tx.send(*c);
                    ctx.request_repaint();
                }
            })));
            Self { _menu: menu, items, rx }
        }

        /// Commands chosen since the last call; also updates which items are enabled.
        pub fn poll(&self, enabled: Enabled) -> Vec<Command> {
            for (c, i) in &self.items {
                let e = enabled(*c);
                if i.is_enabled() != e {
                    i.set_enabled(e);
                }
            }
            self.rx.try_iter().collect()
        }
    }

    pub fn disable_default_menu(options: &mut eframe::NativeOptions) {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_default_menu(false);
        }));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn disable_default_menu(_: &mut eframe::NativeOptions) {}

/// In-window menu bar (used when there's no native menu, e.g. in tests).
pub fn menu_bar(ui: &mut Ui, enabled: Enabled) -> Vec<Command> {
    let mut chosen = Vec::new();
    egui::MenuBar::new().ui(ui, |ui| {
        let mut entry = |ui: &mut Ui, c: Command| {
            let mut b = egui::Button::new(c.label());
            if let Some(s) = c.shortcut() {
                b = b.shortcut_text(ui.ctx().format_shortcut(&s));
            }
            if ui.add_enabled(enabled(c), b).clicked() {
                chosen.push(c);
            }
        };
        ui.menu_button("Homot", |ui| {
            entry(ui, Command::Settings);
            ui.separator();
            entry(ui, Command::Quit);
        });
        for (title, entries) in menus() {
            ui.menu_button(title, |ui| {
                for e in entries {
                    match e {
                        Some(c) => entry(ui, c),
                        None => {
                            ui.separator();
                        }
                    }
                }
            });
        }
    });
    chosen
}

/// Keyboard shortcuts, for when the menus are in-window (native menus handle their own).
pub fn shortcuts(ctx: &Context, enabled: Enabled) -> Vec<Command> {
    Command::all()
        .into_iter()
        .filter(|c| enabled(*c))
        .filter(|c| c.shortcut().is_some_and(|s| ctx.input_mut(|i| i.consume_shortcut(&s))))
        .collect()
}
