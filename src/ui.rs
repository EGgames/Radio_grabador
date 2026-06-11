use crate::recorder::{AudioMsg, AudioRecorder};
use eframe::egui::{self, Color32, CornerRadius, Vec2};
use notify_rust::Notification;
use std::path::PathBuf;
use std::time::SystemTime;

pub struct AppState {
    pub selected_idx: usize,
    pub output_dir: PathBuf,
    pub status: String,
    pub is_recording: bool,
    pub level: f32,
    pub devices: Vec<String>,
    pub recordings: Vec<PathBuf>,
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate: u32,
    pub target_bitrate: u32,
    pub recording_start: Option<SystemTime>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            selected_idx: 0,
            output_dir: PathBuf::from("."),
            status: "Ready".into(),
            is_recording: false,
            level: 0.0,
            devices: Vec::new(),
            recordings: Vec::new(),
            sample_rate: 0,
            channels: 0,
            bitrate: 0,
            target_bitrate: 192,
            recording_start: None,
        }
    }

    pub fn sync(&mut self, recorder: &AudioRecorder) {
        let st = recorder.state().lock().unwrap();
        self.is_recording = st.is_recording;
        self.status = st.status.clone();
        self.level = st.level;
        self.devices = st.devices.clone();
        self.selected_idx = st.selected_device;
        self.output_dir = st.output_dir.clone();
        self.recordings = st.recordings.clone();
        self.sample_rate = st.sample_rate;
        self.channels = st.channels;
        self.bitrate = st.bitrate;
        self.target_bitrate = st.target_bitrate;
        self.recording_start = st.recording_start;
    }
}

pub struct RadioApp {
    recorder: AudioRecorder,
    state: AppState,
    msg_rx: crossbeam_channel::Receiver<AudioMsg>,
}

impl RadioApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, recorder: AudioRecorder) -> Self {
        let msg_rx = recorder.msg_rx().clone();
        let mut app = Self {
            state: AppState::new(),
            recorder,
            msg_rx,
        };
        app.recorder.refresh_devices();
        app.recorder.scan_recordings();
        app.sync_state();
        app
    }

    fn sync_state(&mut self) {
        self.state.sync(&self.recorder);
    }

    fn notify(&self, title: &str, msg: &str) {
        let _ = Notification::new()
            .summary(title)
            .body(msg)
            .appname("Radio Grabador")
            .timeout(5000)
            .show();
    }
}

impl eframe::App for RadioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Process pending messages
        while let Ok(msg) = self.msg_rx.try_recv() {
            match msg {
                AudioMsg::Error(e) => {
                    self.state.status = format!("⚠ {e}");
                    self.state.is_recording = false;
                    self.state.level = 0.0;
                    self.state.recording_start = None;
                    self.state.sample_rate = 0;
                    self.state.channels = 0;
                    self.state.bitrate = 0;
                    self.notify("Radio Grabador - Error", &e);
                }
                AudioMsg::Warning(w) => {
                    self.state.status = format!("⚠ {w}");
                    self.notify("Radio Grabador", &w);
                }
                AudioMsg::Done(path) => {
                    self.state.status = "Ready".into();
                    self.state.is_recording = false;
                    self.state.level = 0.0;
                    self.state.recording_start = None;
                    self.state.sample_rate = 0;
                    self.state.channels = 0;
                    self.state.bitrate = 0;
                    self.recorder.scan_recordings();
                    self.sync_state();
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        self.notify("Radio Grabador", &format!("Saved: {name}"));
                    }
                }
                AudioMsg::Level(lvl) => {
                    self.state.level = lvl;
                }
            }
        }

        self.sync_state();

        egui::CentralPanel::default().show(ctx, |ui| {
            self.ui(ui);
        });

        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

// ── UI layout ──

impl RadioApp {
    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Radio Grabador");
        ui.separator();
        ui.add_space(8.0);

        // ── Device row ──
        ui.horizontal(|ui| {
            ui.label("Device:");
            egui::ComboBox::from_id_salt("device")
                .width(350.0)
                .selected_text(
                    self.state
                        .devices
                        .get(self.state.selected_idx)
                        .map(|s| s.as_str())
                        .unwrap_or("(none)"),
                )
                .show_ui(ui, |ui| {
                    for (i, name) in self.state.devices.iter().enumerate() {
                        if ui
                            .selectable_label(i == self.state.selected_idx, name)
                            .clicked()
                        {
                            self.state.selected_idx = i;
                            self.recorder.state().lock().unwrap().selected_device = i;
                        }
                    }
                });
            if ui.button("↻").clicked() {
                self.recorder.refresh_devices();
                self.sync_state();
            }
        });

        ui.add_space(8.0);

        // ── Output folder ──
        ui.horizontal(|ui| {
            ui.label("Output:");
            let dir_display = self.state.output_dir.to_string_lossy().to_string();
            ui.add_sized(
                Vec2::new(350.0, 20.0),
                egui::Label::new(
                    egui::RichText::new(&dir_display)
                        .size(11.0)
                        .color(Color32::GRAY),
                ),
            );
            // Native folder picker via rfd
            if ui.button("📂").on_hover_text("Browse…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_directory(&self.state.output_dir)
                    .pick_folder()
                {
                    self.recorder.set_output_dir(path);
                    self.sync_state();
                }
            }
        });

        ui.add_space(8.0);

