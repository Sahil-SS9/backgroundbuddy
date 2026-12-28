//! The windows. Each is one page of `ui/dist/app.html`, drawn by the web view the system has:
//!
//! - main: the ordinary window with Home, Activity, Sessions and Settings
//! - glass: a see-through strip at the top of the screen with the floating glass in it
//! - mark: a see-through sheet over the whole screen, to mark a part of it
//!
//! A fourth page, sense, is never seen. It looks at sharp sounds and at the camera, and exists
//! only while he has switched that on. It lies in the folder `senses` next to the program.
//!
//! Glass and mark never take the focus: the person is writing in another app. Clicks go
//! through the glass to whatever is behind it, except where there is something to press.

use crate::backend::SessionRequest;
use crate::config::{Change, Theme};
use crate::flow::Event;
use crate::shortcuts::{Book, Op, Sense, Trigger};
use crate::ui::{Fix, Shared, Stage};
use crate::{audio, logging, senses};
use serde::Deserialize;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event as Happened, WindowEvent};
use tao::event_loop::{
    ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget,
};
use tao::window::{Icon, Window, WindowBuilder};
use wry::{WebContext, WebView, WebViewBuilder, http};

const PAGE: &str = include_str!("../ui/dist/app.html");
#[cfg(windows)]
const HOME: &str = "http://bb.localhost/";
#[cfg(not(windows))]
const HOME: &str = "bb://localhost/";

/// The floating glass needs this much room, in points: the widest card and the light around it.
const GLASS: (f64, f64) = (1100.0, 680.0);
const MAIN: (f64, f64) = (1000.0, 700.0);
/// Time for the glass to move out of the picture before its window is hidden.
const LEAVE: Duration = Duration::from_millis(450);
const FRAME: Duration = Duration::from_millis(33);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Main,
    Glass,
    Mark,
    Sense,
}

/// Only Windows has the icon next to the clock, which sends the last two.
#[cfg_attr(not(windows), allow(dead_code))]
enum Note {
    Changed,
    Said(Which, String),
    Open,
    Quit,
    /// A sharp sound for the hidden page.
    Sound(audio::Sharp),
    /// He is in a call, or not any more.
    Call(bool),
}

/// What a page may ask for. Anything else is not understood and does nothing.
#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Say {
    /// The page is there. `offset`: minutes that the local time is behind UTC.
    Ready {
        offset: i64,
    },
    Card {
        yes: bool,
        id: String,
    },
    Dismiss,
    Stop,
    Fix {
        run: Fix,
    },
    Copy {
        id: u64,
    },
    Change {
        change: Change,
    },
    Mic {
        on: bool,
    },
    Taking {
        on: bool,
    },
    Sessions,
    Session {
        name: String,
    },
    /// A shortcut is removed, or tried out.
    Forget {
        id: Trigger,
    },
    Try {
        id: Trigger,
    },
    /// Something that shortcuts need is switched on or off.
    Sense {
        sense: Sense,
        on: bool,
    },
    Pause {
        on: bool,
    },
    Start {
        name: String,
        folder: String,
        first: String,
    },
    /// How large the glass is now, in points. It hangs in the middle, at the top.
    Island {
        top: f64,
        width: f64,
        height: f64,
    },
    /// The mouse button went down on the glass.
    Press,
    /// The marked part of the screen, as shares of its width and height.
    Region {
        part: Option<[f32; 4]>,
    },
    Drag,
    Hide,
    Minimise,
    Quit,
    /// From the hidden page: it is ready, it does not work, or what a sound is like.
    Hearing,
    Senseless {
        why: String,
    },
    Heard {
        id: u64,
        scores: Vec<f32>,
    },
    Autostart {
        on: bool,
    },
    /// The hidden page saw one.
    Gesture {
        kind: Trigger,
    },
    /// It looks at pictures now: with what, how long one takes, and how large they are.
    Seeing {
        with: String,
        ms: u32,
        wide: u32,
        high: u32,
    },
    /// It looks for gestures now, this long after it was asked to.
    Watching {
        ms: u32,
        with: String,
    },
    /// The camera does not work, and why.
    Blind {
        why: String,
    },
    /// He wants to show his click or clap.
    Teach {
        kind: Trigger,
    },
}

impl Say {
    /// The hidden page only reports. It can never say yes to a card or change anything, and the
    /// others cannot pretend to have seen something.
    fn is_for(&self, which: Which) -> bool {
        let reports = match self {
            Self::Ready { .. } => return true,
            Self::Gesture { kind } if kind.sense() != Some(Sense::Camera) => return false,
            Self::Gesture { .. }
            | Self::Hearing
            | Self::Senseless { .. }
            | Self::Heard { .. }
            | Self::Seeing { .. }
            | Self::Watching { .. }
            | Self::Blind { .. } => true,
            _ => false,
        };
        reports == (which == Which::Sense)
    }
}

/// What the camera has to look for. Nothing: it stays off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Eyes {
    swipes: bool,
    waves: bool,
    face: bool,
}

impl Eyes {
    fn from(book: &Book) -> Self {
        let mut eyes = Self::default();
        if book.listens(Sense::Camera) {
            for shortcut in &book.shortcuts {
                match shortcut.when {
                    Trigger::Nod | Trigger::ShakeHead => eyes.face = true,
                    Trigger::Wave => eyes.waves = true,
                    ref when if when.sense() == Some(Sense::Camera) => eyes.swipes = true,
                    _ => {}
                }
            }
        }
        eyes
    }
}

/// Is the camera wanted? While it is, somebody checks whether he is in a call.
static CAMERA: AtomicBool = AtomicBool::new(false);
/// After a key or a mouse button a hand comes from there; that is no swipe.
const AFTER_A_KEY: Duration = Duration::from_millis(1200);

struct Screen {
    window: Window,
    view: WebView,
    ready: bool,
    shown: bool,
    /// What the page was told last, so that it is not told the same again.
    told: String,
}

impl Screen {
    fn tell(&mut self, state: String) {
        if self.ready && self.told != state {
            let _ = self.view.evaluate_script(&format!("bb.show({state})"));
            self.told = state;
        }
    }
}

