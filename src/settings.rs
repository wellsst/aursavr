//! The settings window: an eframe app with a live aurora preview.
//!
//! The preview is drawn by the shared [`Renderer`] through an egui-wgpu paint
//! callback, on eframe's own wgpu device and queue. In `prepare` the renderer
//! draws the scene at reduced resolution into a small texture (recorded into
//! egui's encoder, ahead of egui's render pass); in `paint` a tiny blit
//! pipeline upscales that texture into egui's render pass, inside the panel.
//!
//! The editable state ([`SettingsState`]) is plain data with no UI in it, so
//! its rules (what counts as unsaved, what a save does) are unit-tested. The
//! preview is always built from that in-memory state, saved or not.

use crate::config::{Config, PaletteChoice};
use crate::frame::is_supported_format;
use crate::install_ui::{Action, InstallPanel};
use crate::render::Renderer;
use crate::calendar;
use crate::scene::{
    decorate, scene_params, Dance, Detail, Horizon, Occasions, Realism, SceneParams, TreeLight,
    TreeShape,
};
use eframe::egui;
use eframe::egui_wgpu;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Seed for the settings preview's scene.
const PREVIEW_SEED: u32 = 1;
/// About 30 fps: the preview is a guide, not the real thing.
const REPAINT_INTERVAL: Duration = Duration::from_millis(33);
/// Matches the wrap in `scene_params`, so the shader's f32 time stays precise.
const TIME_WRAP: f32 = 86_400.0;

/// Window width (points) from which the controls sit beside the preview.
const WIDE_MIN: f32 = 760.0;
/// Width of the controls panel in the side-by-side layout.
const CONTROLS_WIDTH: f32 = 380.0;
/// Minimum width of the label column, so the widgets of all sections line up.
const LABEL_WIDTH: f32 = 128.0;
/// The preview never grows wider than this.
const PREVIEW_MAX_WIDTH: f32 = 720.0;
/// Starting colours for the custom palette: the classic preset's colours,
/// re-encoded as sRGB swatches. Order: lower fringe, body, upper fringe.
const DEFAULT_CUSTOM: [[u8; 3]; 3] = [[148, 255, 148], [89, 230, 186], [201, 107, 230]];

/// The slider ranges. They must equal the ranges `Config::clamped` enforces
/// (checked by a test), so dragging a slider can never produce a value that
/// would be silently changed on save.
mod ranges {
    use std::ops::RangeInclusive;

    pub const BRIGHTNESS: RangeInclusive<f32> = 0.2..=2.0;
    pub const STAR_DENSITY: RangeInclusive<f32> = 0.0..=1.0;
    pub const SPEED: RangeInclusive<f32> = 0.1..=3.0;
    pub const INTENSITY: RangeInclusive<f32> = 0.2..=2.0;
    pub const CAMERA_SPEED: RangeInclusive<f32> = 0.0..=3.0;
    pub const FPS_CAP: RangeInclusive<u32> = 5..=60;
    pub const RESOLUTION_SCALE: RangeInclusive<f32> = 0.25..=1.0;
    pub const BATTERY_FPS: RangeInclusive<u32> = 5..=30;
    pub const BATTERY_SCALE: RangeInclusive<f32> = 0.25..=1.0;
}

/// Opens the settings window and blocks until it is closed.
pub fn run_settings(cfg: Config) -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("aursavr settings")
            .with_inner_size([900.0, 560.0])
            .with_min_inner_size([420.0, 520.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "aursavr",
        options,
        Box::new(move |cc| Ok(Box::new(SettingsApp::new(cc, cfg)?))),
    )?;
    Ok(())
}

/// Advances animation time by `dt` wall seconds at `speed`, wrapping at a day.
///
/// Accumulating (rather than computing `wall * speed`) keeps the aurora
/// continuous while the speed slider is dragged.
pub fn advance_time(time: f32, dt: f32, speed: f32) -> f32 {
    let step = if dt.is_finite() && speed.is_finite() { dt.max(0.0) * speed } else { 0.0 };
    let t = (time + step).rem_euclid(TIME_WRAP);
    if t.is_finite() && t < TIME_WRAP {
        t
    } else {
        0.0
    }
}

/// Size in physical pixels of the reduced-resolution preview texture for a
/// panel of `points` logical size. Always at least 1x1.
pub fn scaled_pixels(points: (f32, f32), pixels_per_point: f32, scale: f32) -> (u32, u32) {
    let f = pixels_per_point * scale;
    let dim = |p: f32| {
        let v = (p * f).round();
        if v.is_finite() && v >= 1.0 {
            v as u32
        } else {
            1
        }
    };
    (dim(points.0), dim(points.1))
}

/// What the status line says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Nothing has been changed or saved yet.
    Clean,
    /// The last save succeeded and nothing changed since.
    Saved,
    /// There are edits that are not on disk.
    Unsaved,
    /// The last save failed; the text is the error.
    Error(String),
}

