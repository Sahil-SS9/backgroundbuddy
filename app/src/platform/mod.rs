//! The operating-system parts of the desktop: active window, selected text, typing,
//! screenshots and window focus. One module per platform with the same functions.

use crate::backend::Screen;

// Wayland tells no program what stands in another one, so only Windows can use all of it.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod paste;

#[cfg(windows)]
mod body;
#[cfg(windows)]
mod desk;
#[cfg(windows)]
pub mod insert;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use body::{Real, let_go};
#[cfg(windows)]
pub use desk::{perform, settle_in};
#[cfg(windows)]
pub use insert::type_text;
#[cfg(windows)]
pub use watch::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

/// Whether the keyboard listener last saw Ctrl, Alt, Shift or Super held.
pub static MODIFIERS_SEEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// When a key or a mouse button last went down or up. Its noise is no click of the fingers.
static TOUCHED: std::sync::Mutex<Vec<std::time::Instant>> = std::sync::Mutex::new(Vec::new());

pub fn touched(at: std::time::Instant) {
    let mut last = TOUCHED.lock().unwrap();
    if last.len() >= 32 {
        last.remove(0);
    }
    last.push(at);
}

/// Was something pressed just when this sharp sound came? The sound takes a moment to get here.
pub fn was_a_key(sound: std::time::Instant) -> bool {
    let (before, after) = (180, 60);
    TOUCHED.lock().unwrap().iter().any(|t| {
        let since = sound.saturating_duration_since(*t).as_millis();
        let ahead = t.saturating_duration_since(sound).as_millis();
        since < before && ahead < after
    })
}

/// Did a key or a mouse button move this short a time ago?
pub fn touched_within(time: std::time::Duration) -> bool {
    let last = TOUCHED.lock().unwrap().last().copied();
    last.is_some_and(|t| t.elapsed() < time)
}

/// Waits until the talk key's Ctrl and Alt are let go. Text that arrives before that would
/// be taken for shortcuts: Ctrl+V becomes Ctrl+Alt+V. False if they are still held.
pub fn wait_for_free_keys(most: std::time::Duration) -> bool {
    free_within(most, modifiers_down)
}