struct Screens {
    main: Screen,
    glass: Screen,
    mark: Screen,
    sense: Option<Screen>,
    /// What the hidden page was told to look for.
    eyes: Eyes,
    /// He is in a call, so the camera is let go.
    call: bool,
    /// The camera did not work. It is tried again when he switches it on again, or after a call.
    blind: bool,
    /// The hidden page could not be opened; it is not tried again and again.
    senseless: bool,
    /// Sharp sounds that the hidden page is looking at, and when they came.
    sounds: Vec<(u64, Instant)>,
    island: Option<Island>,
    press: Option<Press>,
    /// Is the glass really see-through here? Looked at once, when it is shown the first time.
    look: Look,
    #[cfg(windows)]
    _tray: Option<tray_icon::TrayIcon>,
}

/// A computer that cannot show see-through windows would put a black box on the screen. Then
/// the window is cut to the glass itself, and the sheet for marking becomes evenly dim.
#[derive(Clone, Debug, PartialEq)]
enum Look {
    Unknown,
    /// What was on the screen before, and when to compare.
    Waiting(native::Rows, Instant, u8),
    Clear,
    Boxed,
}
const LOOK_AFTER: Duration = Duration::from_millis(650);

/// Two lines of pixels across the glass's window: one through the capsule, one below it.
/// `None` when this says nothing, for example on a black desktop.
fn judge(before: &native::Rows, after: &native::Rows) -> Option<(bool, bool)> {
    let dark = |p: &[u8; 4], limit: u8| p[..3].iter().all(|c| *c <= limit);
    let (mut told, mut boxed) = (0, 0);
    let edge = before.below.len() / 10;
    for (i, (b, a)) in before.below.iter().zip(&after.below).enumerate() {
        let outside = i < edge || i + edge >= before.below.len();
        if outside && !dark(b, 30) {
            told += 1;
            boxed += usize::from(dark(a, 6));
        }
    }
    let (middle, near) = (before.through.len() / 2, before.through.len() / 12);
    let part = middle.saturating_sub(near)..middle + near;
    let drawn = before.through.get(part.clone()) != after.through.get(part);
    (told >= 20).then_some((boxed * 10 > told * 8, drawn))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Island {
    top: f64,
    width: f64,
    height: f64,
}

/// The glass was clicked, so it has the focus now.
#[derive(Clone, Copy, Debug)]
struct Press {
    number: u32,
    /// When the mouse went away from the glass, or the glass from the mouse.
    left: Option<Instant>,
}

/// What of a floating window can be clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Clicks {
    /// Nothing: every click goes to what is behind.
    Through,
    /// x, y, width and height in pixels, from the window's corner.
    Within([i32; 4]),
    All,
}

/// Where the glass is inside its window, in pixels, with a little room for the moving edge.
fn within(island: Island, window_width: f64, scale: f64) -> [i32; 4] {
    let pad = 6.0;
    let left = (window_width - island.width) / 2.0 - pad;
    [
        (left * scale).floor() as i32,
        ((island.top - pad) * scale).floor() as i32,
        ((island.width + 2.0 * pad) * scale).ceil() as i32,
        ((island.height + 2.0 * pad) * scale).ceil() as i32,
    ]
}

/// The screen everything is shown on: its corner, its size in pixels, and its scale.
fn place(target: &EventLoopWindowTarget<Note>) -> (PhysicalPosition<i32>, PhysicalSize<u32>, f64) {
    let monitor = target
        .primary_monitor()
        .or_else(|| target.available_monitors().next());
    monitor.map_or(
        (
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(1280, 720),
            1.0,
        ),
        |m| (m.position(), m.size(), m.scale_factor()),
    )
}

/// A small orb with a line of light, drawn here so that no picture file is needed.
fn orb(size: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let half = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (
                (x as f32 + 0.5 - half) / half,
                (y as f32 + 0.5 - half) / half,
            );
            let far = (dx * dx + dy * dy).sqrt();
            let cover = ((0.97 - far) * half).clamp(0.0, 1.0);
            let wave = 0.16 * (dx * 3.4).sin();
            let glow = (-(dy - wave).powi(2) * 26.0).exp() * (1.0 - far.min(1.0).powi(3));
            let rim = (far.powi(6) * 0.5).min(0.5);
            let mix = |dark: f32, warm: f32| {
                ((dark + (warm - dark) * (glow * 1.25).min(1.0) + rim * 60.0).min(255.0)) as u8
            };
            out.extend_from_slice(&[
                mix(24.0, 255.0),
                mix(27.0, 176.0),
                mix(37.0, 132.0),
                (cover * 255.0) as u8,
            ]);
        }
    }
    out
}

fn page_of(which: Which, theme: Theme) -> String {
    let theme = if theme == Theme::Dark {
        "dark"
    } else {
        "light"
    };
    let surface = format!("{which:?}").to_lowercase();
    if which == Which::Sense {
        return format!("{HOME}senses/index.html");
    }
    format!("{HOME}?surface={surface}&theme={theme}")
}

/// The pages come out of the program. Only what the hidden page needs is read from its folder,
/// and nothing else can be asked for.
fn hand_out(path: &str) -> http::Response<Cow<'static, [u8]>> {
    let (kind, body) = match path.strip_prefix("/senses/") {
        None => (
            "text/html; charset=utf-8",
            Some(Cow::Borrowed(PAGE.as_bytes())),
        ),
        Some(name) => {
            let plain = name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._".contains(c))
                && !name.starts_with('.');
            let kind = match name.rsplit('.').next() {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            let file = crate::config::data_dir().join("senses").join(name);
            let read = plain.then(|| std::fs::read(file).ok()).flatten();
            (kind, read.map(Cow::Owned))
        }
    };
    let there = body.is_some();
    http::Response::builder()
        .status(if there { 200 } else { 404 })
        .header("Content-Type", kind)
        .body(body.unwrap_or_default())
        .unwrap_or_default()
}

