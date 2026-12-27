use super::*;

impl App {
    pub(super) fn show_inputs(&mut self, ui: &mut Ui) {
        let mode = self.mode;
        let (heading, description, action, icon) = mode.task();
        let working = self.running.is_some();
        let ctx = ui.ctx().clone();
        card(ui, None, |ui| {
            ui.label(fonts::heading(ui.ctx(), heading).size(25.0));
            ui.label(description);
            ui.add_space(metrics::GAP);
            ui.add_enabled_ui(!working, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let file_label = match mode {
                        Mode::Verify => "Choose manifest",
                        _ if mode.accepts_many() => "Add files",
                        _ => "Choose file",
                    };
                    if ui.add(Button::secondary(Icon::File, file_label)).clicked() {
                        self.pick_files(&ctx);
                    }
                    if mode != Mode::Verify
                        && ui
                            .add(Button::secondary(
                                Icon::Folder,
                                if mode.accepts_many() {
                                    "Add folders"
                                } else {
                                    "Choose folder"
                                },
                            ))
                            .clicked()
                    {
                        self.pick_folders(&ctx);
                    }
                });
                let state = self.current_mut();
                if state.paths.is_empty() {
                    let hint = if mode == Mode::Verify {
                        "Drop a manifest here."
                    } else {
                        "Drop files or folders here."
                    };
                    ui.label(egui::RichText::new(hint).color(wiz_ui::palette(ui.ctx()).muted));
                } else {
                    ui.label(fonts::weight(
                        ui.ctx(),
                        count_label(state.paths.len(), "selected path", "selected paths"),
                        fonts::LABEL,
                    ));
                    let remove = path_rows(ui, &state.paths);
                    if let Some(index) = remove {
                        state.paths.remove(index);
                        state.dirty = true;
                    }
                }
                ui.add_space(metrics::GAP);
                ui.separator();
                ui.add_space(metrics::GAP);
                if mode == Mode::Verify {
                    ui.label(fonts::weight(ui.ctx(), "Verification folder", fonts::LABEL));
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(Button::secondary(Icon::Folder, "Choose root"))
                            .clicked()
                            && let Some(path) = rfd::FileDialog::new()
                                .set_title("Choose verification root")
                                .pick_folder()
                        {
                            state.root = Some(path);
                            state.dirty = true;
                        }
                        if state.root.is_some()
                            && ui.add(Button::quiet(Icon::Close, "Use default")).clicked()
                        {
                            state.root = None;
                            state.dirty = true;
                        }
                    });
                    if let Some(root) = &state.root {
                        ui.label(root.display().to_string());
                    } else {
                        ui.label("Uses the manifest’s folder by default.");
                    }
                } else {
                    ui.label(fonts::weight(ui.ctx(), "Algorithm", fonts::LABEL));
                    ui.horizontal_wrapped(|ui| {
                        for algorithm in [Algorithm::Blake3, Algorithm::Sha256] {
                            state.dirty |= wiz_ui::radio_value(
                                ui,
                                &mut state.algorithm,
                                algorithm,
                                algorithm_name(algorithm),
                            )
                            .changed();
                        }
                    });
                }
                if mode == Mode::Create {
                    ui.add_space(metrics::GAP);
                    if ui
                        .add(Button::secondary(Icon::Document, "Choose save location"))
                        .clicked()
                    {
                        self.pick_output();
                    }
                    let state = self.current();
                    if let Some(destination) = &state.destination {
                        ui.label(destination.display().to_string());
                    } else {
                        ui.label("Choose a new JSON file.");
                    }
                }
            });
            ui.add_space(metrics::SECTION_GAP);
            if working {
                if ui
                    .add_enabled(
                        !self
                            .running
                            .as_ref()
                            .is_some_and(|job| job.work.is_cancelled()),
                        Button::secondary(Icon::Stop, "Cancel"),
                    )
                    .clicked()
                {
                    self.cancel();
                }
            } else if ui
                .add_enabled(self.ready(), Button::primary(icon, action))
                .on_hover_text(
                    egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter)
                        .format(&egui::ModifierNames::NAMES, cfg!(target_os = "macos")),
                )
                .clicked()
            {
                self.start(&ctx);
            }
        });
    }

    pub(super) fn show_results(&mut self, ui: &mut Ui, result_height: f32) {
        let mode = self.mode;
        let ctx = ui.ctx().clone();
        let report = self.current().result.clone();
        let busy = self.running.is_some();
        card(ui, None, |ui| {
            ui.horizontal_wrapped(|ui| {
                let heading = if report.is_some() && self.current().dirty {
                    "Previous results"
                } else {
                    "Results"
                };
                ui.label(fonts::heading(ui.ctx(), heading).size(21.0));
                if let Some(report) = &report
                    && ui
                        .add_enabled(!busy, Button::secondary(Icon::Extract, "Export JSON"))
                        .clicked()
                {
                    self.export(&ctx, Arc::clone(report));
                }
            });
            ui.add_space(metrics::GAP);
            if let Some(job) = &self.running {
                show_progress(ui, &job.work);
                ui.add_space(metrics::GAP);
            }
            if let Some(notice) = &self.current().notice {
                show_notice(ui, notice);
                ui.add_space(metrics::GAP);
            }
            let Some(report) = &report else {
                if !busy {
                    // A box of its own, or the empty page sinks to the foot of the card.
                    ui.allocate_ui(egui::vec2(ui.available_width(), 200.0), |ui| {
                        let _ = Empty::new(
                            mode.tab().1,
                            "No results yet",
                            "They appear here after the operation finishes.",
                        )
                        .show(ui);
                    });
                }
                return;
            };
            let (summary, detail) = report.summary();
            let label = fonts::weight(ui.ctx(), summary, fonts::LABEL).size(17.0);
            let skipped = report.skipped();
            let warning = !skipped.is_empty()
                || matches!(report.as_ref(), Report::Verified(report, _) if !report.ok);
            ui.label(if warning {
                label.color(ui.visuals().warn_fg_color)
            } else {
                label
            });
            ui.label(egui::RichText::new(detail).color(wiz_ui::palette(ui.ctx()).muted));
            if !skipped.is_empty() {
                show_skipped(ui, skipped);
            }
            if let Report::Created(report) = report.as_ref() {
                ui.add_space(metrics::GAP);
                ui.label(&report.manifest);
                return;
            }
            if report.len() == 0 {
                ui.add_space(metrics::GAP);
                ui.label(match mode {
                    Mode::Hash => "No regular files were found in the selected paths.",
                    Mode::Duplicates => "No exact matches were found.",
                    Mode::Create | Mode::Verify => unreachable!(),
                });
                return;
            }
            ui.add_space(metrics::GAP);
            let state = self.current_mut();
            egui::ScrollArea::vertical()
                .id_salt((mode as usize, "result_rows"))
                .max_height(result_height)
                .auto_shrink([false, true])
                .show_rows(ui, wiz_ui::CONTROL_HEIGHT, report.len(), |ui, rows| {
                    for index in rows {
                        let (name, value) = report.row(index);
                        if selectable_row(ui, state.selection == index, &name, &value) {
                            state.selection = index;
                        }
                    }
                });
            ui.add_space(metrics::GAP);
            ui.separator();
            ui.add_space(metrics::GAP);
            show_detail(ui, report, state.selection);
        });
    }

    pub(super) fn show_settings(&mut self, ctx: &egui::Context) {
        const PAGES: [SettingsPage<'static>; 2] = [
            SettingsPage {
                id: "appearance",
                title: "Appearance",
                keywords: &["palette", "theme", "colour", "color"],
            },
            SettingsPage {
                id: "keyboard",
                title: "Keyboard",
                keywords: &["hotkey", "shortcut", "open", "cancel", "run"],
            },
        ];
        let Some(mut navigation) = self.settings.take() else {
            return;
        };
        let close = SettingsWindow::new().show(ctx, |ui| {
            settings_view(ui, &mut navigation, &PAGES, |ui, page| {
                if page == "appearance" {
                    palette_card(ui, PRODUCT);
                } else {
                    let command = if cfg!(target_os = "macos") {
                        "Command"
                    } else {
                        "Ctrl"
                    };
                    settings_card(ui, "Shortcuts", None, |ui| {
                        ui.label(format!("{command}+O  Choose files or a manifest"));
                        ui.label(format!("{command}+Shift+O  Choose folders"));
                        ui.label(format!("{command}+Enter  Run the current operation"));
                        ui.label("Escape  Cancel a running operation");
                        ui.label(format!("{command}+,  Open settings"));
                    });
                }
            });
        });
        if !close {
            self.settings = Some(navigation);
        }
    }
}