/// The settings being edited, and whether they differ from what is on disk.
#[derive(Clone, Debug)]
pub struct SettingsState {
    pub cfg: Config,
    /// True when `cfg` has been changed since it was loaded or last saved.
    pub dirty: bool,
    saved: bool,
    save_error: Option<String>,
}

impl SettingsState {
    pub fn new(cfg: Config) -> Self {
        SettingsState { cfg, dirty: false, saved: false, save_error: None }
    }

    /// Lets `f` edit the config; marks it dirty only if a value really changed.
    /// A real change also clears a failed save's error, so the status line
    /// goes back to "Unsaved changes".
    pub fn update(&mut self, f: impl FnOnce(&mut Config)) {
        let before = self.cfg;
        f(&mut self.cfg);
        if self.cfg != before {
            self.dirty = true;
            self.save_error = None;
        }
    }

    /// Restores every setting to its default (dirty if that changed anything).
    pub fn reset(&mut self) {
        self.update(Config::reset);
    }

    /// Writes the (clamped) config to `path`. `dirty` is cleared only on success.
    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        match self.cfg.clamped().save_to(path) {
            Ok(()) => {
                self.dirty = false;
                self.saved = true;
                self.save_error = None;
                Ok(())
            }
            Err(e) => {
                self.save_error = Some(e.to_string());
                Err(e)
            }
        }
    }

    pub fn status(&self) -> Status {
        if let Some(e) = &self.save_error {
            Status::Error(e.clone())
        } else if self.dirty {
            Status::Unsaved
        } else if self.saved {
            Status::Saved
        } else {
            Status::Clean
        }
    }
}

/// The settings UI and its preview state, independent of eframe so it can
/// also be driven headlessly (see `examples/embed.rs`).
pub struct SettingsView {
    pub state: SettingsState,
    save_path: PathBuf,
    /// The custom palette's colours, kept while another palette is selected so
    /// switching back does not lose them.
    custom: [[u8; 3]; 3],
    anim_time: f32,
    start: Instant,
    last: Instant,
    /// The install banner; none unless the window was given one.
    installer: Option<InstallPanel>,
    /// False while the preview's shader is still being built.
    preview_ready: Arc<AtomicBool>,
    /// Why the last full-screen preview could not start, if it could not.
    full_screen_error: Option<String>,
}

impl SettingsView {
    /// A view that saves to [`Config::default_path`].
    pub fn new(cfg: Config) -> Self {
        let now = Instant::now();
        let custom = match cfg.palette {
            PaletteChoice::Custom(c) => c,
            _ => DEFAULT_CUSTOM,
        };
        SettingsView {
            state: SettingsState::new(cfg),
            save_path: Config::default_path(),
            custom,
            anim_time: 0.0,
            start: now,
            last: now,
            installer: None,
            preview_ready: Arc::new(AtomicBool::new(true)),
            full_screen_error: None,
        }
    }

    /// Restores every setting to its default, including the remembered
    /// custom palette colours.
    pub fn reset(&mut self) {
        self.state.reset();
        self.custom = DEFAULT_CUSTOM;
    }

    /// Saves to `path` instead of the default location.
    pub fn with_save_path(mut self, path: PathBuf) -> Self {
        self.save_path = path;
        self
    }

    /// Adds the banner that installs this program as the screensaver.
    pub fn with_installer(mut self, installer: InstallPanel) -> Self {
        self.installer = Some(installer);
        self
    }

    /// Saves any unsaved settings, then installs: the screensaver should look
    /// like what this window shows. A failed save installs nothing.
    pub fn set_as_screensaver(&mut self) {
        if self.state.dirty && self.state.save(&self.save_path).is_err() {
            return;
        }
        if let Some(installer) = &mut self.installer {
            installer.set_up();
        }
    }

    /// Puts the preview's GPU resources into egui-wgpu's callback resources.
    /// Must be called once, with egui's device, queue and target format,
    /// before the first [`Self::ui`] frame is painted.
    pub fn install_preview(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        resources: &mut egui_wgpu::CallbackResources,
    ) {
        resources.insert(PreviewResources::new(device, queue, target_format));
    }

    /// Draws the controls and the live preview. Returns true when the user
    /// asked to close the window.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        egui::Panel::bottom("actions").show(ui, |ui| close = self.actions(ui));
        let mut action = None;
        if let Some(installer) = &mut self.installer {
            egui::Panel::top("install").show(ui, |ui| action = installer.ui(ui));
        }
        match action {
            Some(Action::SetUp) => self.set_as_screensaver(),
            Some(Action::Remove) => {
                if let Some(installer) = &mut self.installer {
                    installer.remove();
                }
            }
            None => {}
        }

