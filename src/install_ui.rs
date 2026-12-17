//! The settings window's "Set as my screensaver" banner, and the licence text
//! that travels inside the program now that it is downloaded on its own.

use crate::install::{Installer, Removed, State};
use eframe::egui;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const LICENCES: [&str; 3] = [
    include_str!("../LICENSE-MIT"),
    include_str!("../LICENSE-APACHE"),
    include_str!("../THIRD-PARTY-LICENSES.md"),
];

/// What the banner's buttons asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SetUp,
    Remove,
}

pub struct InstallPanel {
    installer: Installer,
    state: State,
    removable: bool,
    idle_minutes: Option<u32>,
    /// What the last button press did.
    message: Option<Result<String, String>>,
    warm: bool,
    preparing: Arc<AtomicBool>,
    show_licences: bool,
}

impl InstallPanel {
    pub fn new(installer: Installer) -> Self {
        let mut panel = InstallPanel {
            installer,
            state: State::NotInstalled,
            removable: false,
            idle_minutes: None,
            message: None,
            warm: true,
            preparing: Arc::default(),
            show_licences: false,
        };
        panel.look();
        panel
    }

    /// For tests and the headless example, whose "program" cannot be run.
    pub fn without_warm_up(mut self) -> Self {
        self.warm = false;
        self
    }

    /// Starts with the licences window showing (for the headless example).
    pub fn with_licences_open(mut self) -> Self {
        self.show_licences = true;
        self
    }

    pub fn headline(&self) -> String {
        match self.state {
            State::NotInstalled => "aursavr is not your screensaver yet.".into(),
            State::Different => "Your screensaver is a different copy of aursavr.".into(),
            State::Current => match self.idle_minutes {
                Some(1) => "aursavr is your screensaver. It starts after 1 minute idle.".into(),
                Some(n) => {
                    format!("aursavr is your screensaver. It starts after {n} minutes idle.")
                }
                None => "aursavr is your screensaver.".into(),
            },
        }
    }

    /// The label of the button that installs, if there is anything to install.
    pub fn set_up_label(&self) -> Option<&'static str> {
        match self.state {
            State::NotInstalled => Some("Set as my screensaver"),
            State::Different => Some("Replace it with this one"),
            State::Current => None,
        }
    }

    pub fn removable(&self) -> bool {
        self.removable
    }

    pub fn message(&self) -> Option<&Result<String, String>> {
        self.message.as_ref()
    }

    /// The graphics are being prepared, which holds the installed file.
    pub fn busy(&self) -> bool {
        self.preparing.load(Ordering::Relaxed)
    }

    pub fn set_up(&mut self) {
        if self.busy() {
            return;
        }
        self.message = Some(match self.installer.install() {
            Ok(()) => {
                if self.warm {
                    self.prepare_graphics();
                }
                Ok("Done. Your settings here are what it will use.".into())
            }
            Err(e) => Err(format!(
                "Could not install: {e}. Close the screensaver and Windows\u{2019} Screen Saver \
                 Settings window, then try again."
            )),
        });
        self.look();
    }

    pub fn remove(&mut self) {
        if self.busy() {
            return;
        }
        self.message = Some(match self.installer.uninstall() {
            Ok(Removed::Clean) => Ok("Removed. Your settings are kept.".into()),
            Ok(Removed::Leftover(path)) => Ok(format!(
                "Removed. Your settings are kept. You can delete {} once this window is closed.",
                path.display()
            )),
            Err(e) => Err(format!(
                "Could not uninstall: {e}. Close the screensaver and Windows\u{2019} Screen Saver \
                 Settings window, then try again."
            )),
        });
        self.look();
    }

    /// Has the installed file build the shader now, so the screensaver's first
    /// start is quick. It carries on if this window is closed.
    fn prepare_graphics(&self) {
        let target = self.installer.target();
        let preparing = self.preparing.clone();
        preparing.store(true, Ordering::Relaxed);
        std::thread::spawn(move || {
            warm(&target);
            preparing.store(false, Ordering::Relaxed);
        });
    }

    /// Reads the files and registry again. Too slow to do every frame.
    fn look(&mut self) {
        self.state = self.installer.state();
        self.removable = self.installer.removable();
        self.idle_minutes = self.installer.idle_minutes();
    }

    /// Draws the banner and returns the button pressed, if any.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        ui.add_space(4.0);
        let idle = !self.busy();
        ui.horizontal_wrapped(|ui| {
            ui.strong(self.headline());
            if let Some(label) = self.set_up_label() {
                if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                    action = Some(Action::SetUp);
                }
            }
            if self.removable && ui.add_enabled(idle, egui::Button::new("Uninstall")).clicked() {
                action = Some(Action::Remove);
            }
            if ui.link("Licences").clicked() {
                self.show_licences = true;
            }
        });
        if self.busy() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(
                    "Preparing the graphics for first use; this can take a few minutes. \
                     You can close this window.",
                );
            });
        }
        match &self.message {
            Some(Ok(text)) => {
                ui.add(egui::Label::new(text).wrap());
            }
            Some(Err(text)) => {
                let text = egui::RichText::new(text).color(ui.visuals().error_fg_color);
                ui.add(egui::Label::new(text).wrap());
            }
            None => {}
        }
        ui.add_space(4.0);
        self.licences(ui.ctx());
        action
    }

    fn licences(&mut self, ctx: &egui::Context) {
        if !self.show_licences {
            return;
        }
        let lines: Vec<&str> = LICENCES.iter().flat_map(|text| text.lines().chain([""])).collect();
        egui::Window::new("Licences")
            .open(&mut self.show_licences)
            .default_size([560.0, 380.0])
            .show(ctx, |ui| {
                // Only the rows in view are laid out: the text is long.
                let height = ui.text_style_height(&egui::TextStyle::Monospace);
                egui::ScrollArea::both().auto_shrink([false, false]).show_rows(
                    ui,
                    height,
                    lines.len(),
                    |ui, rows| {
                        for line in &lines[rows] {
                            ui.add(egui::Label::new(egui::RichText::new(*line).monospace()).extend());
                        }
                    },
                );
            });
    }
}

