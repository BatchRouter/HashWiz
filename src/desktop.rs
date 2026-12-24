use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use anyhow::Result;
use eframe::egui::{self, Frame, Key, Margin, Modifiers, Ui};
use wiz_ui::settings::{SettingsPage, SettingsState, settings_card, settings_view};
use wiz_ui::{Button, Header, Icon, Product, fonts, metrics};

use crate::duplicates::{self, DuplicateReport};
use crate::files::{self, Algorithm, HashReport, Skipped};
use crate::manifest::{self, CheckReport, CheckStatus, CreateReport};
use crate::work::Work;

const PRODUCT: Product = Product::HashWiz;

pub fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/hashwiz.png"))?;
    eframe::run_native(
        "HashWiz",
        eframe::NativeOptions {
            viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
                .with_icon(icon)
                .with_app_id("io.github.batchrouter.hashwiz")
                .with_title("HashWiz")
                .with_inner_size([1130.0, 750.0])
                .with_min_inner_size([570.0, 460.0]),
            ..Default::default()
        },
        Box::new(|creation| {
            wiz_ui::configure_product(&creation.egui_ctx, PRODUCT);
            Ok(Box::<App>::default())
        }),
    )?;
    Ok(())
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    Hash,
    Create,
    Verify,
    Duplicates,
}

impl Mode {
    const ALL: [Self; 4] = [Self::Hash, Self::Create, Self::Verify, Self::Duplicates];

    fn tab(self) -> (&'static str, Icon) {
        match self {
            Self::Hash => ("Hash", Icon::Scan),
            Self::Create => ("Create", Icon::Create),
            Self::Verify => ("Verify", Icon::Check),
            Self::Duplicates => ("Duplicates", Icon::List),
        }
    }

    fn task(self) -> (&'static str, &'static str, &'static str, Icon) {
        match self {
            Self::Hash => (
                "Calculate checksums",
                "Add files or folders to calculate a digest for each file.",
                "Calculate",
                Icon::Scan,
            ),
            Self::Create => (
                "Create a manifest",
                "Save a checksum baseline for one file or folder. Paths are relative to the selected folder or the file’s parent.",
                "Create manifest",
                Icon::Create,
            ),
            Self::Verify => (
                "Verify a manifest",
                "Check the listed files using the algorithm saved in the manifest.",
                "Verify files",
                Icon::Check,
            ),
            Self::Duplicates => (
                "Find duplicates",
                "Find byte-for-byte matches across the selected paths.",
                "Find duplicates",
                Icon::Scan,
            ),
        }
    }

    fn accepts_many(self) -> bool {
        matches!(self, Self::Hash | Self::Duplicates)
    }
}

struct Workspace {
    paths: Vec<PathBuf>,
    destination: Option<PathBuf>,
    root: Option<PathBuf>,
    algorithm: Algorithm,
    result: Option<Arc<Report>>,
    dirty: bool,
    selection: usize,
    notice: Option<Notice>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            paths: Vec::new(),
            destination: None,
            root: None,
            algorithm: Algorithm::Blake3,
            result: None,
            dirty: false,
            selection: 0,
            notice: None,
        }
    }
}

impl Workspace {
    fn add(&mut self, mode: Mode, paths: impl IntoIterator<Item = PathBuf>) {
        if mode.accepts_many() {
            for path in paths {
                if !self.paths.contains(&path) {
                    self.paths.push(path);
                    self.dirty = true;
                }
            }
        } else if let Some(path) = paths.into_iter().next() {
            self.dirty |= self.paths.as_slice() != std::slice::from_ref(&path);
            self.paths = vec![path];
        }
    }
}

#[derive(Default)]
struct App {
    mode: Mode,
    workspaces: [Workspace; 4],
    running: Option<Job>,
    settings: Option<SettingsState>,
    settings_error: Option<String>,
    close_after_job: bool,
}