fn open(
    which: Which,
    window: Window,
    context: &mut WebContext,
    proxy: &EventLoopProxy<Note>,
    theme: Theme,
) -> Result<Screen, String> {
    let said = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_transparent(which != Which::Main)
        .with_focused(which == Which::Main)
        .with_accept_first_mouse(true)
        .with_hotkeys_zoom(false)
        .with_devtools(false)
        // only this program's own page is ever shown here
        .with_navigation_handler(|to| to.starts_with(HOME) || to == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |message| {
            let _ = said.send_event(Note::Said(which, message.into_body()));
        })
        .with_url(page_of(which, theme));
    // On Linux the address belongs to the context that all three windows share.
    let builder = if cfg!(target_os = "linux") && which != Which::Main {
        builder
    } else {
        builder.with_custom_protocol("bb".into(), |_, asked| hand_out(asked.uri().path()))
    };
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder
            .with_browser_accelerator_keys(false)
            .with_default_context_menus(false)
            // wry's own choices, and one more: a glass that was hidden must not start asleep
            .with_additional_browser_args(browser_args())
            // the hidden page has to stay awake
            .with_background_throttling(wry::BackgroundThrottlingPolicy::Disabled)
    };
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let inside = window.default_vbox().ok_or("no room for a page")?;
        builder.build_gtk(inside)
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window);
    let view = view.map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if which == Which::Sense {
        allow_the_camera(&view).map_err(|e| format!("the camera cannot be allowed: {e}"))?;
    }
    Ok(Screen {
        view,
        window,
        ready: false,
        shown: which == Which::Main,
        told: String::new(),
    })
}

impl Screens {
    fn open(
        target: &EventLoop<Note>,
        proxy: &EventLoopProxy<Note>,
        theme: Theme,
        context: &mut WebContext,
    ) -> Result<Self, String> {
        let (corner, size, scale) = place(target);
        let points = size.to_logical::<f64>(scale);
        let icon = || Icon::from_rgba(orb(64), 64, 64).ok();

        let (w, h) = (
            MAIN.0.min(points.width - 32.0),
            MAIN.1.min(points.height - 72.0),
        );
        let builder = WindowBuilder::new()
            .with_title("BackgroundBuddy")
            .with_window_icon(icon())
            .with_decorations(false)
            .with_resizable(false)
            .with_background_color(if theme == Theme::Dark {
                (12, 14, 21, 255)
            } else {
                (213, 218, 228, 255)
            })
            .with_inner_size(LogicalSize::new(w, h))
            .with_position(PhysicalPosition::new(
                corner.x + ((points.width - w) / 2.0 * scale) as i32,
                corner.y + ((points.height - 48.0 - h) / 2.0 * scale) as i32,
            ));
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_undecorated_shadow(true)
        };
        // started together with Windows, it only waits next to the clock
        let hidden = std::env::args().any(|a| a == "--hidden");
        let main = builder
            .with_visible(!hidden)
            .build(target)
            .map_err(|e| e.to_string())?;
        native::round(&main);

        let floating = |title: &str| -> Result<Window, String> {
            let builder = WindowBuilder::new()
                .with_title(title)
                .with_window_icon(icon())
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top(true)
                .with_focused(false)
                .with_focusable(false)
                .with_visible(false)
                .with_inner_size(LogicalSize::new(200.0, 100.0));
            #[cfg(windows)]
            let builder = {
                use tao::platform::windows::WindowBuilderExtWindows;
                builder
                    .with_skip_taskbar(true)
                    .with_undecorated_shadow(false)
            };
            #[cfg(target_os = "linux")]
            let builder = {
                use tao::platform::unix::WindowBuilderExtUnix;
                builder.with_skip_taskbar(true)
            };
            let window = builder.build(target).map_err(|e| e.to_string())?;
            native::never_focus(&window);
            Ok(window)
        };
        let mark = floating("BackgroundBuddy mark")?;
        let glass = floating("BackgroundBuddy glass")?;
        Ok(Self {
            main: open(Which::Main, main, context, proxy, theme)?,
            mark: open(Which::Mark, mark, context, proxy, theme)?,
            glass: open(Which::Glass, glass, context, proxy, theme)?,
            sense: None,
            eyes: Eyes::default(),
            call: false,
            blind: false,
            senseless: false,
            sounds: Vec::new(),
            island: None,
            press: None,
            look: Look::Unknown,
            #[cfg(windows)]
            _tray: tray(proxy),
        })
    }

    fn get(&mut self, which: Which) -> &mut Screen {
        match which {
            Which::Main => &mut self.main,
            Which::Glass => &mut self.glass,
            Which::Mark => &mut self.mark,
            Which::Sense => self.sense.as_mut().unwrap_or(&mut self.mark),
        }
    }

    /// Opens the hidden page when it is wanted, and closes it when it is not.
    fn feel(
        &mut self,
        wanted: bool,
        target: &EventLoopWindowTarget<Note>,
        proxy: &EventLoopProxy<Note>,
        context: &mut WebContext,
        tx: &Sender<Event>,
    ) {
        if !wanted {
            self.senseless = false;
            if self.sense.take().is_some() {
                logging::note("the page for sounds and gestures is closed");
                let _ = tx.send(Event::Hearing(false));
            }
            return;
        }
        if self.sense.is_some() || self.senseless {
            return;
        }
        let window = WindowBuilder::new()
            .with_title("BackgroundBuddy sense")
            .with_visible(false)
            .with_focused(false)
            .with_decorations(false)
            .with_inner_size(LogicalSize::new(64.0, 64.0))
            .build(target)
            .map_err(|e| e.to_string());
        let there = crate::config::data_dir().join("senses/index.html").exists();
        let opened = if there {
            window.and_then(|w| open(Which::Sense, w, context, proxy, Theme::Dark))
        } else {
            Err("the folder senses is missing".into())
        };
        match opened {
            Ok(screen) => self.sense = Some(screen),
            Err(why) => {
                self.senseless = true;
                let _ = tx.send(Event::Senseless(why));
            }
        }
    }

    /// Tells the hidden page what to look for, when that has changed.
    fn watch(&mut self, wanted: Eyes) {
        if wanted == Eyes::default() {
            self.blind = false;
        }
        CAMERA.store(wanted != Eyes::default(), Ordering::Relaxed);
        let eyes = if self.call || self.blind {
            Eyes::default()
        } else {
            wanted
        };
        let Some(sense) = self.sense.as_ref().filter(|s| s.ready) else {
            self.eyes = Eyes::default();
            return;
        };
        if eyes == self.eyes {
            return;
        }
        self.eyes = eyes;
        let Eyes {
            swipes,
            waves,
            face,
        } = eyes;
        logging::note(&format!(
            "camera: {}",
            if eyes == Eyes::default() { "off" } else { "on" }
        ));
        let _ = sense
            .view
            .evaluate_script(&format!("sense.see({swipes},{waves},{face})"));
    }

    /// Hands a sharp sound to the hidden page.
    fn hear(&mut self, sharp: audio::Sharp) {
        use base64::Engine;
        let Some(sense) = self.sense.as_ref().filter(|s| s.ready) else {
            return;
        };
        let sound = senses::for_the_model(sharp.sound, sharp.rate);
        let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        let id = self.sounds.last().map_or(1, |(id, _)| id + 1);
        self.sounds.push((id, sharp.at));
        if self.sounds.len() > 20 {
            self.sounds.remove(0);
        }
        let _ = sense
            .view
            .evaluate_script(&format!("sense.sound({id},'{text}')"));
    }

    fn float(&mut self, which: Which, at: (PhysicalPosition<i32>, PhysicalSize<u32>), on: bool) {
        let screen = self.get(which);
        if screen.shown == on {
            return;
        }
        screen.shown = on;
        if on {
            native::show(&screen.window, at.0, at.1);
        } else {
            native::hide(&screen.window);
        }
        native::clicks(
            &screen.window,
            if which == Which::Mark {
                Clicks::All
            } else {
                Clicks::Through
            },
        );
    }

    /// `strip` is where the glass's window is. Before it is shown, and once more after.
    fn look(&mut self, strip: (PhysicalPosition<i32>, PhysicalSize<u32>), scale: f64) {
        match &self.look {
            Look::Unknown if !self.glass.shown && self.glass.ready => {
                if let Some(rows) = native::rows(strip.0, strip.1, scale) {
                    self.look = Look::Waiting(rows, Instant::now() + LOOK_AFTER, 0);
                }
            }
            Look::Waiting(..) if !self.glass.shown => self.look = Look::Unknown,
            Look::Waiting(before, at, tries) if Instant::now() >= *at => {
                let after = native::rows(strip.0, strip.1, scale);
                self.look = match after.and_then(|after| judge(before, &after)) {
                    // a slow computer may need longer for the first picture
                    Some((_, false)) if *tries < 6 => {
                        Look::Waiting(before.clone(), Instant::now() + LOOK_AFTER, tries + 1)
                    }
                    Some((boxed, drawn)) => {
                        logging::note(&format!(
                            "the glass is {}, {}",
                            if drawn { "drawn" } else { "NOT drawn" },
                            if boxed {
                                "in a black box: cutting the window to it"
                            } else {
                                "see-through"
                            }
                        ));
                        if boxed { Look::Boxed } else { Look::Clear }
                    }
                    None => Look::Unknown,
                };
            }
            _ => {}
        }
    }

    fn show_main(&mut self) {
        self.main.shown = true;
        native::to_front(&self.main.window);
    }
}