        let wide = ui.available_width() >= WIDE_MIN;
        let params = self.frame_params();
        let ready = self.preview_ready.load(Ordering::Relaxed);
        let scale = self.state.cfg.clamped().resolution_scale;
        if wide {
            egui::Panel::right("controls")
                .resizable(false)
                .exact_size(CONTROLS_WIDTH)
                .show(ui, |ui| self.controls(ui));
            egui::CentralPanel::default_margins().show(ui, |ui| {
                let max_h = ui.available_height();
                preview(ui, params, scale, max_h, true, ready);
            });
        } else {
            let max_h = ui.ctx().content_rect().height() * 0.4;
            egui::Panel::top("preview")
                .resizable(false)
                .show(ui, |ui| preview(ui, params, scale, max_h, false, ready));
            egui::CentralPanel::default_margins().show(ui, |ui| self.controls(ui));
        }
        close
    }

    /// Status line and the Save / Reset / Close buttons.
    fn actions(&mut self, ui: &mut egui::Ui) -> bool {
        let mut close = false;
        match self.state.status() {
            Status::Clean => {
                ui.weak("No changes");
            }
            Status::Saved => {
                ui.label("Saved");
            }
            Status::Unsaved => {
                ui.colored_label(ui.visuals().warn_fg_color, "Unsaved changes");
            }
            Status::Error(e) => {
                let text = format!("Could not save: {e}");
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text).color(ui.visuals().error_fg_color),
                    )
                    .wrap(),
                );
            }
        }
        if let Some(e) = &self.full_screen_error {
            let text = format!("Could not start the full-screen preview: {e}");
            ui.add(
                egui::Label::new(egui::RichText::new(text).color(ui.visuals().error_fg_color))
                    .wrap(),
            );
        }
        ui.horizontal(|ui| {
            if cfg!(windows)
                && ui
                    .button("Preview full screen")
                    .on_hover_text(
                        "Run the real screensaver, full screen, with the settings as they are \
                         now (saved or not). Press a key or move the mouse to come back.",
                    )
                    .clicked()
            {
                self.full_screen_error =
                    crate::tryout::launch(&self.state.cfg).err().map(|e| e.to_string());
            }
            let save = ui.add_enabled(self.state.dirty, egui::Button::new("Save"));
            if save.clicked() {
                // The outcome is shown in the status line.
                let _ = self.state.save(&self.save_path);
            }
            if ui.button("Reset to defaults").clicked() {
                self.reset();
            }
            if ui.button("Close").clicked() {
                close = true;
            }
        });
        close
    }

    /// The scrollable settings sections.
    fn controls(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().slider_width = 130.0;
            let mut cfg = self.state.cfg;
            let mut custom = self.custom;

            section(ui, "Look", |ui| look_rows(ui, &mut cfg, &mut custom));
            section(ui, "Motion", |ui| motion_rows(ui, &mut cfg));
            section(ui, "Performance", |ui| performance_rows(ui, &mut cfg));

            self.custom = custom;
            self.state.update(|c| *c = cfg);
        });
    }

    fn frame_params(&mut self) -> SceneParams {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let cfg = self.state.cfg.clamped();
        self.anim_time = advance_time(self.anim_time, dt, cfg.speed);
        let wall = now.duration_since(self.start).as_secs_f32();
        let mut params = scene_params(&cfg, wall, PREVIEW_SEED);
        params.time = self.anim_time;
        decorate(&mut params, cfg.occasions, calendar::today(), wall);
        crate::scene::add_moon(&mut params, cfg.moon, calendar::today_moon());
        crate::scene::add_moon_look(&mut params, cfg.moon, calendar::today());
        crate::scene::add_planets(&mut params, cfg.planets);
        crate::scene::add_milky_way(&mut params, cfg.milky_way);
        crate::scene::add_satellites(&mut params, cfg.satellites, wall);
        crate::scene::add_wildlife(&mut params, cfg.wildlife, calendar::today(), wall);
        params
    }
}

/// Reserves a 16:9 area (at most `max_h` high, `PREVIEW_MAX_WIDTH` wide) and
/// queues the aurora paint callback for it. `centre_v` also centres it
/// vertically in the space left. Until the shader is built (`ready` false) it
/// says so instead.
fn preview(
    ui: &mut egui::Ui,
    params: SceneParams,
    scale: f32,
    max_h: f32,
    centre_v: bool,
    ready: bool,
) {
    let avail = ui.available_size();
    let mut w = avail.x.min(PREVIEW_MAX_WIDTH);
    if w * 9.0 / 16.0 > max_h {
        w = (max_h * 16.0 / 9.0).max(1.0);
    }
    let h = w * 9.0 / 16.0;
    let outer_h = if centre_v { avail.y.max(h) } else { h };
    let (outer, _) = ui.allocate_exact_size(egui::vec2(avail.x, outer_h), egui::Sense::hover());
    let rect = egui::Rect::from_center_size(outer.center(), egui::vec2(w, h));
    if !ready {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "Preparing the preview\u{2026}\nThe first time can take a minute.",
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().weak_text_color(),
        );
        return;
    }
    let size_px = scaled_pixels((w, h), ui.ctx().pixels_per_point(), scale);
    ui.painter()
        .add(egui_wgpu::Callback::new_paint_callback(rect, AuroraCallback { params, size_px }));
}