struct Job {
    work: Arc<Work>,
    result: mpsc::Receiver<Outcome>,
}

enum Outcome {
    Completed(Report),
    Exported(PathBuf),
    Cancelled,
    Failed(String),
}

enum Notice {
    Info(String),
    Error(String),
}

enum Report {
    Hash(HashReport),
    Created(CreateReport),
    Verified(CheckReport, usize),
    Duplicates(DuplicateReport),
}

impl Report {
    fn export(&self, output: &Path, work: &Work) -> Result<()> {
        work.phase("Exporting report", None);
        match self {
            Self::Hash(report) => manifest::write_new_json(output, "report", report, work),
            Self::Created(report) => manifest::write_new_json(output, "report", report, work),
            Self::Verified(report, _) => manifest::write_new_json(output, "report", report, work),
            Self::Duplicates(report) => manifest::write_new_json(output, "report", report, work),
        }
    }

    fn summary(&self) -> (String, String) {
        match self {
            Self::Hash(report) => (
                count_label(report.files.len(), "file", "files"),
                format!("Calculated with {}", algorithm_name(report.algorithm)),
            ),
            Self::Created(report) => (
                "Manifest saved".into(),
                format!(
                    "{} · {}",
                    count_label(report.files_written, "file", "files"),
                    algorithm_name(report.algorithm)
                ),
            ),
            Self::Verified(report, issues) => (
                if report.ok {
                    "Verification passed".into()
                } else {
                    format!(
                        "Verification found {}",
                        count_label(*issues, "issue", "issues")
                    )
                },
                format!(
                    "{} checked · {}",
                    count_label(report.files.len(), "file", "files"),
                    algorithm_name(report.algorithm)
                ),
            ),
            Self::Duplicates(report) => (
                count_label(report.groups.len(), "duplicate group", "duplicate groups"),
                format!(
                    "{} scanned · {} logical reclaimable · {}",
                    count_label(report.files_scanned, "file", "files"),
                    size_label(report.reclaimable_bytes),
                    algorithm_name(report.algorithm)
                ),
            ),
        }
    }

    fn skipped(&self) -> &[Skipped] {
        match self {
            Self::Hash(report) => &report.skipped,
            Self::Duplicates(report) => &report.skipped,
            Self::Created(_) | Self::Verified(..) => &[],
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Hash(report) => report.files.len(),
            Self::Created(_) => 0,
            Self::Verified(report, _) => report.files.len(),
            Self::Duplicates(report) => report.groups.len(),
        }
    }