#[cfg(windows)]
fn tray(proxy: &EventLoopProxy<Note>) -> Option<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let show = MenuItem::new("Open BackgroundBuddy", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append(&show).ok()?;
    menu.append(&quit).ok()?;
    let (chosen, quit_id) = (proxy.clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = chosen.send_event(if e.id == quit_id {
            Note::Quit
        } else {
            Note::Open
        });
    }));
    let clicked = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            let _ = clicked.send_event(Note::Open);
        }
    }));
    TrayIconBuilder::new()
        .with_tooltip("BackgroundBuddy")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(tray_icon::Icon::from_rgba(orb(32), 32, 32).ok()?)
        .build()
        .map_err(|e| logging::note(&format!("no icon next to the clock: {e}")))
        .ok()
}

/// All pages have to give the same ones.
#[cfg(windows)]
fn browser_args() -> String {
    let mut args = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,\
                    CalculateNativeWinOcclusion"
        .to_string();
    // Rehearsal: a film instead of the webcam.
    if let Ok(film) = std::env::var("BB_FILM")
        && !film.contains([' ', '"'])
    {
        args += " --use-fake-device-for-media-stream --use-file-for-fake-video-capture=";
        args += &film;
    }
    args
}

/// Nobody sees the hidden page, so nobody could answer when Windows asks whether it may use the
/// camera. He has switched it on in the app, so that is a yes; to everything else it is a no.
#[cfg(windows)]
fn allow_the_camera(view: &WebView) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY,
    };
    use wry::WebViewExtWindows;
    let answer = webview2_com::PermissionRequestedEventHandler::create(Box::new(|_, asked| {
        let Some(asked) = asked else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe {
            asked.PermissionKind(&mut kind)?;
            let yes = kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA && CAMERA.load(Ordering::Relaxed);
            asked.SetState(if yes {
                COREWEBVIEW2_PERMISSION_STATE_ALLOW
            } else {
                COREWEBVIEW2_PERMISSION_STATE_DENY
            })
        }
    }));
    let mut token = 0;
    unsafe { view.webview().add_PermissionRequested(&answer, &mut token) }
        .map_err(|e| e.to_string())
}

/// While the camera is wanted: looks every three seconds whether somebody else listens, which is
/// how a call looks from outside. Then the camera is let go.
fn watch_for_calls(proxy: EventLoopProxy<Note>) {
    std::thread::spawn(move || {
        let mut call = false;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let now = CAMERA.load(Ordering::Relaxed) && crate::platform::somebody_else_listens();
            if now != call {
                call = now;
                if proxy.send_event(Note::Call(call)).is_err() {
                    return;
                }
            }
        }
    });
}

/// Sorts out what is no click of the fingers before anything looks at it: the noise of a key or
/// a mouse button, and everything while somebody is in a call.
fn sharp_sounds(proxy: EventLoopProxy<Note>) -> Sender<audio::Sharp> {
    let (tx, rx) = std::sync::mpsc::channel::<audio::Sharp>();
    std::thread::spawn(move || {
        for sharp in rx {
            if crate::platform::was_a_key(sharp.at) || crate::platform::somebody_else_listens() {
                continue;
            }
            if proxy.send_event(Note::Sound(sharp)).is_err() {
                return;
            }
        }
    });
    tx
}