/// A titled, open-by-default group of label/widget rows.
fn section(ui: &mut egui::Ui, title: &str, rows: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(egui::RichText::new(title).strong())
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new(title)
                .num_columns(2)
                .min_col_width(LABEL_WIDTH)
                .spacing([12.0, 6.0])
                .show(ui, rows);
        });
}

/// One grid row: a label and a widget, both greyed out when `enabled` is false.
/// `tip` is shown when hovering the widget, also while it is disabled.
fn row(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    tip: Option<&str>,
    widget: impl FnOnce(&mut egui::Ui) -> egui::Response,
) {
    ui.add_enabled(enabled, egui::Label::new(label));
    let response = ui.add_enabled_ui(enabled, widget).inner;
    if let Some(tip) = tip {
        if enabled {
            response.on_hover_text(tip);
        } else {
            response.on_disabled_hover_text(tip);
        }
    }
    ui.end_row();
}

fn slider_f32(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> egui::Response {
    ui.add(egui::Slider::new(value, range).fixed_decimals(2))
}

fn slider_fps(
    ui: &mut egui::Ui,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
) -> egui::Response {
    ui.add(egui::Slider::new(value, range).suffix(" fps"))
}

fn palette_name(p: PaletteChoice) -> &'static str {
    match p {
        PaletteChoice::Classic => "Classic green/purple",
        PaletteChoice::AllGreen => "All green",
        PaletteChoice::BlueTeal => "Blue/teal",
        PaletteChoice::Custom(_) => "Custom",
    }
}

fn horizon_name(h: Horizon) -> &'static str {
    match h {
        Horizon::Pines => "Hills and trees",
        Horizon::Mountains => "Mountain ridges",
        Horizon::Flat => "Snowfield",
        Horizon::Forest => "Forest edge",
        Horizon::Lake => "Lake shore",
    }
}

fn realism_name(r: Realism) -> &'static str {
    match r {
        Realism::Efficient => "Efficient",
        Realism::Realistic => "Realistic (uses more GPU)",
    }
}

fn detail_name(d: Detail) -> &'static str {
    match d {
        Detail::Light => "Light (least GPU)",
        Detail::Standard => "Standard",
        Detail::Rich => "Rich (most GPU)",
    }
}

fn tree_shape_name(s: TreeShape) -> &'static str {
    match s {
        TreeShape::Simple => "Simple cones",
        TreeShape::Natural => "Natural",
    }
}

fn tree_light_name(l: TreeLight) -> &'static str {
    match l {
        TreeLight::Off => "Off",
        TreeLight::Soft => "Soft",
        TreeLight::Rich => "Rich (strongest)",
    }
}

fn occasions_name(o: Occasions) -> &'static str {
    match o {
        Occasions::Auto => "Auto (follow the calendar)",
        Occasions::Off => "Off",
    }
}

fn dance_name(d: Dance) -> &'static str {
    match d {
        Dance::Calm => "Calm wisps",
        Dance::Rolling => "Drifting islands",
        Dance::Substorm => "Substorm bursts",
    }
}