fn path_rows(ui: &mut Ui, paths: &[PathBuf]) -> Option<usize> {
    let mut remove = None;
    egui::ScrollArea::vertical()
        .id_salt("input_paths")
        .max_height(122.0)
        .auto_shrink([false, true])
        .show_rows(ui, wiz_ui::CONTROL_HEIGHT, paths.len(), |ui, rows| {
            for index in rows {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let path = paths[index].display().to_string();
                        let action = format!("Remove {path}");
                        if ui.add(Button::icon(Icon::Close, &action)).clicked() {
                            remove = Some(index);
                        }
                        ui.add(egui::Label::new(&path).truncate())
                            .on_hover_text(&path);
                    },
                );
            }
        });
    remove
}

fn selectable_row(ui: &mut Ui, selected: bool, path: &str, value: &str) -> bool {
    let palette = wiz_ui::palette(ui.ctx());
    let value_width = ui.available_width().min(112.0);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - value_width - ui.spacing().item_spacing.x).max(0.0);
        let row = egui::Button::selectable(selected, path)
            .truncate()
            // The empty text at the right keeps the path at the left.
            .right_text("")
            .min_size(egui::vec2(width, wiz_ui::CONTROL_HEIGHT));
        let clicked = ui
            .add_sized([width, wiz_ui::CONTROL_HEIGHT], row)
            .on_hover_text(path)
            .clicked();
        ui.add_sized(
            [value_width, wiz_ui::CONTROL_HEIGHT],
            egui::Label::new(egui::RichText::new(value).color(palette.muted)).truncate(),
        );
        clicked
    })
    .inner
}