/// Opens the windows and stays until the program ends. Without a web view there is nothing to
/// see, but the talk keys go on working.
pub fn run(shared: Shared, tx: Sender<Event>, data: PathBuf) -> ! {
    let event_loop = EventLoopBuilder::<Note>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let theme = shared.read().settings.appearance.theme;
    let mut context = WebContext::new(Some(data));
    let started = Instant::now();
    let opened = if std::env::var_os("BB_NO_SCREENS").is_some() {
        Err("switched off".to_string())
    } else {
        Screens::open(&event_loop, &proxy, theme, &mut context)
    };
    let mut screens = match opened {
        Ok(screens) => Some(screens),
        Err(e) => {
            logging::note(&format!("no windows: {e}"));
            crate::platform::tell(
                "BackgroundBuddy cannot show its windows because Microsoft Edge WebView2 is \
                 missing. The talk keys still work.\n\nTo get the windows, install the \
                 WebView2 Runtime from Microsoft and start BackgroundBuddy again.",
            );
            None
        }
    };
    #[cfg(windows)]
    {
        let again = proxy.clone();
        crate::platform::when_started_again(move || {
            let _ = again.send_event(Note::Open);
        });
    }
    let changed = proxy.clone();
    shared.on_change(move || {
        let _ = changed.send_event(Note::Changed);
    });
    watch_for_calls(proxy.clone());
    let mut watches = false;
    let mut leaving: Option<Instant> = None;
    let mut said_goodbye = false;

    event_loop.run(move |happened, target, flow| {
        match happened {
            Happened::UserEvent(Note::Call(on)) => {
                if let Some(s) = &mut screens {
                    logging::note(if on {
                        "somebody else uses the microphone: the camera rests"
                    } else {
                        "nobody else uses the microphone any more"
                    });
                    s.call = on;
                    s.blind = false;
                }
            }
            Happened::UserEvent(Note::Sound(sharp)) => {
                if let Some(s) = &mut screens {
                    s.hear(sharp);
                }
            }
            Happened::UserEvent(Note::Quit) => {
                let _ = tx.send(Event::Quit);
                *flow = ControlFlow::Exit;
                return;
            }
            Happened::UserEvent(Note::Open) => {
                if let Some(s) = &mut screens {
                    s.show_main();
                }
            }
            Happened::UserEvent(Note::Said(which, text)) => {
                let Some(s) = &mut screens else { return };
                let say = match serde_json::from_str::<Say>(&text) {
                    Ok(say) => say,
                    Err(e) => {
                        // never the text itself: it may hold what somebody typed
                        return logging::note(&format!("{which:?}: not understood ({e})"));
                    }
                };
                if !say.is_for(which) {
                    return logging::note(&format!("{which:?}: this is not for it to say"));
                }
                match say {
                    Say::Ready { offset } => {
                        let ms = started.elapsed().as_millis();
                        logging::note(&format!("window {which:?} ready after {ms} ms"));
                        let screen = s.get(which);
                        screen.ready = true;
                        screen.told.clear();
                        if which == Which::Main {
                            let _ = tx.send(Event::LocalTime(offset));
                        }
                        if which == Which::Sense {
                            let model = shared.read();
                            if model.book.listens(Sense::Sounds) || model.lesson {
                                let _ = screen.view.evaluate_script("sense.hear()");
                            }
                        }
                    }
                    Say::Gesture { kind } => {
                        if crate::platform::touched_within(AFTER_A_KEY) {
                            logging::note("saw a gesture right after a key: not counted");
                        } else {
                            logging::note(&format!("saw: {kind:?}"));
                            let _ = tx.send(Event::Trigger(kind));
                        }
                    }
                    Say::Seeing {
                        with,
                        ms,
                        wide,
                        high,
                    } => logging::note(&format!(
                        "camera: {wide} by {high}, {ms} ms for one picture with {with}"
                    )),
                    Say::Watching { ms, with } => {
                        logging::note(&format!("camera: ready after {ms} ms, with {with}"));
                        let _ = tx.send(Event::Watching);
                    }
                    Say::Blind { why } => {
                        s.blind = true;
                        s.eyes = Eyes::default();
                        let _ = tx.send(Event::Blind(why));
                    }
                    Say::Heard { id, scores } => {
                        if let Some((_, at)) = s.sounds.iter().find(|(i, _)| *i == id) {
                            let _ = tx.send(Event::Heard { scores, at: *at });
                        }
                    }
                    Say::Drag => {
                        let _ = s.main.window.drag_window();
                    }
                    Say::Minimise => native::minimise(&s.main.window),
                    Say::Hide if cfg!(windows) => {
                        s.main.shown = false;
                        native::hide(&s.main.window);
                        if !said_goodbye {
                            said_goodbye = true;
                            let _ = tx.send(Event::Hidden);
                        }
                    }
                    Say::Hide | Say::Quit => {
                        let _ = tx.send(Event::Quit);
                        *flow = ControlFlow::Exit;
                        return;
                    }
                    Say::Island { top, width, height } => {
                        s.island = Some(Island { top, width, height });
                    }
                    Say::Press => {
                        let number = s.press.map_or(0, |p| p.number) + 1;
                        s.press = Some(Press { number, left: None });
                    }
                    Say::Region { part } => shared.edit(|m| {
                        if let Some(o) = &mut m.overlay {
                            let (w, h) = (o.width as f32, o.height as f32);
                            o.selection = part.map(|p| [p[0] * w, p[1] * h, p[2] * w, p[3] * h]);
                        }
                    }),
                    Say::Fix { run: Fix::Settings } => {
                        let _ = tx.send(Event::Fix(Fix::Settings));
                        s.show_main();
                        let _ = s.main.view.evaluate_script("bb.open('settings')");
                    }
                    other => {
                        if let Some(event) = event_of(other) {
                            let _ = tx.send(event);
                        }
                    }
                }
            }
            Happened::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Some(s) = &mut screens
                    && s.main.window.id() == window_id
                {
                    if cfg!(windows) {
                        s.main.shown = false;
                        native::hide(&s.main.window);
                    } else {
                        let _ = tx.send(Event::Quit);
                        *flow = ControlFlow::Exit;
                        return;
                    }
                }
            }
            _ => {}
        }

        let model = shared.read();
        if model.quit {
            *flow = ControlFlow::Exit;
            return;
        }
        *flow = ControlFlow::Wait;
        let Some(s) = &mut screens else { return };
        let (corner, size, scale) = place(target);

        // the glass comes at once and leaves when it has moved out of the picture
        let busy = model.stage != Stage::Idle || model.awake;
        if busy {
            leaving = None;
        } else if s.glass.shown && leaving.is_none() {
            leaving = Some(Instant::now() + LEAVE);
        }
        let points = size.to_logical::<f64>(scale);
        let (gw, gh) = (GLASS.0.min(points.width), GLASS.1.min(points.height));
        let strip = (
            PhysicalPosition::new(
                corner.x + ((points.width - gw) / 2.0 * scale) as i32,
                corner.y,
            ),
            LogicalSize::new(gw, gh).to_physical::<u32>(scale),
        );
        let marking = model.stage == Stage::Marking;
        if busy {
            s.look(strip, scale);
            if marking != s.mark.shown {
                s.float(Which::Mark, (corner, size), marking);
                // the glass belongs above the sheet
                s.float(Which::Glass, strip, false);
            }
            s.float(Which::Glass, strip, true);
        } else {
            s.float(Which::Mark, (corner, size), false);
            if leaving.is_some_and(|t| Instant::now() >= t) {
                leaving = None;
                s.island = None;
                s.float(Which::Glass, strip, false);
            }
        }

        let sounds = model.book.listens(Sense::Sounds) || model.lesson;
        audio::stay_ready(model.settings.dictation.ready);
        let eyes = Eyes::from(&model.book);
        s.feel(
            sounds || eyes != Eyes::default(),
            target,
            &proxy,
            &mut context,
            &tx,
        );
        s.watch(eyes);
        if sounds != watches {
            watches = sounds;
            audio::watch_for_sharp_sounds(sounds.then(|| sharp_sounds(proxy.clone())));
            if let Some(sense) = s.sense.as_ref().filter(|x| x.ready && sounds) {
                let _ = sense.view.evaluate_script("sense.hear()");
            }
        }

        let short = model.page(false).to_string();
        s.main.tell(model.page(true).to_string());
        s.glass.tell(short.clone());
        s.mark.tell(short);

        let clicks = match s.island {
            Some(island) if model.stage.clickable() => Clicks::Within(within(island, gw, scale)),
            _ => Clicks::Through,
        };
        let mut inside = false;
        if s.glass.shown {
            inside = !native::clicks(&s.glass.window, clicks) && clicks != Clicks::Through;
            if s.look == Look::Boxed {
                native::cut(
                    &s.glass.window,
                    s.island.map(|i| within(i, gw, scale)),
                    scale,
                );
                native::evenly_dim(&s.mark.window);
            }
        }
        if let Some(press) = s.press.as_mut().filter(|p| p.left.is_none())
            && !inside
        {
            press.left = Some(Instant::now());
        }
        let owing = native::give_back(s.press);

        let hears = model.stage.hears();
        if hears || model.testing_mic {
            let level = format!("bb.level({:.3})", audio::loudness());
            let to = if hears { &s.glass } else { &s.main };
            if to.ready {
                let _ = to.view.evaluate_script(&level);
            }
        }
        // the cursor has to be watched only while there is something to press
        let watching = native::WATCHES_CURSOR && clicks != Clicks::Through;
        if hears || model.testing_mic || watching || owing {
            *flow = ControlFlow::WaitUntil(Instant::now() + FRAME);
        } else if let Some(at) = leaving {
            *flow = ControlFlow::WaitUntil(at);
        } else if let Look::Waiting(_, at, _) = &s.look {
            *flow = ControlFlow::WaitUntil(*at);
        }
    })
}

