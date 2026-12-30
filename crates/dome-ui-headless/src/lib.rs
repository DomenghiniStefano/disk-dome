//! A Slint platform with no window at all: Slint's software renderer draws into a buffer in memory
//! (`docs/slint.md` › Off-screen tests). Used by the measurements and the tests of the app and of the components'
//! test windows, so nothing appears on screen. Its clock is simulated: time passes only by `wait`, `advance` and
//! the gestures a user spreads over time (`sweep`, `drag`, `wheel_burst`), so an animation or a timer is read at an
//! exact moment however slow the machine draws. The tests' shared helpers live here too: the colours (`pixels`), the
//! layout lengths compared give or take a fraction of a pixel (`lengths`), the waits named after the Motion tokens
//! (`waits`) and, behind the `testing` feature, what a screen reader is told (`access`).

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use i_slint_core::input::{TouchHistory, TouchPhase};
use i_slint_core::lengths::LogicalPoint;
use i_slint_core::platform::InternalEvent;
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Clipboard, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize, PlatformError, SharedString};

#[cfg(feature = "testing")]
pub mod access;
pub mod lengths;
pub mod pixels;
pub mod waits;

/// How far `wait` moves the clock between two frames.
const WAIT_TURN: Duration = Duration::from_millis(25);
/// How far the clock moves between two events of a gesture: a frame of a 60 Hz screen, the pace a pointer or a wheel
/// sends them at, so what a gesture starts (a popup's fade and rise, a glide) moves along with it as on screen.
const GESTURE_PACE: Duration = Duration::from_millis(16);
/// How far, summed over the four channels, a pixel must be from the ground to count as drawn: past the faint
/// fringe of an antialiased glyph's edge, well under any text or icon ink.
const INK_DISTANCE: u32 = 96;
/// The one finger the touch gestures use: the first a touch screen numbers.
const FINGER: i32 = 0;
/// The environment variable naming a folder: when set, `save_shot` saves frames there, for a look.
const SHOTS_FOLDER: &str = "DOME_UI_SHOTS";
/// The two headers of a BMP file, before its pixels: the file's and the image's (`BITMAPINFOHEADER`).
const BMP_FILE_HEADER_BYTES: u32 = 14;
const BMP_DIB_HEADER_BYTES: u32 = 40;
const BMP_HEADER_BYTES: u32 = BMP_FILE_HEADER_BYTES + BMP_DIB_HEADER_BYTES;
/// A saved frame's colour depth: blue, green and red, a byte each.
const BMP_BITS_PER_PIXEL: u16 = 24;
const BMP_BYTES_PER_PIXEL: usize = BMP_BITS_PER_PIXEL as usize / 8;
/// Each row of a BMP's pixels is padded to a multiple of this.
const BMP_ROW_ALIGNMENT: usize = 4;

struct HeadlessPlatform {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    clipboard: Rc<RefCell<Option<String>>>,
}

impl Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }

    /// Slint's animations and timers read this clock, never the wall's.
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }

    /// A clipboard of the test's own, never the session's: Ctrl+C and a «Copy» land here (`Headless::clipboard`).
    fn set_clipboard_text(&self, text: &str, clipboard: Clipboard) {
        if matches!(clipboard, Clipboard::DefaultClipboard) {
            *self.clipboard.borrow_mut() = Some(text.to_owned());
        }
    }

    fn clipboard_text(&self, clipboard: Clipboard) -> Option<String> {
        if matches!(clipboard, Clipboard::DefaultClipboard) {
            self.clipboard.borrow().clone()
        } else {
            None
        }
    }
}

/// The off-screen window and the buffer it is drawn into.
///
/// Two kinds of gesture. Those that let the loop run after their events, so what they set off is drawn: `key`,
/// `type_keys`, `hold_key`, `sweep`, `drag`, `wheel_burst`, `double_click` (and `click`, which draws a frame between its
/// press and its release, none after). Those that only send their events, for a read between an event and the frame
/// that follows it (a state mid-press, a modifier still held): `press_key`, `type_text`, `hover`, `press`, `release`,
/// `leave_window`, `wheel`, `touch_*` and the `*_with` and `chord` gestures; their caller runs the loop (`settle`,
/// `frame`, `wait`).
pub struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    width: usize,
    height: usize,
    pixels: Vec<PremultipliedRgbaColor>,
    clipboard: Rc<RefCell<Option<String>>>,
}

