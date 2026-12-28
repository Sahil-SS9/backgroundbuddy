//! Test helper, never shipped: a box that, like a browser or a chat app, is none of Windows'
//! own text boxes. Text only gets in by a real paste or real keys. Whatever stands in it is
//! written to a file, so a test can read what truly arrived; every key goes to <file>.keys.
//!
//! Usage: paste_box.exe <file>
use eframe::egui;

struct PasteBox {
    text: String,
    file: String,
}

impl eframe::App for PasteBox {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let keys: String = ui.input(|i| {
            let told = i.events.iter().filter_map(|e| match e {
                egui::Event::Paste(text) => Some(format!("paste {} letters\n", text.len())),
                egui::Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } => Some(format!("{key:?} down={pressed} {modifiers:?}\n")),
                _ => None,
            });
            told.collect()
        });
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(format!("{}.keys", self.file));
        if let Ok(mut log) = log {
            let _ = std::io::Write::write_all(&mut log, keys.as_bytes());
        }
        let edit = egui::TextEdit::multiline(&mut self.text).desired_rows(24);
        let shown = ui.add_sized(ui.available_size(), edit);
        shown.request_focus();
        if shown.changed() {
            let _ = std::fs::write(&self.file, &self.text);
        }
    }
}

fn main() -> eframe::Result {
    let file = std::env::args().nth(1).unwrap_or("box.txt".into());
    eframe::run_native(
        "one paste box",
        eframe::NativeOptions::default(),
        Box::new(|_| {
            Ok(Box::new(PasteBox {
                text: String::new(),
                file,
            }))
        }),
    )
}