/// The requests that the controller answers.
fn event_of(say: Say) -> Option<Event> {
    Some(match say {
        Say::Card { yes, id } => Event::Card { approve: yes, id },
        Say::Dismiss => Event::DismissPanel,
        Say::Stop => Event::Stop,
        Say::Fix { run } => Event::Fix(run),
        Say::Copy { id } => Event::Copy(id),
        Say::Change { change } => Event::Change(change),
        Say::Mic { on } => Event::TestMic(on),
        Say::Taking { on } => Event::Taking(on),
        Say::Sessions => Event::RefreshSessions,
        Say::Session { name } => Event::FocusSession(name),
        Say::Hearing => Event::Hearing(true),
        Say::Senseless { why } => Event::Senseless(why),
        Say::Autostart { on } => Event::StartWithWindows(on),
        Say::Teach { kind } => Event::Desk(vec![Op::Teach { when: kind }]),
        Say::Forget { id } => Event::Desk(vec![Op::Forget { when: id }]),
        Say::Try { id } => Event::Try(id),
        Say::Sense { sense, on } => Event::Sense(sense, on),
        Say::Pause { on } => Event::Desk(vec![if on { Op::Pause } else { Op::Resume }]),
        Say::Start {
            name,
            folder,
            first,
        } => Event::StartSession(SessionRequest {
            name,
            path: folder,
            first_message: first,
        }),
        _ => return None,
    })
}

/// Windows: tao shows a window with SW_SHOW, which may take the focus away from the app the
/// person is writing in. So the floating windows are shown, hidden and made transparent for
/// clicks here, and tao is never asked to change them after they were made.
#[cfg(windows)]
mod native {
    use super::{Clicks, Press};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use tao::dpi::{PhysicalPosition, PhysicalSize};
    use tao::platform::windows::WindowExtWindows;
    use tao::window::Window;
    use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Windows knows no "clicks only here", so the cursor decides.
    pub const WATCHES_CURSOR: bool = true;
    const LETS_THROUGH: isize = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;

    #[derive(Clone, Debug, PartialEq)]
    pub struct Rows {
        pub through: Vec<[u8; 4]>,
        pub below: Vec<[u8; 4]>,
    }

    /// The pixels on the screen, along two lines of the glass's window. They are only compared.
    pub fn rows(at: PhysicalPosition<i32>, size: PhysicalSize<u32>, scale: f64) -> Option<Rows> {
        let line = |down: f64| {
            let y = at.y + (down * scale) as i32;
            crate::platform::pixels(at.x, y, size.width as i32, 1)
        };
        Some(Rows {
            through: line(48.0)?,
            below: line(f64::from(size.height) / scale * 0.8)?,
        })
    }

    /// Nothing outside of the glass is drawn or can be clicked any more.
    pub fn cut(window: &Window, part: Option<[i32; 4]>, scale: f64) {
        static NOW: Mutex<Option<[i32; 4]>> = Mutex::new(None);
        let mut now = NOW.lock().unwrap();
        if part.is_none() || *now == part {
            return;
        }
        *now = part;
        let ([x, y, w, h], pad) = (part.unwrap_or_default(), (6.0 * scale) as i32);
        let round = ((h - 2 * pad).min((60.0 * scale) as i32)).max(2);
        unsafe {
            let (right, bottom) = (x + w - pad + 1, y + h - pad + 1);
            let region = CreateRoundRectRgn(x + pad, y + pad, right, bottom, round, round);
            SetWindowRgn(hwnd(window), Some(region), true);
        }
    }