fn look_rows(ui: &mut egui::Ui, cfg: &mut Config, custom: &mut [[u8; 3]; 3]) {
    row(ui, "Palette", true, None, |ui| {
        egui::ComboBox::from_id_salt("palette")
            .selected_text(palette_name(cfg.palette))
            .show_ui(ui, |ui| {
                for choice in
                    [PaletteChoice::Classic, PaletteChoice::AllGreen, PaletteChoice::BlueTeal]
                {
                    if ui.selectable_label(cfg.palette == choice, palette_name(choice)).clicked() {
                        cfg.palette = choice;
                    }
                }
                let is_custom = matches!(cfg.palette, PaletteChoice::Custom(_));
                if ui.selectable_label(is_custom, "Custom").clicked() && !is_custom {
                    cfg.palette = PaletteChoice::Custom(*custom);
                }
            })
            .response
    });
    if let PaletteChoice::Custom(colours) = &mut cfg.palette {
        row(ui, "Custom colours", true, None, |ui| {
            ui.horizontal(|ui| {
                for (colour, name) in colours.iter_mut().zip(["Lower fringe", "Body", "Upper fringe"])
                {
                    ui.color_edit_button_srgb(colour).on_hover_text(name);
                }
            })
            .response
        });
        *custom = *colours;
    }
    row(ui, "Brightness", true, None, |ui| slider_f32(ui, &mut cfg.brightness, ranges::BRIGHTNESS));
    row(ui, "Star density", true, None, |ui| {
        slider_f32(ui, &mut cfg.star_density, ranges::STAR_DENSITY)
    });
    row(ui, "Horizon", true, None, |ui| {
        egui::ComboBox::from_id_salt("horizon")
            .selected_text(horizon_name(cfg.horizon))
            .show_ui(ui, |ui| {
                for h in Horizon::ALL {
                    ui.selectable_value(&mut cfg.horizon, h, horizon_name(h));
                }
            })
            .response
    });
    row(
        ui,
        "Realism",
        true,
        Some("Realistic draws the aurora as separate patches of light that come and go in a 3D sky; it costs more GPU."),
        |ui| {
            egui::ComboBox::from_id_salt("realism")
                .selected_text(realism_name(cfg.realism))
                .show_ui(ui, |ui| {
                    for r in [Realism::Efficient, Realism::Realistic] {
                        ui.selectable_value(&mut cfg.realism, r, realism_name(r));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Aurora dance" } else { "Aurora dance (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("How the Realistic aurora moves: a few slow, faint wisps; patches that sweep, curl and pulse on their own; or quiet spells broken by bright bursts."),
        |ui| {
            egui::ComboBox::from_id_salt("dance")
                .selected_text(dance_name(cfg.dance))
                .show_ui(ui, |ui| {
                    for d in [Dance::Calm, Dance::Rolling, Dance::Substorm] {
                        ui.selectable_value(&mut cfg.dance, d, dance_name(d));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Aurora detail" } else { "Aurora detail (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("How much GPU the Realistic aurora may use: Light draws fewer patches with soft rays, Rich draws one more with finer rays."),
        |ui| {
            egui::ComboBox::from_id_salt("detail")
                .selected_text(detail_name(cfg.detail))
                .show_ui(ui, |ui| {
                    for d in Detail::ALL {
                        ui.selectable_value(&mut cfg.detail, d, detail_name(d));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Tree shape" } else { "Tree shape (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("How the foreground trees are drawn: simple smooth cones, or natural conifers with drooping, uneven boughs."),
        |ui| {
            egui::ComboBox::from_id_salt("tree_shape")
                .selected_text(tree_shape_name(cfg.tree_shape))
                .show_ui(ui, |ui| {
                    for s in TreeShape::ALL {
                        ui.selectable_value(&mut cfg.tree_shape, s, tree_shape_name(s));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Tree light" } else { "Tree light (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("How much the aurora lights the land: a rim of its colour along the near trees and mist low on the farther hills. Off draws flat colour."),
        |ui| {
            egui::ComboBox::from_id_salt("tree_light")
                .selected_text(tree_light_name(cfg.tree_light))
                .show_ui(ui, |ui| {
                    for l in TreeLight::ALL {
                        ui.selectable_value(&mut cfg.tree_light, l, tree_light_name(l));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Occasions" } else { "Occasions (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("Follow the year: a cabin and snow in winter, fairy lights that build up to Christmas, fireworks around New Year, fireflies in summer, pumpkins and bats at Halloween, and shooting stars that come more often on meteor shower nights."),
        |ui| {
            egui::ComboBox::from_id_salt("occasions")
                .selected_text(occasions_name(cfg.occasions))
                .show_ui(ui, |ui| {
                    for o in Occasions::ALL {
                        ui.selectable_value(&mut cfg.occasions, o, occasions_name(o));
                    }
                })
                .response
        },
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Moon" } else { "Moon (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("The moon, at the phase it really has tonight. It hangs in the sky and drifts with the stars. It does not depend on Occasions."),
        |ui| ui.checkbox(&mut cfg.moon, "On"),
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Planets" } else { "Planets (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("Two planets among the stars: steady points of light, brighter than the stars and a little coloured. They stay where they are in the sky and drift with the stars. They are for the look of it, not an astronomer's chart. It does not depend on Occasions."),
        |ui| ui.checkbox(&mut cfg.planets, "On"),
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Satellites" } else { "Satellites (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("A satellite now and then: a small steady point of light that crosses the sky in about a minute, sometimes fading into the Earth's shadow, sometimes flaring briefly. It does not depend on Occasions."),
        |ui| ui.checkbox(&mut cfg.satellites, "On"),
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Milky Way" } else { "Milky Way (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("A faint band of stars and dust across the sky, tilted differently on each screen. It is dimmed by the moon (nearly gone at full moon, clearest at new moon). It does not depend on Occasions."),
        |ui| ui.checkbox(&mut cfg.milky_way, "On"),
    );
    row(
        ui,
        if cfg.realism == Realism::Realistic { "Wildlife" } else { "Wildlife (Realistic only)" },
        cfg.realism == Realism::Realistic,
        Some("Animals that pass now and then: geese crossing the sky in spring and autumn, when they migrate; an owl gliding by; a fox or a deer walking the ground; and, on the lake in summer, a loon that dives. It does not depend on Occasions."),
        |ui| ui.checkbox(&mut cfg.wildlife, "On"),
    );
}

fn motion_rows(ui: &mut egui::Ui, cfg: &mut Config) {
    row(ui, "Aurora speed", true, None, |ui| slider_f32(ui, &mut cfg.speed, ranges::SPEED));
    row(ui, "Intensity", true, None, |ui| slider_f32(ui, &mut cfg.intensity, ranges::INTENSITY));
    row(
        ui,
        "Camera movement",
        true,
        Some("A slow drift of the sky and the distant ridges. The nearest trees stand still and now and then fade to a new stretch of ground."),
        |ui| ui.checkbox(&mut cfg.camera_enabled, "On"),
    );
    row(ui, "Camera speed", cfg.camera_enabled, None, |ui| {
        slider_f32(ui, &mut cfg.camera_speed, ranges::CAMERA_SPEED)
    });
}

fn performance_rows(ui: &mut egui::Ui, cfg: &mut Config) {
    row(
        ui,
        "Frame-rate cap",
        true,
        Some("Fewer frames per second use less GPU and power."),
        |ui| slider_fps(ui, &mut cfg.fps_cap, ranges::FPS_CAP),
    );
    row(
        ui,
        "Render quality",
        true,
        Some(
            "The aurora is drawn at this fraction of full size and upscaled; lower saves GPU. \
             On screens bigger than 1080p this is the quality a 1080p screen would get \
             (never below the lowest setting).",
        ),
        |ui| slider_f32(ui, &mut cfg.resolution_scale, ranges::RESOLUTION_SCALE),
    );
    row(
        ui,
        "Battery-aware",
        true,
        Some("On battery power, drop to the lower frame rate and quality below, and use the Efficient look instead of Realistic, to save power."),
        |ui| ui.checkbox(&mut cfg.battery_aware, "On"),
    );
    row(
        ui,
        "Battery frame rate",
        cfg.battery_aware,
        Some("Frame-rate cap used while running on battery."),
        |ui| slider_fps(ui, &mut cfg.battery_fps, ranges::BATTERY_FPS),
    );
    row(
        ui,
        "Battery quality",
        cfg.battery_aware,
        Some(
            "Render quality used while running on battery; lower saves more power. \
             On screens bigger than 1080p this is the quality a 1080p screen would get \
             (never below the lowest setting).",
        ),
        |ui| slider_f32(ui, &mut cfg.battery_scale, ranges::BATTERY_SCALE),
    );
    row(
        ui,
        "Blank other monitors",
        true,
        Some("Secondary monitors stay black, so only one screen is rendered."),
        |ui| ui.checkbox(&mut cfg.blank_secondary, "On"),
    );
}

struct SettingsApp {
    view: SettingsView,
}

impl SettingsApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        cfg: Config,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let rs = cc
            .wgpu_render_state
            .as_ref()
            .ok_or("the settings preview needs eframe's wgpu renderer")?;
        if !is_supported_format(rs.target_format) {
            return Err(format!(
                "the settings preview needs an 8-bit target, not {:?}",
                rs.target_format
            )
            .into());
        }
        let mut view = SettingsView::new(cfg);
        #[cfg(windows)]
        if let Some(installer) = crate::install::for_this_program() {
            view = view.with_installer(InstallPanel::new(installer));
        }

        // The shader can take most of a minute to build the first time, as on a
        // fresh download. Not on this thread, or Windows would call the window
        // "not responding" (and nothing would show until it finished).
        view.preview_ready.store(false, Ordering::Relaxed);
        let ready = view.preview_ready.clone();
        let (device, queue, format) = (rs.device.clone(), rs.queue.clone(), rs.target_format);
        let renderer = rs.renderer.clone();
        let ctx = cc.egui_ctx.clone();
        std::thread::Builder::new().name("aursavr-preview".into()).spawn(move || {
            let resources = PreviewResources::new(&device, &queue, format);
            renderer.write().callback_resources.insert(resources);
            ready.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        })?;
        Ok(SettingsApp { view })
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.view.ui(ui) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint_after(REPAINT_INTERVAL);
    }
}

/// One frame's request to draw the aurora into the panel.
struct AuroraCallback {
    params: SceneParams,
    /// Size of the reduced-resolution texture, in pixels.
    size_px: (u32, u32),
}

impl egui_wgpu::CallbackTrait for AuroraCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(res) = resources.get_mut::<PreviewResources>() {
            res.draw_scene(device, egui_encoder, self.size_px, &self.params);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(res) = resources.get::<PreviewResources>() {
            res.paint(render_pass);
        }
    }
}

const BLIT_SHADER: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: VsOut;
    out.pos = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(tex, samp, in.uv).rgb, 1.0);
}
"#;

struct SceneTexture {
    size: (u32, u32),
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// GPU state for the settings preview, kept in egui-wgpu's callback resources.
///
/// The scene texture has the same format as egui's target, so the blit is a
/// plain copy-with-filtering: for an sRGB format, sampling decodes and
/// writing re-encodes.
struct PreviewResources {
    renderer: Renderer,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    scene: Option<SceneTexture>,
}

impl PreviewResources {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("settings blit"),
            source: wgpu::ShaderSource::Wgsl(BLIT_SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("settings blit layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("settings blit"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // Must match egui's render pass: one colour target of `format`,
        // sample count 1 (NativeOptions::multisampling is 0) and no depth.
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("settings blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("settings blit sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        PreviewResources {
            renderer: Renderer::new(device, queue, format),
            format,
            pipeline,
            layout,
            sampler,
            scene: None,
        }
    }

    /// Records the scene into the reduced-size texture. The renderer runs at
    /// scale 1.0 here because the texture itself is already reduced; the
    /// upscale happens in [`Self::paint`].
    fn draw_scene(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        size: (u32, u32),
        params: &SceneParams,
    ) {
        let max = device.limits().max_texture_dimension_2d;
        let size = (size.0.clamp(1, max), size.1.clamp(1, max));
        if self.scene.as_ref().map(|s| s.size) != Some(size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("settings scene"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("settings blit"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.scene = Some(SceneTexture { size, view, bind_group });
        }
        let scene = self.scene.as_ref().expect("scene texture ensured above");
        self.renderer.render(encoder, &scene.view, size, 1.0, params);
    }

    /// Upscales the scene texture into egui's pass; egui has already set the
    /// viewport to the panel rectangle and the scissor to its clip rect.
    fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(scene) = &self.scene {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &scene.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tree_settings_have_a_distinct_name_for_every_value() {
        let shapes: Vec<_> = TreeShape::ALL.iter().map(|s| tree_shape_name(*s)).collect();
        let lights: Vec<_> = TreeLight::ALL.iter().map(|l| tree_light_name(*l)).collect();
        for names in [&shapes, &lights] {
            let mut sorted = names.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), names.len(), "{names:?}");
            assert!(names.iter().all(|n| !n.is_empty()));
        }
    }

    use super::*;
    use crate::install::tests::Rig;

    #[test]
    fn every_occasions_setting_has_a_distinct_name() {
        let names: Vec<_> = Occasions::ALL.iter().map(|o| occasions_name(*o)).collect();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
    }

    #[test]
    fn advance_scales_by_speed() {
        assert!((advance_time(10.0, 0.5, 2.0) - 11.0).abs() < 1e-5);
    }

    #[test]
    fn advance_wraps_at_a_day() {
        let t = advance_time(86_399.5, 1.0, 1.0);
        assert!((t - 0.5).abs() < 1e-2, "{t}");
    }

    #[test]
    fn advance_ignores_bad_input() {
        assert_eq!(advance_time(5.0, f32::NAN, 1.0), 5.0);
        assert_eq!(advance_time(5.0, 1.0, f32::INFINITY), 5.0);
        assert_eq!(advance_time(5.0, -3.0, 1.0), 5.0);
        assert_eq!(advance_time(f32::NAN, 1.0, 1.0), 0.0);
    }

    #[test]
    fn scaled_pixels_applies_dpi_and_scale() {
        assert_eq!(scaled_pixels((600.0, 400.0), 1.5, 0.5), (450, 300));
    }

    /// A unique scratch directory under the system temp dir, removed on drop.
    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir()
                .join(format!("aursavr-settings-test-{}-{}", std::process::id(), name));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn new_state_is_clean() {
        let s = SettingsState::new(Config::default());
        assert!(!s.dirty);
        assert_eq!(s.status(), Status::Clean);
    }

    #[test]
    fn update_sets_dirty_only_on_a_real_change() {
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.fps_cap = Config::default().fps_cap);
        assert!(!s.dirty, "writing the same value must not dirty the state");
        s.update(|c| c.fps_cap = 12);
        assert!(s.dirty);
        assert_eq!(s.cfg.fps_cap, 12);
    }

    #[test]
    fn reset_after_a_change_equals_default_and_is_dirty() {
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.fps_cap = 12);
        s.dirty = false;
        s.reset();
        assert_eq!(s.cfg, Config::default());
        assert!(s.dirty);
    }

    #[test]
    fn reset_of_defaults_is_not_dirty() {
        let mut s = SettingsState::new(Config::default());
        s.reset();
        assert!(!s.dirty);
    }

    #[test]
    fn save_clears_dirty_and_round_trips() {
        let scratch = Scratch::new("save");
        let path = scratch.0.join("sub").join("config.toml");
        let mut s = SettingsState::new(Config::default());
        s.update(|c| {
            c.fps_cap = 20;
            c.palette = PaletteChoice::Custom([[1, 2, 3], [4, 5, 6], [7, 8, 9]]);
        });
        assert!(s.dirty);
        s.save(&path).unwrap();
        assert!(!s.dirty);
        assert_eq!(s.status(), Status::Saved);
        assert_eq!(Config::load_from(&path), s.cfg);
    }

    #[test]
    fn save_writes_the_clamped_config() {
        let scratch = Scratch::new("clamp");
        let path = scratch.0.join("config.toml");
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.fps_cap = 10_000);
        s.save(&path).unwrap();
        assert_eq!(Config::load_from(&path).fps_cap, 60);
    }

    #[test]
    fn failed_save_keeps_dirty_and_reports_the_error() {
        let scratch = Scratch::new("fail");
        let file = scratch.0.join("plain-file");
        std::fs::write(&file, "x").unwrap();
        let path = file.join("config.toml"); // a directory cannot be made inside a file
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.speed = 2.0);
        assert!(s.save(&path).is_err());
        assert!(s.dirty);
        assert!(matches!(s.status(), Status::Error(ref m) if !m.is_empty()));
    }

    fn view_with_installer(rig: &Rig, save_to: std::path::PathBuf) -> SettingsView {
        SettingsView::new(Config::default())
            .with_save_path(save_to)
            .with_installer(InstallPanel::new(rig.installer()).without_warm_up())
    }

    #[test]
    fn setting_as_screensaver_saves_the_unsaved_settings_first() {
        let rig = Rig::new("view-save");
        let scratch = Scratch::new("install-save");
        let path = scratch.0.join("config.toml");
        let mut view = view_with_installer(&rig, path.clone());
        view.state.update(|c| c.speed = 2.0);
        view.set_as_screensaver();
        assert_eq!(Config::load_from(&path).speed, 2.0);
        assert!(!view.state.dirty);
        assert!(rig.installer().target().is_file());
    }

    #[test]
    fn a_failed_save_stops_the_install() {
        let rig = Rig::new("view-fail");
        let scratch = Scratch::new("install-fail");
        let file = scratch.0.join("plain-file");
        std::fs::write(&file, "x").unwrap();
        let mut view = view_with_installer(&rig, file.join("config.toml"));
        view.state.update(|c| c.speed = 2.0);
        view.set_as_screensaver();
        assert!(matches!(view.state.status(), Status::Error(_)));
        assert!(!rig.installer().target().exists());
    }

    #[test]
    fn editing_after_a_failed_save_clears_the_error() {
        let scratch = Scratch::new("edit-after-fail");
        let file = scratch.0.join("plain-file");
        std::fs::write(&file, "x").unwrap();
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.speed = 2.0);
        assert!(s.save(&file.join("config.toml")).is_err());
        s.update(|c| c.speed = 2.0); // no real change: the error stays
        assert!(matches!(s.status(), Status::Error(_)));
        s.update(|c| c.speed = 2.5);
        assert_eq!(s.status(), Status::Unsaved);
    }

    #[test]
    fn view_reset_restores_the_default_custom_colours() {
        let mine = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
        let mut view =
            SettingsView::new(Config { palette: PaletteChoice::Custom(mine), ..Config::default() });
        assert_eq!(view.custom, mine);
        view.reset();
        assert_eq!(view.state.cfg, Config::default());
        assert_eq!(view.custom, DEFAULT_CUSTOM);
    }

    #[test]
    fn editing_after_a_save_makes_it_unsaved_again() {
        let scratch = Scratch::new("edit-after");
        let path = scratch.0.join("config.toml");
        let mut s = SettingsState::new(Config::default());
        s.update(|c| c.speed = 2.0);
        s.save(&path).unwrap();
        s.update(|c| c.speed = 2.5);
        assert_eq!(s.status(), Status::Unsaved);
    }

    #[test]
    fn ui_ranges_equal_the_clamp_ranges() {
        let lo = Config {
            brightness: -9.0,
            star_density: -9.0,
            speed: -9.0,
            intensity: -9.0,
            camera_speed: -9.0,
            fps_cap: 0,
            resolution_scale: -9.0,
            battery_fps: 0,
            battery_scale: -9.0,
            ..Config::default()
        }
        .clamped();
        let hi = Config {
            brightness: 99.0,
            star_density: 99.0,
            speed: 99.0,
            intensity: 99.0,
            camera_speed: 99.0,
            fps_cap: u32::MAX,
            resolution_scale: 99.0,
            battery_fps: u32::MAX,
            battery_scale: 99.0,
            ..Config::default()
        }
        .clamped();
        let f = |r: std::ops::RangeInclusive<f32>| (*r.start(), *r.end());
        let u = |r: std::ops::RangeInclusive<u32>| (*r.start(), *r.end());
        assert_eq!(f(ranges::BRIGHTNESS), (lo.brightness, hi.brightness));
        assert_eq!(f(ranges::STAR_DENSITY), (lo.star_density, hi.star_density));
        assert_eq!(f(ranges::SPEED), (lo.speed, hi.speed));
        assert_eq!(f(ranges::INTENSITY), (lo.intensity, hi.intensity));
        assert_eq!(f(ranges::CAMERA_SPEED), (lo.camera_speed, hi.camera_speed));
        assert_eq!(u(ranges::FPS_CAP), (lo.fps_cap, hi.fps_cap));
        assert_eq!(f(ranges::RESOLUTION_SCALE), (lo.resolution_scale, hi.resolution_scale));
        assert_eq!(u(ranges::BATTERY_FPS), (lo.battery_fps, hi.battery_fps));
        assert_eq!(f(ranges::BATTERY_SCALE), (lo.battery_scale, hi.battery_scale));
    }

    #[test]
    fn scaled_pixels_never_zero() {
        assert_eq!(scaled_pixels((0.0, -5.0), 1.0, 0.5), (1, 1));
        assert_eq!(scaled_pixels((f32::NAN, 1.0), 1.0, 0.5), (1, 1));
    }
}
