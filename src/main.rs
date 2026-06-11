mod recorder;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let recorder = crate::recorder::AudioRecorder::new();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([650.0, 520.0])
            .with_min_inner_size([450.0, 350.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Radio Grabador",
        options,
        Box::new(|cc| Ok(Box::new(crate::ui::RadioApp::new(cc, recorder)))),
    )
}