    pub fn evenly_dim(window: &Window) {
        let hwnd = hwnd(window);
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if style & WS_EX_LAYERED.0 as isize == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 130, LWA_ALPHA);
            }
        }
    }

    fn hwnd(window: &Window) -> HWND {
        HWND(window.hwnd() as *mut _)
    }

    pub fn round(window: &Window) {
        let round = DWMWCP_ROUND;
        // Windows 10 has no round corners and says so; that is fine
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd(window),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            )
        };
    }

    pub fn never_focus(window: &Window) {
        let hwnd = hwnd(window);
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let more = WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | more as isize);
        }
    }

    /// Lets clicks through, or not.
    fn let_through(hwnd: HWND, on: bool) {
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new = if on {
                style | LETS_THROUGH
            } else {
                style & !LETS_THROUGH
            };
            if new != style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
                if on {
                    // Windows draws such a window only once this was called. No flags: neither
                    // a colour nor a strength is set, so see-through parts stay see-through.
                    let none = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, none);
                }
            }
        }
    }

    pub fn show(window: &Window, at: PhysicalPosition<i32>, size: PhysicalSize<u32>) {
        let (w, h) = (size.width as i32, size.height as i32);
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(hwnd(window), Some(HWND_TOPMOST), at.x, at.y, w, h, how) };
    }

    pub fn hide(window: &Window) {
        let hwnd = hwnd(window);
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
        if unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } & WS_EX_TRANSPARENT.0 as isize != 0 {
            let_through(hwnd, false);
        }
    }

    pub fn minimise(window: &Window) {
        let _ = unsafe { ShowWindow(hwnd(window), SW_MINIMIZE) };
    }

    pub fn to_front(window: &Window) {
        unsafe {
            let hwnd = hwnd(window);
            let how = if IsIconic(hwnd).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(hwnd, how);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    /// The web view takes the focus when it is clicked, even in a window that must not have it.
    /// So the window that somebody was writing in gets it back as soon as the mouse has left the
    /// glass or the card is gone, once for every press. Not earlier: a button that is being held
    /// lets go when its window loses the focus. True as long as this has to be watched.
    ///
    /// The focus may move before the page can say that it was pressed, and also a while after.
    pub fn give_back(press: Option<Press>) -> bool {
        struct Memory {
            /// The window that had the focus.
            before: isize,
            ours_since: Option<Instant>,
            /// The press for which the focus was given back.
            asked: u32,
            settled: u32,
        }
        static MEMORY: Mutex<Memory> = Mutex::new(Memory {
            before: 0,
            ours_since: None,
            asked: 0,
            settled: 0,
        });
        const LATE: Duration = Duration::from_millis(1500);
        let mut memory = MEMORY.lock().unwrap();
        let m = &mut *memory;
        let pressed = press.is_some_and(|p| p.left.is_none_or(|t| t.elapsed() < LATE));
        unsafe {
            let (front, mut process) = (GetForegroundWindow(), 0);
            GetWindowThreadProcessId(front, Some(&mut process));
            if process != GetCurrentProcessId() {
                m.ours_since = None;
                m.settled = m.asked;
                if !front.is_invalid() {
                    m.before = front.0 as isize;
                }
                return pressed;
            }
            let since = *m.ours_since.get_or_insert_with(Instant::now);
            let left = press.filter(|p| p.left.is_some() && pressed && m.settled != p.number);
            if let Some(press) = left.filter(|_| m.before != 0) {
                m.asked = press.number;
                let _ = SetForegroundWindow(HWND(m.before as *mut _));
            } else if !pressed && since.elapsed() > LATE {
                m.before = 0; // he went to our main window himself
            }
            m.before != 0
        }
    }

    /// True if clicks go through right now.
    pub fn clicks(window: &Window, clicks: Clicks) -> bool {
        let hwnd = hwnd(window);
        let through = match clicks {
            Clicks::All => return false,
            Clicks::Through => true,
            Clicks::Within([x, y, w, h]) => unsafe {
                let (mut cursor, mut frame) = (POINT::default(), RECT::default());
                let known =
                    GetCursorPos(&mut cursor).is_ok() && GetWindowRect(hwnd, &mut frame).is_ok();
                let (cx, cy) = (cursor.x - frame.left - x, cursor.y - frame.top - y);
                !(known && (0..w).contains(&cx) && (0..h).contains(&cy))
            },
        };
        let_through(hwnd, through);
        through
    }
}

/// Linux: GTK can say exactly which part of a window takes clicks.
#[cfg(target_os = "linux")]
mod native {
    use super::{Clicks, Press};
    use gtk::cairo::{RectangleInt, Region};
    use gtk::prelude::*;
    use tao::dpi::{PhysicalPosition, PhysicalSize};
    use tao::platform::unix::WindowExtUnix;
    use tao::window::Window;

    pub const WATCHES_CURSOR: bool = false;

    #[derive(Clone, Debug, PartialEq)]
    pub struct Rows {
        pub through: Vec<[u8; 4]>,
        pub below: Vec<[u8; 4]>,
    }

    /// Every Linux desktop that this runs on can show see-through windows.
    pub fn rows(_: PhysicalPosition<i32>, _: PhysicalSize<u32>, _: f64) -> Option<Rows> {
        None
    }

    pub fn cut(_: &Window, _: Option<[i32; 4]>, _: f64) {}

    pub fn evenly_dim(_: &Window) {}

    pub fn round(_: &Window) {}

    pub fn never_focus(window: &Window) {
        let window = window.gtk_window();
        window.set_accept_focus(false);
        window.set_focus_on_map(false);
        window.set_type_hint(gtk::gdk::WindowTypeHint::Notification);
    }

    pub fn show(window: &Window, at: PhysicalPosition<i32>, size: PhysicalSize<u32>) {
        window.set_inner_size(size);
        window.set_outer_position(at);
        window.set_visible(true);
        window.set_outer_position(at); // some window managers place it anew when it appears
    }

    pub fn hide(window: &Window) {
        window.set_visible(false);
    }

    pub fn minimise(window: &Window) {
        window.set_minimized(true);
    }

    pub fn to_front(window: &Window) {
        window.set_visible(true);
        window.set_minimized(false);
        window.set_focus();
    }

    /// Not needed: a window that accepts no focus never gets it here.
    pub fn give_back(_: Option<Press>) -> bool {
        false
    }

    pub fn clicks(window: &Window, clicks: Clicks) -> bool {
        let scale = window.scale_factor();
        let region = match clicks {
            Clicks::All => None,
            Clicks::Through => Some(Region::create()),
            Clicks::Within(r) => {
                let [x, y, w, h] = r.map(|v| (f64::from(v) / scale).round() as i32);
                Some(Region::create_rectangle(&RectangleInt::new(x, y, w, h)))
            }
        };
        window
            .gtk_window()
            .input_shape_combine_region(region.as_ref());
        clicks == Clicks::Through
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::Action;

    fn say(text: &str) -> Option<Event> {
        event_of(serde_json::from_str(text).unwrap())
    }

    #[test]
    fn the_pages_and_the_program_speak_the_same_language() {
        assert!(matches!(
            say(r#"{"do":"card","yes":true,"id":"p1"}"#),
            Some(Event::Card { approve: true, id }) if id == "p1"
        ));
        assert!(matches!(
            say(r#"{"do":"fix","run":"here"}"#),
            Some(Event::Fix(Fix::Here))
        ));
        assert!(matches!(
            say(r#"{"do":"change","change":{"key":{"mode":"act","keys":"Ctrl Alt G"}}}"#),
            Some(Event::Change(Change::Key {
                mode: Action::Command,
                ..
            }))
        ));
        assert!(matches!(
            say(r#"{"do":"change","change":{"theme":"light"}}"#),
            Some(Event::Change(Change::Theme(Theme::Light)))
        ));
        assert!(matches!(
            say(r#"{"do":"forget","id":{"message_from":"Anna"}}"#),
            Some(Event::Desk(ops)) if matches!(&ops[..], [Op::Forget { when: Trigger::MessageFrom(_) }])
        ));
        assert!(matches!(
            say(r#"{"do":"sense","sense":"sounds","on":true}"#),
            Some(Event::Sense(Sense::Sounds, true))
        ));
        assert!(matches!(
            say(r#"{"do":"try","id":"snap"}"#),
            Some(Event::Try(Trigger::Snap))
        ));
        assert!(matches!(
            say(r#"{"do":"change","change":{"who":"bf_alice"}}"#),
            Some(Event::Change(Change::Who(_)))
        ));
        assert!(matches!(
            say(r#"{"do":"change","change":{"ready":false}}"#),
            Some(Event::Change(Change::Ready(false)))
        ));
        assert!(serde_json::from_str::<Say>(r#"{"do":"run","code":"x"}"#).is_err());
        // each page may say its own things and no others
        let heard = |text: &str| serde_json::from_str::<Say>(text).unwrap();
        let yes = r#"{"do":"card","yes":true,"id":"p1"}"#;
        assert!(heard(yes).is_for(Which::Glass) && !heard(yes).is_for(Which::Sense));
        for own in ["change", "fix", "teach"].iter().zip([
            r#"{"do":"sense","sense":"camera","on":true}"#,
            r#"{"do":"fix","run":"camera"}"#,
            r#"{"do":"teach","kind":"snap"}"#,
        ]) {
            assert!(!heard(own.1).is_for(Which::Sense), "{}", own.0);
        }
        let swipe = r#"{"do":"gesture","kind":"swipe_down"}"#;
        assert!(heard(swipe).is_for(Which::Sense) && !heard(swipe).is_for(Which::Main));
        let message = r#"{"do":"gesture","kind":{"message_from":"Anna"}}"#;
        assert!(!heard(message).is_for(Which::Sense), "that is no gesture");
    }

    #[test]
    fn the_camera_looks_only_for_what_he_has_a_shortcut_for() {
        use crate::shortcuts::{Shortcut, Step};
        let mut book = Book::default();
        for when in [Trigger::Snap, Trigger::SwipeDown] {
            let steps = vec![Step::Mute];
            book.set(Shortcut { when, steps }).unwrap();
        }
        assert_eq!(
            Eyes::from(&book),
            Eyes::default(),
            "it is off until he wants it"
        );
        book.switch(Sense::Camera, true);
        let eyes = Eyes::from(&book);
        assert!(eyes.swipes && !eyes.waves && !eyes.face);
        book.paused = true;
        assert_eq!(Eyes::from(&book), Eyes::default());
    }

    #[test]
    fn only_the_glass_itself_takes_clicks() {
        let island = Island {
            top: 18.0,
            width: 480.0,
            height: 300.0,
        };
        assert_eq!(within(island, 1100.0, 1.0), [304, 12, 492, 312]);
        assert_eq!(within(island, 1100.0, 1.5), [456, 18, 738, 468]);
    }

    #[test]
    fn a_black_box_is_told_from_see_through_glass() {
        let rows = |outside: u8, capsule: u8| {
            let mut through = vec![[outside, outside, outside, 0]; 1000];
            through[400..600].fill([capsule, capsule, capsule, 0]);
            native::Rows {
                through,
                below: vec![[outside, outside, outside, 0]; 1000],
            }
        };
        let desktop = rows(90, 90);
        assert_eq!(judge(&desktop, &rows(90, 30)), Some((false, true)));
        assert_eq!(judge(&desktop, &rows(0, 30)), Some((true, true)));
        assert_eq!(judge(&desktop, &desktop), Some((false, false)));
        // the sheet for marking makes everything darker, which is no box
        assert_eq!(judge(&desktop, &rows(60, 30)), Some((false, true)));
        assert_eq!(judge(&rows(4, 4), &rows(0, 30)), None, "a black desktop");
    }

    #[test]
    fn the_icon_is_a_round_orb() {
        let icon = orb(32);
        assert_eq!(icon.len(), 32 * 32 * 4);
        assert_eq!(icon[3], 0, "the corner is see-through");
        assert_eq!(icon[(16 * 32 + 16) * 4 + 3], 255);
    }

    #[test]
    fn the_page_brings_everything_with_it() {
        assert!(!PAGE.contains("src=\"http") && !PAGE.contains("href=\"http"));
        assert!(PAGE.contains("Content-Security-Policy"));
    }
}
