use std::fs::{self, File};
use std::io::{Seek, Write};
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use eframe::egui::{Color32, Key, Modifiers, PointerButton, Pos2, Rect, pos2};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub points: (u32, u32),
    pub scale: u32,
}

pub const LAPTOP: Display = Display {
    points: (1128, 752),
    scale: 2,
};
pub const MONITOR: Display = Display {
    points: (1920, 1080),
    scale: 1,
};
pub const POINTER_STEPS_PER_POINT: u32 = 64;
const PATIENCE: Duration = Duration::from_secs(5);
const POINTER_PAUSE: Duration = Duration::from_millis(18);
const FOCUS_PAUSE: Duration = Duration::from_millis(35);
const KEY_PAUSE: Duration = Duration::from_millis(6);
const SHIFT_KEY: u32 = 42;
const SHIFT: u32 = 1;
const CONTROL_KEY: u32 = 29;
const CONTROL: u32 = 4;
const KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes { include "evdev+aliases(qwerty)" };
    xkb_types { include "complete" };
    xkb_compat { include "complete" };
    xkb_symbols { include "pc+us+inet(evdev)" };
};"#;

#[derive(Clone, Copy, Debug)]
pub enum Gesture {
    Point(Pos2),
    Button(PointerButton, bool),
    Key(Modifiers, Key),
}

pub struct Stage {
    screen: Display,
    sway: Child,
    game: Option<Child>,
    runtime: PathBuf,
    display: String,
    data: PathBuf,
    log: PathBuf,
}

pub fn patiently<T>(mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        if let Some(value) = ready() {
            return Some(value);
        }
        sleep(Duration::from_millis(5));
    }
    None
}

pub fn wait_for<T>(what: &str, ready: impl FnMut() -> Option<T>) -> T {
    patiently(ready).unwrap_or_else(|| panic!("timed out waiting for {what}"))
}

impl Display {
    pub fn pixels(self) -> (u32, u32) {
        (self.points.0 * self.scale, self.points.1 * self.scale)
    }

    fn compositor_settings(self) -> String {
        let (width, height) = self.pixels();
        let scale = self.scale;
        format!(
            "xwayland disable
output HEADLESS-1 mode {width}x{height}@60Hz scale {scale} bg #000000 solid_color
default_border none
"
        )
    }
}

impl Stage {
    pub fn open(folder: &Path, screen: Display) -> Self {
        let runtime = folder.join("run");
        fs::create_dir_all(&runtime).unwrap();
        let config = folder.join("sway.conf");
        fs::write(&config, screen.compositor_settings()).unwrap();
        let log = folder.join("sway.log");
        let sway = Command::new("sway")
            .arg("--debug")
            .arg("--config")
            .arg(&config)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WLR_BACKENDS", "headless")
            .env("WLR_RENDERER", "gles2")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .env_remove("SWAYSOCK")
            .stderr(File::create(&log).unwrap())
            .spawn()
            .expect("run this inside `nix develop .#window-check`");
        let display = wait_for("the compositor", || {
            let entries = fs::read_dir(&runtime).unwrap().flatten();
            let mut names = entries.filter_map(|entry| entry.file_name().into_string().ok());
            names.find(|name| name.starts_with("wayland-") && !name.ends_with(".lock"))
        });
        Self {
            screen,
            sway,
            game: None,
            runtime,
            display,
            data: folder.join("data"),
            log,
        }
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("WAYLAND_DISPLAY", &self.display)
            .env("XDG_DATA_HOME", &self.data)
            .env_remove("DISPLAY");
        command
    }

    pub fn saves(&self) -> PathBuf {
        self.data.join("realpolitik/saves")
    }

    pub fn launch(&mut self, rules: &str) {
        self.launch_with(rules, |_| {});
    }

    pub fn launch_with(&mut self, rules: &str, prepare: impl FnOnce(&mut Command)) {
        fs::create_dir_all(&self.data).unwrap();
        let file = self.data.join("rules.json");
        fs::write(&file, rules).unwrap();
        let mut game = self.command(env!("CARGO_BIN_EXE_desktop"));
        game.arg("--rules").arg(file);
        prepare(&mut game);
        self.game = Some(game.spawn().unwrap());
    }

    pub fn game_facts(&self) -> PathBuf {
        let id = self.game.as_ref().unwrap().id();
        PathBuf::from(format!("/proc/{id}"))
    }

    pub fn game_uses_the_graphics_device(&self) -> bool {
        let files = fs::read_dir(self.game_facts().join("fd"))
            .unwrap()
            .flatten();
        let mut targets = files.filter_map(|file| fs::read_link(file.path()).ok());
        targets.any(|target| target.starts_with("/dev/dri"))
    }