impl Headless {
    /// Installs the headless platform for this thread. Must run before any component is created.
    pub fn install(width: u32, height: u32) -> Result<Self, PlatformError> {
        // Every frame is drawn in full: the worst case, and what a fast scroll causes anyway.
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let clipboard = Rc::new(RefCell::new(None));
        slint::platform::set_platform(Box::new(HeadlessPlatform {
            window: window.clone(),
            clock: clock.clone(),
            clipboard: clipboard.clone(),
        }))
        .map_err(|error| PlatformError::Other(error.to_string()))?;
        let mut headless = Self {
            window,
            clock,
            clipboard,
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        headless.resize(width, height);
        Ok(headless)
    }

    /// What the window last put on the clipboard (Ctrl+C, a «Copy»), `None` before anything was copied.
    pub fn clipboard(&self) -> Option<String> {
        self.clipboard.borrow().clone()
    }

    /// Runs timers and animations at the clock's time, then lays out and draws a frame if anything changed. Returns
    /// how long the layout and drawing took by the wall's clock (`None` when nothing needed drawing).
    pub fn frame(&mut self) -> Option<Duration> {
        slint::platform::update_timers_and_animations();
        let start = Instant::now();
        let width = self.width;
        let pixels = &mut self.pixels;
        let drawn = self.window.draw_if_needed(|renderer| {
            renderer.render(pixels, width);
        });
        drawn.then(|| start.elapsed())
    }

    /// Two turns of the loop: a timer or a change handler set off by an action is seen in the next one.
    pub fn settle(&mut self) {
        self.frame();
        self.frame();
    }

    /// A key, and the turns of the loop for what it changed (`settle`).
    pub fn key(&mut self, key: slint::platform::Key) {
        self.press_key(key);
        self.settle();
    }

    /// Types text key after key, as a user types: the loop settles after each one.
    pub fn type_keys(&mut self, text: &str) {
        for c in text.chars() {
            self.type_text(&c.to_string());
            self.settle();
        }
    }

    /// With `DOME_UI_SHOTS=<folder>` set, saves the last frame there as `<prefix>-<name>.bmp`, for a look;
    /// does nothing otherwise.
    pub fn save_shot(&self, prefix: &str, name: &str) {
        let Some(folder) = std::env::var_os(SHOTS_FOLDER) else {
            return;
        };
        let path = PathBuf::from(folder).join(format!("{prefix}-{name}.bmp"));
        std::fs::write(&path, self.bmp()).expect("the shots folder is writable");
    }

    /// Lets exactly `time` pass, a frame every few milliseconds and one at the end, so a repeating timer fires at its
    /// pace and the last frame shows the moment `time` after the last gesture.
    pub fn wait(&mut self, time: Duration) {
        let mut left = time;
        while !left.is_zero() {
            let turn = left.min(WAIT_TURN);
            self.advance(turn);
            self.frame();
            left -= turn;
        }
    }

    /// Moves the clock by `time` without drawing: the next `frame()` shows that moment.
    pub fn advance(&self, time: Duration) {
        self.clock.set(self.clock.get() + time);
    }

    /// Forces the next `frame()` to draw even if nothing changed.
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    pub fn press_key(&self, key: slint::platform::Key) {
        let text = SharedString::from(key);
        self.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.window
            .dispatch_event(WindowEvent::KeyReleased { text });
    }

    /// A key held down: pressed, then `repeats` times the keyboard's auto-repeat (`KeyPressRepeated`, whose event says
    /// `repeat`), then let go, the loop settling after each event.
    pub fn hold_key(&mut self, key: slint::platform::Key, repeats: u32) {
        let text = SharedString::from(key);
        self.window
            .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        self.settle();
        for _ in 0..repeats {
            self.window
                .dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
            self.settle();
        }
        self.window
            .dispatch_event(WindowEvent::KeyReleased { text });
        self.settle();
    }

    pub fn click(&mut self, x: f32, y: f32) {
        self.click_button(x, y, PointerEventButton::Left);
    }

    /// The pointer moved to a point, `button` pressed and let go there, with a frame between the two as a user's
    /// press lasts one: what reacts to the press alone (a tooltip put away, a repeat starting) runs before the release.
    fn click_button(&mut self, x: f32, y: f32, button: PointerEventButton) {
        let position = LogicalPosition::new(x, y);
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
        self.window
            .dispatch_event(WindowEvent::PointerPressed { position, button });
        self.frame();
        self.window
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    /// `act` done while `modifiers` are held: each pressed in turn, let go in reverse once `act` is done.
    fn holding(&mut self, modifiers: &[slint::platform::Key], act: impl FnOnce(&mut Self)) {
        let held: Vec<SharedString> = modifiers
            .iter()
            .map(|&modifier| SharedString::from(modifier))
            .collect();
        for key in &held {
            self.window
                .dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
        }
        act(self);
        for key in held.into_iter().rev() {
            self.window
                .dispatch_event(WindowEvent::KeyReleased { text: key });
        }
    }

    /// Presses the left button at a point and keeps it held: a drag or a press that repeats, ended by `release`.
    pub fn press(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
        self.window
            .dispatch_event(WindowEvent::PointerPressed { position, button });
    }

    /// Lets the left button go at a point.
    pub fn release(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.window
            .dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    /// A click while a modifier is held (Shift+click).
    pub fn click_with(&mut self, modifier: slint::platform::Key, x: f32, y: f32) {
        self.holding(&[modifier], |headless| headless.click(x, y));
    }

    /// A key pressed while a modifier is held (Shift+F10).
    pub fn press_key_with(&mut self, modifier: slint::platform::Key, key: slint::platform::Key) {
        self.holding(&[modifier], |headless| headless.press_key(key));
    }

    /// Moves the caret of the focused text input to the start of its line, as the platform's own keys do: Home, but
    /// on Apple platforms Slint 1.19 leaves Home to the page (`TextCursorDirection::try_from`,
    /// `items/text.rs` ~1748, `#[cfg(not(target_vendor = "apple"))]`) and maps Command+← to `StartOfLine` instead
    /// (`input.rs` ~1259-1262, `InternalKeyEvent::text_shortcut`). Slint's `Key::Control` is Command on macOS
    /// (`input.rs` ~1037: "Slint remaps modifiers on macOS: control → Command").
    pub fn caret_to_start(&mut self) {
        self.caret_to_line_edge(slint::platform::Key::Home, slint::platform::Key::LeftArrow);
    }

    /// Moves the caret of the focused text input to the end of its line: End, or Command+→ on Apple platforms
    /// (`input.rs` ~1264-1266, see `caret_to_start`).
    pub fn caret_to_end(&mut self) {
        self.caret_to_line_edge(slint::platform::Key::End, slint::platform::Key::RightArrow);
    }

    fn caret_to_line_edge(&mut self, other: slint::platform::Key, apple: slint::platform::Key) {
        if cfg!(target_vendor = "apple") {
            self.press_key_with(slint::platform::Key::Control, apple);
        } else {
            self.press_key(other);
        }
    }

    /// A character key pressed while a modifier is held (Ctrl+A, Ctrl+C).
    pub fn press_text_with(&mut self, modifier: slint::platform::Key, text: &str) {
        self.holding(&[modifier], |headless| headless.type_text(text));
    }

    /// A key pressed while several modifiers are held (Ctrl+Shift+T, Ctrl+Shift+Tab): each modifier pressed in turn,
    /// the key's text typed, the modifiers let go in reverse.
    pub fn chord(&mut self, modifiers: &[slint::platform::Key], text: &str) {
        self.holding(modifiers, |headless| headless.type_text(text));
    }

    /// A click of the middle button at a point (what closes a tab).
    pub fn middle_click(&mut self, x: f32, y: f32) {
        self.click_button(x, y, PointerEventButton::Middle);
    }

    /// Types text, one key per character (a menu's type-ahead).
    pub fn type_text(&self, text: &str) {
        for c in text.chars() {
            let text = SharedString::from(c.to_string().as_str());
            self.window
                .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            self.window
                .dispatch_event(WindowEvent::KeyReleased { text });
        }
    }

    /// Moves the pointer to a point, without pressing.
    pub fn hover(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
    }

    /// The pointer leaves the window, the button still held: the release is lost to the window. Slint ends the press the
    /// window held with `PointerEventKind.cancel` and no release.
    pub fn leave_window(&self) {
        self.window.dispatch_event(WindowEvent::PointerExited);
    }

    /// A right click at a point: what opens a context menu.
    pub fn right_click(&mut self, x: f32, y: f32) {
        self.click_button(x, y, PointerEventButton::Right);
    }

    /// Moves the pointer from `from` to `to` in `steps` even moves, a frame after each, at the pace a real pointer sends
    /// them: a sweep over a map or a menu, or the middle of a drag while the button is held.
    pub fn sweep(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        let steps = steps.max(1);
        for step in 1..=steps {
            self.advance(GESTURE_PACE);
            let along = step as f32 / steps as f32;
            self.hover(
                from.0 + (to.0 - from.0) * along,
                from.1 + (to.1 - from.1) * along,
            );
            self.frame();
        }
    }

    /// A drag with the left button as a user makes it: the press and a frame, `steps` moves to `to` with a frame after
    /// each (`sweep`), the release there and a frame.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), steps: u32) {
        self.press(from.0, from.1);
        self.frame();
        self.sweep(from, to, steps);
        self.release(to.0, to.1);
        self.frame();
    }

    /// `notches` wheel events at a point, a frame after each, at the pace a quick turn of the wheel sends them; a
    /// negative `delta_y` scrolls down.
    pub fn wheel_burst(&mut self, x: f32, y: f32, delta_y: f32, notches: u32) {
        for _ in 0..notches {
            self.advance(GESTURE_PACE);
            self.wheel(x, y, delta_y);
            self.frame();
        }
    }

    /// Two clicks at a point with a frame after each, well inside the double-click interval.
    pub fn double_click(&mut self, x: f32, y: f32) {
        for _ in 0..2 {
            self.click(x, y);
            self.frame();
        }
    }

    /// A mouse wheel or touchpad event at a point; a negative `delta_y` scrolls down.
    pub fn wheel(&self, x: f32, y: f32, delta_y: f32) {
        let position = LogicalPosition::new(x, y);
        self.window
            .dispatch_event(WindowEvent::PointerMoved { position });
        self.window.dispatch_event(WindowEvent::PointerScrolled {
            position,
            delta_x: 0.0,
            delta_y,
        });
    }

    /// A finger (or a pen) put down at a point and kept there, ended by `touch_up`: Slint numbers it, which no mouse
    /// press is, so a component can tell the two apart (`touch-finger-id`, a long press).
    pub fn touch_down(&self, x: f32, y: f32) {
        self.touch(x, y, TouchPhase::Started);
    }

    /// The finger put down by `touch_down` slides to a point.
    pub fn touch_move(&self, x: f32, y: f32) {
        self.touch(x, y, TouchPhase::Moved);
    }

    /// The finger put down by `touch_down` is lifted at a point.
    pub fn touch_up(&self, x: f32, y: f32) {
        self.touch(x, y, TouchPhase::Ended);
    }

    /// Slint's public events have no touch: it goes in as the runtime's own, as Slint's window system sends it.
    fn touch(&self, x: f32, y: f32, phase: TouchPhase) {
        self.window
            .dispatch_event(WindowEvent::internal(InternalEvent::Touch {
                id: FINGER,
                position: LogicalPoint::new(x, y),
                phase,
                event_time: None,
                history: TouchHistory::default(),
            }));
    }

    /// A wheel event while a modifier is held (Ctrl+wheel: a zoom).
    pub fn wheel_with(&mut self, modifier: slint::platform::Key, x: f32, y: f32, delta_y: f32) {
        self.holding(&[modifier], |headless| headless.wheel(x, y, delta_y));
    }

    /// Gives the window a new size, as one step of a user dragging its corner, and the buffer with it.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.set_size(PhysicalSize::new(width, height));
        self.width = width as usize;
        self.height = height as usize;
        self.pixels = vec![PremultipliedRgbaColor::default(); self.width * self.height];
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    /// One pixel of the last frame as red, green, blue and alpha (premultiplied). Panics outside the frame: nothing is
    /// drawn there, and a blank read would make a before / after comparison pass whatever the component did, or count
    /// as ink against an opaque ground (`ink_columns`). Every other read of the pixels goes through it.
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        assert!(
            x < self.width && y < self.height,
            "pixel ({x}, {y}) is outside the {} × {} frame",
            self.width,
            self.height
        );
        let pixel = self.pixels[y * self.width + x];
        [pixel.red, pixel.green, pixel.blue, pixel.alpha]
    }

    /// Every pixel of a box of the last frame, row after row.
    pub fn pixels_in(&self, columns: Range<usize>, rows: Range<usize>) -> Vec<[u8; 4]> {
        rows.flat_map(|y| columns.clone().map(move |x| (x, y)))
            .map(|(x, y)| self.pixel(x, y))
            .collect()
    }

    /// How many pixels of the last frame are exactly `colour` (a raised surface: a tooltip's bubble adds some).
    pub fn count_pixels(&self, colour: [u8; 4]) -> usize {
        self.pixels_in(0..self.width, 0..self.height)
            .into_iter()
            .filter(|&pixel| pixel == colour)
            .count()
    }

    /// The first and the last column in `columns` where some pixel of `rows` stands out from `ground` (the
    /// colour under it, read away from anything drawn): where a text or an icon starts and ends. `None` if nothing
    /// is drawn there.
    pub fn ink_columns(
        &self,
        columns: Range<usize>,
        rows: Range<usize>,
        ground: [u8; 4],
    ) -> Option<(usize, usize)> {
        let inked = |x: usize| rows.clone().any(|y| self.inked(x, y, ground));
        let first = columns.clone().find(|&x| inked(x))?;
        let last = columns.rev().find(|&x| inked(x))?;
        Some((first, last))
    }

    /// `ink_columns` in a box whose fill is the ground under its text: the ground read at `ground_x`, a column of the
    /// box away from anything drawn, in the middle of `rows`.
    pub fn ink_columns_in_box(
        &self,
        columns: Range<usize>,
        rows: Range<usize>,
        ground_x: usize,
    ) -> Option<(usize, usize)> {
        let ground = self.pixel(ground_x, rows.start + rows.len() / 2);
        self.ink_columns(columns, rows, ground)
    }

    /// The first and the last row in `rows` where some pixel of `columns` stands out from `ground`: `ink_columns`
    /// down the frame, where a text or a control starts and ends from top to bottom. `None` if nothing is drawn there.
    pub fn ink_rows(
        &self,
        columns: Range<usize>,
        rows: Range<usize>,
        ground: [u8; 4],
    ) -> Option<(usize, usize)> {
        let inked = |y: usize| columns.clone().any(|x| self.inked(x, y, ground));
        let first = rows.clone().find(|&y| inked(y))?;
        let last = rows.rev().find(|&y| inked(y))?;
        Some((first, last))
    }

    /// Whether the pixel at a point stands out from `ground` by more than `INK_DISTANCE`, summed over its channels.
    fn inked(&self, x: usize, y: usize, ground: [u8; 4]) -> bool {
        let distance: u32 = self
            .pixel(x, y)
            .iter()
            .zip(ground)
            .map(|(a, b)| u32::from(a.abs_diff(b)))
            .sum();
        distance > INK_DISTANCE
    }

    /// The last frame as 24-bit BMP bytes (bottom-up rows, BGR), for a look at what was drawn.
    pub fn bmp(&self) -> Vec<u8> {
        let pixel_bytes = self.width * BMP_BYTES_PER_PIXEL;
        let row_bytes = pixel_bytes.div_ceil(BMP_ROW_ALIGNMENT) * BMP_ROW_ALIGNMENT;
        let image_bytes = row_bytes * self.height;
        let file_bytes = BMP_HEADER_BYTES as usize + image_bytes;
        let mut out = Vec::with_capacity(file_bytes);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_bytes as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&BMP_HEADER_BYTES.to_le_bytes());
        out.extend_from_slice(&BMP_DIB_HEADER_BYTES.to_le_bytes());
        out.extend_from_slice(&(self.width as i32).to_le_bytes());
        out.extend_from_slice(&(self.height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&BMP_BITS_PER_PIXEL.to_le_bytes());
        // The rest of the image's header (compression, sizes, resolution, palette) is all zeros.
        out.resize(BMP_HEADER_BYTES as usize, 0);
        for y in (0..self.height).rev() {
            let line = &self.pixels[y * self.width..(y + 1) * self.width];
            for pixel in line {
                // Composite over white: the buffer is premultiplied.
                let blend = |channel: u8| channel.saturating_add(255 - pixel.alpha);
                out.extend_from_slice(&[blend(pixel.blue), blend(pixel.green), blend(pixel.red)]);
            }
            out.resize(out.len() + row_bytes - pixel_bytes, 0);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Headless;

    /// A frame small enough to name its size in the message.
    const WIDTH: u32 = 4;
    const HEIGHT: u32 = 3;

    #[test]
    #[should_panic(expected = "pixel (4, 0) is outside the 4 × 3 frame")]
    fn a_pixel_outside_the_frame_is_refused() {
        let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
        headless.pixel(WIDTH as usize, 0);
    }

    #[test]
    #[should_panic(expected = "is outside the 4 × 3 frame")]
    fn ink_read_past_the_frame_is_refused() {
        let headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
        let ground = [0, 0, 0, u8::MAX];
        let _ = headless.ink_columns(0..2 * WIDTH as usize, 0..HEIGHT as usize, ground);
    }
}