fn free_within(most: std::time::Duration, held: impl Fn() -> bool) -> bool {
    let until = std::time::Instant::now() + most;
    while held() {
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    true
}

/// Tells the person something while there is no window to say it in.
pub fn tell(text: &str) {
    let text = text.to_string();
    std::thread::spawn(move || tell_and_wait(&text));
}

/// A picture this wide is still read without a mistake, down to 12 point text, and is answered in
/// two thirds of the time that a full screen takes (measured on 27 December 2026).
const WIDE: u32 = 1440;

pub fn small_enough(screen: Screen) -> Screen {
    if screen.width <= WIDE {
        return screen;
    }
    let (width, height) = (WIDE, (screen.height * WIDE / screen.width).max(1));
    let Some(image) = image::RgbaImage::from_raw(screen.width, screen.height, screen.rgba) else {
        return Screen {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        };
    };
    let way = image::imageops::FilterType::Triangle;
    Screen {
        width,
        height,
        rgba: image::imageops::resize(&image, width, height, way).into_raw(),
    }
}

/// Encodes RGBA pixels as PNG (used for sending a marked region to Hermes).
pub fn encode_png(screen: &Screen) -> Result<Vec<u8>, String> {
    let image = image::RgbaImage::from_raw(screen.width, screen.height, screen.rgba.clone())
        .ok_or_else(|| "bad image size".to_string())?;
    let mut bytes = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}

/// A rectangle in screen pixels: left, top, right, bottom (right and bottom exclusive).
pub type Rect = [f32; 4];

/// Crops a region out of a screen picture. A region may be given in any order;
/// it is clamped to the picture. An empty or missing region means the whole picture.
pub fn crop(screen: &Screen, region: Option<Rect>) -> Result<Screen, String> {
    let (w, h) = (screen.width as f32, screen.height as f32);
    let (x0, y0, x1, y1) = match region {
        Some([a, b, c, d]) => {
            let r = [
                a.min(c).clamp(0.0, w),
                b.min(d).clamp(0.0, h),
                a.max(c).clamp(0.0, w),
                b.max(d).clamp(0.0, h),
            ];
            // a stray click (no real drag) is treated as no region
            if (r[2] - r[0]) < 4.0 || (r[3] - r[1]) < 4.0 {
                (0.0, 0.0, w, h)
            } else {
                (
                    r[0].round(),
                    r[1].round(),
                    r[2].round().min(w),
                    r[3].round().min(h),
                )
            }
        }
        None => (0.0, 0.0, w, h),
    };
    let (x0, y0, x1, y1) = (x0 as u32, y0 as u32, x1.min(w) as u32, y1.min(h) as u32);
    let (cw, ch) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
    if cw == 0 || ch == 0 {
        return Err("the marked area is empty".into());
    }
    let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
    for row in y0..y1 {
        let start = ((row * screen.width + x0) * 4) as usize;
        let end = start + (cw * 4) as usize;
        rgba.extend_from_slice(&screen.rgba[start..end]);
    }
    Ok(Screen {
        width: cw,
        height: ch,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: u32, h: u32) -> Screen {
        // each pixel is (x, y, 0, 255) so tests can tell where a pixel came from
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[x as u8, y as u8, 0, 255]);
            }
        }
        Screen {
            width: w,
            height: h,
            rgba,
        }
    }

    #[test]
    fn typing_waits_until_the_talk_keys_are_let_go() {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        let let_go = Duration::from_millis(60);
        assert!(free_within(Duration::from_secs(2), || start.elapsed() < let_go));
        assert!(start.elapsed() >= let_go);
        assert!(!free_within(Duration::from_millis(30), || true));
        assert!(free_within(Duration::ZERO, || false));
    }

    #[test]
    fn crop_takes_the_right_pixels() {
        let screen = picture(20, 20);
        let out = crop(&screen, Some([2.0, 3.0, 8.0, 9.0])).unwrap();
        assert_eq!((out.width, out.height), (6, 6));
        assert_eq!(&out.rgba[0..4], &[2, 3, 0, 255]); // top-left of the crop
        let last = out.rgba.len() - 4;
        assert_eq!(&out.rgba[last..], &[7, 8, 0, 255]); // bottom-right of the crop
    }

    #[test]
    fn region_may_be_dragged_backwards() {
        let screen = picture(20, 20);
        let out = crop(&screen, Some([8.0, 9.0, 2.0, 3.0])).unwrap();
        assert_eq!((out.width, out.height), (6, 6));
        assert_eq!(&out.rgba[0..4], &[2, 3, 0, 255]);
    }

    #[test]
    fn region_is_clamped_to_the_screen() {
        let screen = picture(20, 20);
        let out = crop(&screen, Some([16.0, 16.0, 50.0, 50.0])).unwrap();
        assert_eq!((out.width, out.height), (4, 4));
    }

    #[test]
    fn a_click_without_a_drag_means_the_whole_screen() {
        let screen = picture(10, 10);
        let out = crop(&screen, Some([4.0, 4.0, 5.0, 5.0])).unwrap();
        assert_eq!((out.width, out.height), (10, 10));
    }

    #[test]
    fn no_region_means_the_whole_screen() {
        let screen = picture(10, 10);
        assert_eq!(crop(&screen, None).unwrap(), screen);
    }

    #[test]
    fn a_large_screen_is_sent_smaller_and_a_marked_part_as_it_is() {
        let screen = |width: u32, height: u32| Screen {
            width,
            height,
            rgba: vec![200; (width * height * 4) as usize],
        };
        let small = small_enough(screen(1920, 1200));
        assert_eq!((small.width, small.height), (1440, 900));
        assert_eq!(small.rgba.len(), 1440 * 900 * 4);
        assert!(small.rgba.iter().all(|b| *b == 200));
        assert_eq!(small_enough(screen(700, 300)).width, 700);
    }

    #[test]
    fn png_round_trip_keeps_the_pixels() {
        let screen = picture(4, 3);
        let png = encode_png(&screen).unwrap();
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8();
        assert_eq!((decoded.width(), decoded.height()), (4, 3));
        assert_eq!(decoded.into_raw(), screen.rgba);
    }
}