    pub fn renderer(&self) -> String {
        let log = fs::read_to_string(&self.log).unwrap();
        let mut lines = log
            .lines()
            .filter_map(|line| line.split_once("GL renderer: "));
        lines.next().unwrap().1.to_owned()
    }

    fn message(&self, arguments: &[&str]) -> String {
        let mut message = self.command("swaymsg");
        message.env("SWAYSOCK", self.socket()).args(arguments);
        let answer = message.output().unwrap();
        assert!(answer.status.success());
        String::from_utf8(answer.stdout).unwrap()
    }

    pub fn is_full_screen(&self) -> bool {
        let tree = self.message(&["--raw", "-t", "get_tree"]);
        let window = tree.split("\"app_id\": \"realpolitik\"").next().unwrap();
        let mode = window.rsplit("\"fullscreen_mode\": ").next().unwrap();
        mode.starts_with('1')
    }

    pub fn close_game(&mut self) -> bool {
        let mut game = self.game.take().unwrap();
        self.message(&["[app_id=realpolitik] kill"]);
        wait_for("the game to close", || game.try_wait().unwrap()).success()
    }

    fn socket(&self) -> PathBuf {
        let entries = fs::read_dir(&self.runtime).unwrap().flatten();
        let mut paths = entries.map(|entry| entry.path());
        paths
            .find(|path| path.extension().is_some_and(|end| end == "sock"))
            .unwrap()
    }

    pub fn hands(&self) -> VirtualHands {
        VirtualHands::connect(&self.runtime.join(&self.display), self.screen)
    }

    pub fn capture(&self) -> Capture {
        let output = self
            .command("grim")
            .args(["-t", "ppm", "-"])
            .stderr(Stdio::inherit())
            .output()
            .unwrap();
        Capture::parse(&output.stdout, self.screen.scale as f32)
    }

