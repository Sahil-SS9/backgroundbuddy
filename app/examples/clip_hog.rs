//! Test helper, never shipped: behaves like a clipboard history or sync tool. Whenever the
//! clipboard changes it opens it and holds on for a while, so that nobody else can read it.
//!
//! Usage: clip_hog.exe <milliseconds>
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use std::time::Duration;
    use windows::Win32::System::DataExchange::*;
    let hold = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(150);
    let mut seen = unsafe { GetClipboardSequenceNumber() };
    println!("holding the clipboard for {hold} ms after every change");
    loop {
        let now = unsafe { GetClipboardSequenceNumber() };
        if now != seen && unsafe { OpenClipboard(None) }.is_ok() {
            std::thread::sleep(Duration::from_millis(hold));
            let _ = unsafe { CloseClipboard() };
            seen = unsafe { GetClipboardSequenceNumber() };
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