        // ── Bitrate selector (disabled while recording) ──
        ui.horizontal(|ui| {
            ui.label("Bitrate:");
            const BITRATES: &[u32] = &[96, 128, 192, 320];
            ui.add_enabled_ui(!self.state.is_recording, |ui| {
                egui::ComboBox::from_id_salt("bitrate")
                    .width(100.0)
                    .selected_text(format!("{} kbps", self.state.target_bitrate))
                    .show_ui(ui, |ui| {
                        for &br in BITRATES {
                            if ui
                                .selectable_label(self.state.target_bitrate == br, format!("{br} kbps"))
                                .clicked()
                            {
                                self.recorder.set_bitrate(br);
                                self.state.target_bitrate = br;
                            }
                        }
                    });
            });
            if self.state.is_recording {
                ui.label(
                    egui::RichText::new("(stop to change)")
                        .size(10.0)
                        .color(Color32::DARK_GRAY),
                );
            }
        });

        ui.add_space(12.0);

        // ── Record button + status ──
        ui.horizontal(|ui| {
            let btn_text = if self.state.is_recording {
                "■ Stop"
            } else {
                "● Record"
            };
            let btn = egui::Button::new(egui::RichText::new(btn_text).size(14.0).strong())
                .min_size(Vec2::new(110.0, 32.0));

            if ui.add(btn).clicked() {
                if self.state.is_recording {
                    self.recorder.stop_recording();
                } else {
                    self.recorder.state().lock().unwrap().selected_device =
                        self.state.selected_idx;
                    self.recorder.start_recording();
                }
            }

            ui.add_space(8.0);

            let color = if self.state.status.contains('⚠') || self.state.status.contains("Error") {
                Color32::RED
            } else if self.state.is_recording {
                Color32::GREEN
            } else {
                Color32::GRAY
            };
            ui.colored_label(color, &self.state.status);
        });

        ui.add_space(6.0);

        // ── Level meter ──
        let level = self.state.level.min(100.0) / 100.0;
        let meter_color = if level > 0.8 {
            Color32::RED
        } else if level > 0.5 {
            Color32::YELLOW
        } else {
            Color32::GREEN
        };

        ui.horizontal(|ui| {
            ui.label("Level:");
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(200.0, 18.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(3), Color32::from_gray(40));
            if level > 0.0 {
                let fill_w = rect.width() * level;
                let fill_rect =
                    egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
                ui.painter()
                    .rect_filled(fill_rect, CornerRadius::same(3), meter_color);
            }
        });

        // ── Stats: sample rate, bitrate, elapsed time ──
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let sr = if self.state.sample_rate > 0 {
                format!("{} Hz", self.state.sample_rate)
            } else {
                "-".into()
            };
            let br = if self.state.bitrate > 0 {
                format!("{} kbps", self.state.bitrate)
            } else {
                "-".into()
            };
            let ch = if self.state.channels > 0 {
                if self.state.channels == 1 { "Mono" } else { "Stereo" }
            } else {
                "-"
            };
            let elapsed = self.state.recording_start.map_or("-".into(), |start| {
                SystemTime::now()
                    .duration_since(start)
                    .ok()
                    .map(|d| {
                        let s = d.as_secs();
                        format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
                    })
                    .unwrap_or_else(|| "-".into())
            });

            ui.label(
                egui::RichText::new(format!("{sr}  |  {ch}  |  {br}  |  ⏱ {elapsed}"))
                    .size(11.0)
                    .color(Color32::LIGHT_GRAY),
            );
        });

        ui.add_space(12.0);

        // ── Recordings list ──
        ui.separator();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.strong("Recordings:");
            if ui.button("🔄").clicked() {
                self.recorder.scan_recordings();
                self.sync_state();
            }
        });
        ui.add_space(4.0);

        let avail = ui.available_height();
        let list_height = (avail - 36.0).max(80.0);
        egui::ScrollArea::vertical()
            .max_height(list_height)
            .show(ui, |ui| {
                if self.state.recordings.is_empty() {
                    ui.label(
                        egui::RichText::new("(no recordings)")
                            .color(Color32::GRAY)
                            .italics(),
                    );
                } else {
                    let mut to_play: Option<PathBuf> = None;
                    let mut to_delete: Option<usize> = None;

                    for (i, path) in self.state.recordings.iter().enumerate() {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("?");
                        let size = fs_size(path);

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{name}  ({size})")).size(11.0),
                            );
                            if ui.button("▶").clicked() {
                                to_play = Some(path.clone());
                            }
                            if ui.button("✕").clicked() {
                                to_delete = Some(i);
                            }
                        });
                    }

                    if let Some(path) = to_play {
                        open_file(&path);
                    }
                    if let Some(idx) = to_delete {
                        if let Some(path) = self.state.recordings.get(idx) {
                            let _ = std::fs::remove_file(path);
                            self.recorder.scan_recordings();
                            self.sync_state();
                        }
                    }
                }
            });

        // ── Bottom bar ──
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Open Folder").clicked() {
                let dir = &self.state.output_dir;
                std::fs::create_dir_all(dir).ok();
                open_file(dir);
            }
        });
    }
}

fn fs_size(path: &std::path::Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) => {
            let len = m.len();
            if len < 1024 {
                format!("{len} B")
            } else if len < 1024 * 1024 {
                format!("{} KB", len / 1024)
            } else {
                format!("{:.1} MB", len as f64 / (1024.0 * 1024.0))
            }
        }
        Err(_) => "?".into(),
    }
}

fn open_file(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/c", "start", "", &path.to_string_lossy()])
            .spawn();
    }
}