    pub fn keep_capture(&self, path: &Path) {
        let kept = self.command("grim").arg(path).status().unwrap();
        assert!(kept.success());
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        for child in self.game.iter_mut().chain([&mut self.sway]) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub struct Capture {
    pub width: usize,
    pub height: usize,
    pub pixels_per_point: f32,
    pixels: Vec<u8>,
}

impl Capture {
    fn parse(ppm: &[u8], pixels_per_point: f32) -> Self {
        let mut fields = ppm.splitn(4, |byte| byte.is_ascii_whitespace());
        assert_eq!(fields.next(), Some(&b"P6"[..]));
        let mut number = || {
            let text = std::str::from_utf8(fields.next().unwrap()).unwrap();
            text.parse::<usize>().unwrap()
        };
        let (width, height) = (number(), number());
        let pixels = ppm[ppm.len() - width * height * 3..].to_vec();
        Self {
            width,
            height,
            pixels_per_point,
            pixels,
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> Color32 {
        let start = (y * self.width + x) * 3;
        let [red, green, blue] = self.pixels[start..start + 3] else {
            unreachable!()
        };
        Color32::from_rgb(red, green, blue)
    }

    pub fn at(&self, point: Pos2) -> Color32 {
        let pixel = (point * self.pixels_per_point).floor();
        self.pixel(pixel.x as usize, pixel.y as usize)
    }

    pub fn within(&self, area: Rect) -> impl Iterator<Item = (Pos2, Color32)> + '_ {
        let low = (area.min * self.pixels_per_point).ceil();
        let high = (area.max * self.pixels_per_point).floor();
        let columns = low.x as usize..(high.x as usize).min(self.width);
        let rows = low.y as usize..(high.y as usize).min(self.height);
        rows.flat_map(move |y| {
            let columns = columns.clone();
            columns.map(move |x| (pos2(x as f32, y as f32), self.pixel(x, y)))
        })
    }
}

struct Silent;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Silent {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(Silent: ignore wl_seat::WlSeat);
delegate_noop!(Silent: ZwlrVirtualPointerManagerV1);
delegate_noop!(Silent: ZwlrVirtualPointerV1);
delegate_noop!(Silent: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Silent: ZwpVirtualKeyboardV1);

pub struct VirtualHands {
    screen: Display,
    queue: EventQueue<Silent>,
    pointer: ZwlrVirtualPointerV1,
    keyboard: ZwpVirtualKeyboardV1,
    start: Instant,
    pub gestures: usize,
}

impl VirtualHands {
    fn connect(socket: &Path, screen: Display) -> Self {
        let stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        let (globals, queue) = registry_queue_init::<Silent>(&connection).unwrap();
        let handle = queue.handle();
        let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=1, ()).unwrap();
        let pointers: ZwlrVirtualPointerManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
        let keyboards: ZwpVirtualKeyboardManagerV1 = globals.bind(&handle, 1..=1, ()).unwrap();
        let pointer = pointers.create_virtual_pointer(Some(&seat), &handle, ());
        let keyboard = keyboards.create_virtual_keyboard(&seat, &handle, ());
        let mut keymap = unlinked_file(&socket.with_file_name("keymap"));
        keymap.write_all(KEYMAP.as_bytes()).unwrap();
        keymap.write_all(&[0]).unwrap();
        keymap.rewind().unwrap();
        let format = wl_keyboard::KeymapFormat::XkbV1.into();
        keyboard.keymap(format, keymap.as_fd(), KEYMAP.len() as u32 + 1);
        let mut hands = Self {
            screen,
            queue,
            pointer,
            keyboard,
            start: Instant::now(),
            gestures: 0,
        };
        hands.queue.roundtrip(&mut Silent).unwrap();
        hands
    }

    pub fn perform(&mut self, gesture: Gesture) {
        self.send(gesture);
        sleep(match gesture {
            Gesture::Key(_, Key::Tab | Key::Enter | Key::Escape) => FOCUS_PAUSE,
            Gesture::Key(..) => KEY_PAUSE,
            _ => POINTER_PAUSE,
        });
    }

    pub fn send(&mut self, gesture: Gesture) {
        self.gestures += 1;
        let time = self.start.elapsed().as_millis() as u32;
        match gesture {
            Gesture::Point(at) => {
                let steps = POINTER_STEPS_PER_POINT;
                let (width, height) = self.screen.points;
                let (width, height) = (width * steps, height * steps);
                let at = at * steps as f32;
                let (x, y) = (at.x as u32, at.y as u32);
                self.pointer.motion_absolute(time, x, y, width, height);
                self.pointer.frame();
            }
            Gesture::Button(button, pressed) => {
                let code = match button {
                    PointerButton::Primary => 0x110,
                    PointerButton::Secondary => 0x111,
                    _ => 0x112,
                };
                let state = if pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                };
                self.pointer.button(time, code, state);
                self.pointer.frame();
            }
            Gesture::Key(modifiers, key) => self.press(time, modifiers, key),
        }
        self.queue.roundtrip(&mut Silent).unwrap();
    }

    fn press(&self, time: u32, modifiers: Modifiers, key: Key) {
        let code = key_code(key);
        let held = [
            (modifiers.shift, SHIFT_KEY, SHIFT),
            (modifiers.ctrl, CONTROL_KEY, CONTROL),
        ];
        let held = held.into_iter().find(|(is_held, ..)| *is_held);
        if let Some((_, key, mask)) = held {
            self.keyboard.key(time, key, 1);
            self.keyboard.modifiers(mask, 0, 0, 0);
        }
        self.keyboard.key(time, code, 1);
        self.keyboard.key(time, code, 0);
        if let Some((_, key, _)) = held {
            self.keyboard.key(time, key, 0);
            self.keyboard.modifiers(0, 0, 0, 0);
        }
    }
}

fn unlinked_file(path: &Path) -> File {
    fs::write(path, "").unwrap();
    let file = File::options().read(true).write(true).open(path).unwrap();
    fs::remove_file(path).unwrap();
    file
}

fn key_code(key: Key) -> u32 {
    match key {
        Key::Escape => 1,
        Key::Num1 => 2,
        Key::Num2 => 3,
        Key::Num3 => 4,
        Key::Num4 => 5,
        Key::Num5 => 6,
        Key::Num6 => 7,
        Key::Num7 => 8,
        Key::Num8 => 9,
        Key::Num9 => 10,
        Key::Num0 => 11,
        Key::Minus => 12,
        Key::Equals => 13,
        Key::Tab => 15,
        Key::W => 17,
        Key::E => 18,
        Key::R => 19,
        Key::T => 20,
        Key::Y => 21,
        Key::I => 23,
        Key::Enter => 28,
        Key::F => 33,
        Key::G => 34,
        Key::H => 35,
        Key::J => 36,
        Key::K => 37,
        Key::L => 38,
        Key::C => 46,
        Key::V => 47,
        Key::B => 48,
        Key::N => 49,
        Key::M => 50,
        Key::Space => 57,
        Key::F1 => 59,
        Key::F2 => 60,
        Key::F5 => 63,
        Key::F9 => 67,
        Key::F10 => 68,
        Key::F11 => 87,
        Key::ArrowUp => 103,
        Key::ArrowLeft => 105,
        Key::ArrowRight => 106,
        Key::ArrowDown => 108,
        other => panic!("no key code for {other:?}"),
    }
}