/// Runs the installed file with `/warm`, started directly: opening a `.scr`
/// through the shell would run it full screen.
fn warm(target: &Path) {
    let outcome = std::process::Command::new(target).arg("/warm").status();
    if !matches!(&outcome, Ok(status) if status.success()) {
        // Not fatal: the screensaver prepares itself when first run.
        crate::log::log_line(&format!("aursavr: could not prepare the graphics: {outcome:?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::tests::Rig;

    fn panel(rig: &Rig) -> InstallPanel {
        InstallPanel::new(rig.installer()).without_warm_up()
    }

    #[test]
    fn a_fresh_machine_is_offered_the_install() {
        let rig = Rig::new("ui-fresh");
        let panel = panel(&rig);
        assert_eq!(panel.set_up_label(), Some("Set as my screensaver"));
        assert!(!panel.removable());
        assert_eq!(panel.headline(), "aursavr is not your screensaver yet.");
    }

    #[test]
    fn after_setting_up_it_says_so_and_offers_only_removal() {
        let rig = Rig::new("ui-setup");
        let mut panel = panel(&rig);
        panel.set_up();
        assert_eq!(panel.set_up_label(), None);
        assert!(panel.removable());
        assert_eq!(
            panel.headline(),
            "aursavr is your screensaver. It starts after 10 minutes idle."
        );
        assert!(matches!(panel.message(), Some(Ok(_))), "{:?}", panel.message());
    }

    #[test]
    fn another_copy_can_be_replaced() {
        let rig = Rig::new("ui-different");
        panel(&rig).set_up();
        std::fs::write(rig.installer().target(), b"an older program").unwrap();
        let panel = panel(&rig);
        assert_eq!(panel.set_up_label(), Some("Replace it with this one"));
        assert_eq!(panel.headline(), "Your screensaver is a different copy of aursavr.");
    }

    #[test]
    fn removing_offers_the_install_again() {
        let rig = Rig::new("ui-remove");
        let mut panel = panel(&rig);
        panel.set_up();
        panel.remove();
        assert_eq!(panel.set_up_label(), Some("Set as my screensaver"));
        assert!(!panel.removable());
        assert!(matches!(panel.message(), Some(Ok(_))), "{:?}", panel.message());
    }

    #[test]
    fn a_failed_install_says_what_to_close() {
        let rig = Rig::new("ui-fail");
        let mut panel = panel(&rig);
        // A folder where the screensaver file should go cannot be replaced.
        std::fs::create_dir_all(rig.installer().target()).unwrap();
        panel.set_up();
        let Some(Err(text)) = panel.message() else {
            panic!("expected an error, got {:?}", panel.message());
        };
        assert!(text.contains("Screen Saver Settings"), "{text}");
        assert_eq!(panel.set_up_label(), Some("Set as my screensaver"));
    }

    /// The installed file is in use while it builds the shader.
    #[test]
    fn nothing_changes_while_the_graphics_are_being_prepared() {
        let rig = Rig::new("ui-busy");
        let mut panel = panel(&rig);
        panel.set_up();
        panel.preparing.store(true, Ordering::Relaxed);
        assert!(panel.busy());
        panel.remove();
        assert!(rig.installer().target().is_file());
        std::fs::write(rig.installer().target(), b"an older program").unwrap();
        panel.set_up();
        assert_eq!(std::fs::read(rig.installer().target()).unwrap(), b"an older program");
    }

    #[test]
    fn the_licences_travel_inside_the_program() {
        assert!(LICENCES[0].contains("MIT License") || LICENCES[0].contains("Permission is hereby"));
        assert!(LICENCES[1].contains("Apache License"));
        assert!(LICENCES[2].contains("wgpu"));
    }
}