    fn row(&self, index: usize) -> (String, String) {
        match self {
            Self::Hash(report) => {
                let file = &report.files[index];
                (file.path.clone(), size_label(file.size))
            }
            Self::Verified(report, _) => {
                let file = &report.files[index];
                (file.path.clone(), file.status.to_string())
            }
            Self::Duplicates(report) => {
                let group = &report.groups[index];
                (
                    format!(
                        "{} · {}",
                        count_label(group.paths.len(), "file", "files"),
                        group.paths[0]
                    ),
                    size_label(group.reclaimable_bytes),
                )
            }
            Self::Created(_) => unreachable!("creation results do not contain rows"),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.running.is_some() && ctx.input(|input| input.viewport().close_requested()) {
            self.close_after_job = true;
            self.cancel();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.poll(&ctx);
        if self.settings.is_none() {
            self.shortcuts(&ctx);
            let dropped = ctx.input(|input| {
                input
                    .raw
                    .dropped_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect::<Vec<_>>()
            });
            if self.running.is_none() {
                let mode = self.mode;
                self.current_mut().add(mode, dropped);
            }
        }

        Header::new(PRODUCT).window().show_inside(ui, |bar| {
            bar.leading(|ui| {
                // Only icons where the names would reach the buttons on the right.
                let names = ui.available_width() >= 440.0;
                for mode in Mode::ALL {
                    let (label, icon) = mode.tab();
                    let tab = Button::tab(mode == self.mode, icon, label);
                    if ui
                        .add_enabled(
                            self.running.is_none(),
                            if names { tab } else { tab.icon_only() },
                        )
                        .clicked()
                    {
                        self.mode = mode;
                    }
                }
            });
            bar.trailing(|ui| {
                let button = Button::quiet(Icon::Settings, "Settings");
                let button = if ui.ctx().content_rect().width() < 810.0 {
                    button.icon_only()
                } else {
                    button
                };
                if ui.add(button).clicked() {
                    self.settings = Some(SettingsState::default());
                }
            });
        });

        let palette = wiz_ui::palette(&ctx);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(palette.bg).inner_margin(Margin::same(20)))
            .show_inside(ui, |ui| {
                if ui.available_width() < 810.0 {
                    egui::ScrollArea::vertical()
                        .id_salt("stacked")
                        .show(ui, |ui| {
                            self.show_inputs(ui);
                            ui.add_space(metrics::SECTION_GAP);
                            self.show_results(ui, 260.0);
                        });
                } else {
                    let height = ui.available_height();
                    let input_width = (ui.available_width() * 0.34).clamp(280.0, 350.0);
                    let result_width = ui.available_width() - input_width - metrics::SECTION_GAP;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = metrics::SECTION_GAP;
                        ui.allocate_ui_with_layout(
                            egui::vec2(input_width, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(input_width);
                                egui::ScrollArea::vertical()
                                    .id_salt("inputs")
                                    .show(ui, |ui| self.show_inputs(ui));
                            },
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(result_width, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(result_width);
                                egui::ScrollArea::vertical()
                                    .id_salt("result_panel")
                                    .show(ui, |ui| {
                                        self.show_results(ui, (height - 332.0).max(100.0))
                                    });
                            },
                        );
                    });
                }
            });
        self.show_settings(&ctx);
    }
}

impl App {
    fn current(&self) -> &Workspace {
        &self.workspaces[self.mode as usize]
    }

    fn current_mut(&mut self) -> &mut Workspace {
        &mut self.workspaces[self.mode as usize]
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (settings, cancel, folder, open, run) = ctx.input_mut(|input| {
            (
                input.consume_key(Modifiers::COMMAND, Key::Comma),
                input.consume_key(Modifiers::NONE, Key::Escape),
                input.consume_key(
                    Modifiers {
                        shift: true,
                        ..Modifiers::COMMAND
                    },
                    Key::O,
                ),
                input.consume_key(Modifiers::COMMAND, Key::O),
                input.consume_key(Modifiers::COMMAND, Key::Enter),
            )
        });
        if settings {
            self.settings = Some(SettingsState::default());
        } else if self.running.is_some() {
            if cancel {
                self.cancel();
            }
        } else if open {
            self.pick_files(ctx);
        } else if folder && self.mode != Mode::Verify {
            self.pick_folders(ctx);
        } else if run && self.ready() {
            self.start(ctx);
        }
    }

    fn ready(&self) -> bool {
        !self.current().paths.is_empty()
            && (self.mode != Mode::Create || self.current().destination.is_some())
    }

