//! Makes a video of an end-to-end test, as proof of what the app does. Only with `VIDEO=1`,
//! see CONTRIBUTING.md. It needs `ffmpeg`, but no desktop.

use std::{
    cell::RefCell,
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
};

use gpui::{HeadlessAppContext, Pixels, Point, TestAppContext, VisualTestContext};
use image::{Rgba, RgbaImage};

/// Pictures per second.
const RATE: usize = 10;
/// How long the result of a step stays on the screen, in pictures.
const HOLD: usize = 8;
/// Pictures of the mouse on its way to a control.
const MOUSE_STEPS: u8 = 4;
/// Width of the test window.
const WIDTH: f32 = 1200.0;

thread_local! {
    /// Every test runs on its own thread. The video is finished when that thread ends, also
    /// when the test failed.
    static VIDEO: RefCell<Option<Video>> = const { RefCell::new(None) };
}

struct Video {
    /// Where the result goes, without the extension.
    path: PathBuf,
    /// Pictures and captions until the video is finished.
    work: tempfile::TempDir,
    /// Collects the pictures. Started with the first one, when their size is known.
    recorder: Option<Child>,
    pictures: usize,
    captions: String,
    mouse: (f32, f32),
}

/// Lets the test draw real pictures. Without `VIDEO` this does nothing.
pub fn prepare(cx: &mut TestAppContext) {
    if std::env::var_os("VIDEO").is_none() || VIDEO.with_borrow(Option::is_some) {
        return;
    }
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/videos");
    fs::create_dir_all(&folder).unwrap();
    let thread = std::thread::current();
    let test = thread.name().unwrap().rsplit("::").next().unwrap();
    VIDEO.set(Some(Video {
        path: folder.join(test),
        work: tempfile::tempdir().unwrap(),
        recorder: None,
        pictures: 0,
        captions: String::new(),
        mouse: (WIDTH / 2.0, 0.0),
    }));
    // The app keeps using this after `prepare`, so it stays until the tests end.
    let headless = Box::leak(Box::new(HeadlessAppContext::with_platform(
        Arc::new(gpui_wgpu::CosmicTextSystem::new("IBM Plex Sans")),
        Arc::new(gpui_kit_assets::AllAssets),
        gpui_platform::current_headless_renderer,
    )));
    cx.app = headless.app.clone();
    cx.background_executor = headless.background_executor.clone();
    cx.foreground_executor = headless.foreground_executor.clone();
}

/// Whether this test is being recorded.
pub fn recording() -> bool {
    VIDEO.with_borrow(Option::is_some)
}

/// Adds a single picture, to show something that moves.
pub fn glance(cx: &mut VisualTestContext, step: &str) {
    add(cx, step, 1);
}

/// Shows the result of a step for a moment.
pub fn show(cx: &mut VisualTestContext, step: &str) {
    add(cx, step, HOLD);
}

/// Moves the mouse to a place in the window.
pub fn move_mouse(cx: &mut VisualTestContext, to: Point<Pixels>, step: &str) {
    let Some((x, y)) = VIDEO.with_borrow(|video| Some(video.as_ref()?.mouse)) else {
        return;
    };
    let (right, down) = (f32::from(to.x) - x, f32::from(to.y) - y);
    for part in 1..=MOUSE_STEPS {
        let part = f32::from(part) / f32::from(MOUSE_STEPS);
        VIDEO.with_borrow_mut(|video| {
            let video = video.as_mut().unwrap();
            video.mouse = (x + right * part, y + down * part);
        });
        add(cx, step, 1);
    }
}

fn add(cx: &mut VisualTestContext, step: &str, count: usize) {
    if VIDEO.with_borrow(Option::is_none) {
        return;
    }
    let picture = cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image().unwrap()
    });
    VIDEO.with_borrow_mut(|video| video.as_mut().unwrap().add(picture, step, count));
}

impl Video {
    fn add(&mut self, mut picture: RgbaImage, step: &str, count: usize) {
        draw_mouse(&mut picture, self.mouse);
        let raw = self.work.path().join("raw.mkv");
        let recorder = self.recorder.get_or_insert_with(|| {
            let size = format!("{}x{}", picture.width(), picture.height());
            let rate = RATE.to_string();
            ffmpeg()
                .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size])
                .args(["-r", &rate, "-i", "-", "-vf", "scale=1200:-2"])
                .args(["-c:v", "ffv1"])
                .arg(raw)
                .stdin(Stdio::piped())
                .spawn()
                .expect("a video needs ffmpeg; install it first")
        });
        let input = recorder.stdin.as_mut().unwrap();
        for _ in 0..count {
            input.write_all(picture.as_raw()).unwrap();
        }
        let (start, end) = (time(self.pictures), time(self.pictures + count));
        // Every caption needs a number that is not used yet.
        let number = self.pictures + 1;
        writeln!(self.captions, "{number}\n{start} --> {end}\n{step}\n").unwrap();
        self.pictures += count;
    }

    /// Adds the captions, and makes one picture with an overview.
    fn finish(&mut self) {
        let Some(mut recorder) = self.recorder.take() else {
            return;
        };
        drop(recorder.stdin.take());
        recorder.wait().unwrap();
        fs::write(self.work.path().join("captions.srt"), &self.captions).unwrap();
        let video = self.path.with_extension("webm");
        let status = ffmpeg()
            .current_dir(self.work.path())
            .args(["-i", "raw.mkv", "-vf"])
            .arg("tpad=stop_mode=clone:stop_duration=1,pad=iw:ih+40,subtitles=captions.srt:force_style='FontSize=9,MarginV=3'")
            .args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p"])
            .args(["-crf", "34", "-b:v", "0", "-deadline", "realtime"])
            .args(["-cpu-used", "6", "-row-mt", "1"])
            .arg(&video)
            .status();
        assert!(status.unwrap().success(), "ffmpeg could not make the video");
        // One more second than recorded: `tpad` holds the last picture, so that it is not missed.
        let rows = (self.pictures.div_ceil(RATE) + 1).div_ceil(3);
        let status = ffmpeg()
            .arg("-i")
            .arg(&video)
            .args(["-vf", &format!("fps=1,scale=640:-1,tile=3x{rows}")])
            .args(["-frames:v", "1"])
            .arg(self.path.with_extension("png"))
            .status();
        assert!(
            status.unwrap().success(),
            "ffmpeg could not make the overview"
        );
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.finish();
    }
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-y", "-loglevel", "error"]);
    command
}

/// The time of a picture, as captions want it.
fn time(picture: usize) -> String {
    let (seconds, rest) = (picture / RATE, picture % RATE);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    format!("00:{minutes:02}:{seconds:02},{:03}", rest * 1000 / RATE)
}

/// Draws a red arrow. The window itself has no mouse pointer.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "places in the picture are small and positive"
)]
fn draw_mouse(picture: &mut RgbaImage, (x, y): (f32, f32)) {
    let scale = picture.width() as f32 / WIDTH;
    let (left, top) = ((x * scale) as u32, (y * scale) as u32);
    let height = (20.0 * scale) as u32;
    for down in 0..height {
        let width = down * 2 / 3;
        for right in 0..=width {
            let border = right == 0 || right == width || down + 2 >= height;
            let color = if border { [255; 4] } else { [220, 40, 40, 255] };
            if let Some(pixel) = picture.get_pixel_mut_checked(left + right, top + down) {
                *pixel = Rgba(color);
            }
        }
    }
}