fn show_progress(ui: &mut Ui, work: &Work) {
    let (phase, total, finished, bytes) = work.snapshot();
    let phase = if work.is_cancelled() {
        "Cancelling…"
    } else if phase.is_empty() {
        "Starting…"
    } else {
        phase
    };
    ui.label(fonts::weight(ui.ctx(), phase, fonts::LABEL));
    match total.filter(|total| *total > 0) {
        Some(total) => {
            let progress = (finished as f32 / total as f32).min(1.0);
            ui.add(egui::ProgressBar::new(progress).text(format!("{finished} of {total}")));
        }
        None => {
            wiz_ui::activity_bar(ui);
            if finished > 0 {
                ui.label(format!("{} found", count_label(finished, "file", "files")));
            }
        }
    }
    if bytes > 0 {
        ui.label(format!("{} read", size(bytes)));
    }
}

fn show_notice(ui: &mut Ui, notice: &Notice) {
    let _ = match notice {
        Notice::Info(message) => wiz_ui::Notice::info(message).show(ui),
        Notice::Error(message) => {
            wiz_ui::Notice::error(&format!("Operation failed\n{message}")).show(ui)
        }
    };
}

fn show_skipped(ui: &mut Ui, skipped: &[Skipped]) {
    ui.add_space(metrics::GAP);
    let _ = wiz_ui::Notice::warning(&format!(
        "Results are incomplete. {} could not be read.",
        count_label(skipped.len(), "file or folder", "files or folders")
    ))
    .show(ui);
    egui::ScrollArea::vertical()
        .id_salt("skipped")
        .max_height(100.0)
        .show_rows(ui, 22.0, skipped.len(), |ui, rows| {
            for index in rows {
                let line = format!("{}: {}", skipped[index].path, skipped[index].reason);
                ui.add_sized(
                    [ui.available_width(), 22.0],
                    egui::Label::new(&line).truncate(),
                )
                .on_hover_text(&line);
            }
        });
}

fn show_digest(ui: &mut Ui, digest: &str) {
    ui.label(
        egui::RichText::new(digest)
            .monospace()
            .color(wiz_ui::palette(ui.ctx()).accent),
    );
    if ui
        .add(Button::secondary(Icon::Copy, "Copy digest"))
        .clicked()
    {
        ui.ctx().copy_text(digest.to_owned());
    }
}

fn show_detail(ui: &mut Ui, report: &Report, selection: usize) {
    match report {
        Report::Hash(report) => {
            let file = &report.files[selection];
            ui.label(&file.path);
            ui.label(format!("{} bytes", file.size));
            show_digest(ui, &file.digest);
        }
        Report::Verified(report, _) => {
            let file = &report.files[selection];
            ui.label(&file.path);
            ui.label(format!("Status · {}", file.status));
            if let Some(detail) = &file.detail {
                ui.label(detail);
            }
        }
        Report::Duplicates(report) => {
            let group = &report.groups[selection];
            ui.label(format!(
                "{} bytes each · {} logical reclaimable",
                group.size,
                size(group.reclaimable_bytes)
            ));
            show_digest(ui, &group.digest);
            egui::ScrollArea::vertical()
                .id_salt(("duplicate_members", selection))
                .max_height(100.0)
                .show_rows(ui, 22.0, group.paths.len(), |ui, rows| {
                    for index in rows {
                        ui.add_sized(
                            [ui.available_width(), 22.0],
                            egui::Label::new(&group.paths[index]).truncate(),
                        )
                        .on_hover_text(&group.paths[index]);
                    }
                });
        }
        Report::Created(_) => {}
    }
}