    fn spawn(
        &mut self,
        ctx: &egui::Context,
        action: impl FnOnce(&Work) -> Result<Outcome> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        let work = Arc::new(Work::tracked());
        let job_work = Arc::clone(&work);
        let ctx = ctx.clone();
        let result = std::thread::Builder::new()
            .name("hashwiz-job".into())
            .spawn(move || {
                let outcome = match action(&job_work) {
                    Ok(outcome) => outcome,
                    Err(_) if job_work.is_cancelled() => Outcome::Cancelled,
                    Err(error) => Outcome::Failed(format!("{error:#}")),
                };
                let _ = tx.send(outcome);
                ctx.request_repaint();
            });
        let state = self.current_mut();
        match result {
            Ok(_) => {
                state.notice = None;
                self.running = Some(Job { work, result: rx });
            }
            Err(error) => {
                state.notice = Some(Notice::Error(format!("Could not start worker: {error}")))
            }
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let state = self.current();
        let paths = state.paths.clone();
        let destination = state.destination.clone();
        let root = state.root.clone();
        let algorithm = state.algorithm;
        let mode = self.mode;
        self.current_mut().dirty = true;
        self.spawn(ctx, move |work| {
            let jobs = files::default_jobs();
            let report = match mode {
                Mode::Hash => Report::Hash(files::hash_paths(&paths, jobs, algorithm, work)?),
                Mode::Create => Report::Created(manifest::create(
                    &paths[0],
                    destination.as_deref().expect("ready to create"),
                    jobs,
                    algorithm,
                    work,
                )?),
                Mode::Verify => {
                    let report = manifest::check(&paths[0], root.as_deref(), jobs, None, work)?;
                    let issues = report
                        .files
                        .iter()
                        .filter(|file| file.status != CheckStatus::Ok)
                        .count();
                    Report::Verified(report, issues)
                }
                Mode::Duplicates => {
                    Report::Duplicates(duplicates::find(&paths, algorithm, jobs, work)?)
                }
            };
            Ok(Outcome::Completed(report))
        });
    }

    fn cancel(&self) {
        if let Some(job) = &self.running {
            job.work.cancel();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.running else {
            return;
        };
        let outcome = match job.result.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                Outcome::Failed("The background worker stopped unexpectedly.".into())
            }
        };
        self.running = None;
        let state = self.current_mut();
        match outcome {
            Outcome::Completed(report) => {
                state.result = Some(Arc::new(report));
                state.dirty = false;
                state.selection = 0;
            }
            Outcome::Exported(path) => {
                state.notice = Some(Notice::Info(format!("Report saved to {}", path.display())))
            }
            Outcome::Cancelled => {
                state.notice = Some(Notice::Info(
                    "Cancelled. Any previous results are still available.".into(),
                ))
            }
            Outcome::Failed(error) => state.notice = Some(Notice::Error(error)),
        }
        if self.close_after_job {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn pick_files(&mut self, ctx: &egui::Context) {
        let mode = self.mode;
        let dialog = rfd::FileDialog::new().set_title(if mode == Mode::Verify {
            "Choose checksum manifest"
        } else {
            "Choose files"
        });
        let paths = if mode.accepts_many() {
            dialog.pick_files().unwrap_or_default()
        } else {
            dialog.pick_file().into_iter().collect()
        };
        self.current_mut().add(mode, paths);
        ctx.request_repaint();
    }

    fn pick_folders(&mut self, ctx: &egui::Context) {
        let mode = self.mode;
        let dialog = rfd::FileDialog::new().set_title("Choose folders");
        let paths = if mode.accepts_many() {
            dialog.pick_folders().unwrap_or_default()
        } else {
            dialog.pick_folder().into_iter().collect()
        };
        self.current_mut().add(mode, paths);
        ctx.request_repaint();
    }

    fn pick_output(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save a new checksum manifest")
            .add_filter("JSON", &["json"])
            .set_file_name("checksums.json");
        if let Some(input) = self.current().paths.first()
            && let Some(base) = if input.is_dir() {
                Some(input.as_path())
            } else {
                input.parent()
            }
        {
            dialog = dialog.set_directory(base);
        }
        if let Some(path) = dialog.save_file() {
            let state = self.current_mut();
            state.destination = Some(json_extension(path));
            state.dirty = true;
        }
    }

    fn export(&mut self, ctx: &egui::Context, report: Arc<Report>) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export results to a new JSON file")
            .add_filter("JSON", &["json"])
            .set_file_name("hashwiz-report.json")
            .save_file()
        {
            let path = json_extension(path);
            self.spawn(ctx, move |work| {
                report.export(&path, work)?;
                Ok(Outcome::Exported(path))
            });
        }
    }
}

fn json_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("json");
    }
    path
}

fn algorithm_name(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Blake3 => "BLAKE3",
        Algorithm::Sha256 => "SHA-256",
    }
}

fn count_label(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

fn size_label(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {unit}")
    }
}

mod view;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn run(app: &mut App, ctx: &egui::Context) -> Outcome {
        assert!(app.ready());
        app.start(ctx);
        let job = app.running.take().unwrap();
        job.result.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    /// The header's buttons stay apart at every width.
    #[test]
    fn header_buttons_stay_apart() {
        let ctx = egui::Context::default();
        wiz_ui::configure_product_local(&ctx, PRODUCT);
        let mut app = App::default();
        let mut frame = eframe::Frame::_new_kittest();
        for width in (570..=1300).step_by(5) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width as f32, 540.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| eframe::App::ui(&mut app, ui, &mut frame));
            let buttons: Vec<egui::Rect> = ctx.viewport(|viewport| {
                let layers = viewport.prev_pass.widgets.layers();
                layers
                    .flat_map(|(_, widgets)| widgets)
                    .filter(|widget| {
                        widget.sense.senses_click()
                            && !widget.sense.senses_drag()
                            // The edges that resize the window are lower than any button.
                            && widget.rect.height() > 20.0
                            && widget.rect.bottom() < wiz_ui::header::HEIGHT
                    })
                    .map(|widget| widget.rect)
                    .collect()
            });
            assert!(buttons.len() >= 8, "{width}: {buttons:?}");
            for (index, a) in buttons.iter().enumerate() {
                for b in &buttons[index + 1..] {
                    let apart = !a.expand(0.9).intersects(b.expand(0.9));
                    assert!(apart, "{width}: {a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn desktop_operations_use_real_paths_and_engine_reports() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("backup");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("a.txt"), b"abc").unwrap();
        fs::write(data.join("b.txt"), b"abc").unwrap();
        let path = temp.path().join("checksums.json");
        let ctx = egui::Context::default();
        let mut app = App::default();

        app.current_mut().paths = vec![data.clone()];
        app.current_mut().algorithm = Algorithm::Sha256;
        let Outcome::Completed(Report::Hash(report)) = run(&mut app, &ctx) else {
            panic!("desktop hash returned no file report");
        };
        assert_eq!(report.files.len(), 2);
        assert!(report.algorithm == Algorithm::Sha256);

        app.mode = Mode::Create;
        app.current_mut().paths = vec![data.clone()];
        app.current_mut().destination = Some(path.clone());
        assert!(matches!(
            run(&mut app, &ctx),
            Outcome::Completed(Report::Created(_))
        ));
        assert!(path.exists());

        fs::write(data.join("b.txt"), b"abd").unwrap();
        app.mode = Mode::Verify;
        app.current_mut().paths = vec![path];
        app.current_mut().root = Some(data.clone());
        let Outcome::Completed(Report::Verified(report, issues)) = run(&mut app, &ctx) else {
            panic!("desktop verification returned no report");
        };
        assert_eq!(issues, 1);
        assert!(report.files[1].status == CheckStatus::DigestMismatch);

        fs::write(data.join("b.txt"), b"abc").unwrap();
        app.mode = Mode::Duplicates;
        app.current_mut().paths = vec![data.clone()];
        let Outcome::Completed(Report::Duplicates(report)) = run(&mut app, &ctx) else {
            panic!("desktop duplicate operation returned no report");
        };
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].paths.len(), 2);
        let exported = temp.path().join("duplicates.json");
        Report::Duplicates(report)
            .export(&exported, &Work::default())
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&fs::read(exported).unwrap()).unwrap();
        assert_eq!(json["reclaimable_bytes"], 3);
        assert!(data.join("a.txt").is_file() && data.join("b.txt").is_file());
    }
}
