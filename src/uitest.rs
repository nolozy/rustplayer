//! Scripted UI driver, compiled only with `--features uitest` (never in release builds).
//! `RUSTPLAYER_UITEST=<script>` feeds synthetic egui input, so tests need no real mouse,
//! keyboard focus or visible window. Results go to `RUSTPLAYER_UITEST_OUT` (a folder).

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Vec2};

use crate::app::RustPlayerApp;

pub struct Driver {
    steps: VecDeque<String>,
    pub until: Option<Instant>,
    out: PathBuf,
    pointer: Pos2,
    mods: Modifiers,
    release: Vec<Event>,
    pending_shot: Option<String>,
    start: Instant,
    hovered: Vec<egui::HoveredFile>,
}

fn parse_chord(s: &str) -> (Modifiers, Key) {
    let mut m = Modifiers::NONE;
    let mut key = Key::Space;
    for part in s.split('+') {
        match part {
            "Ctrl" => {
                m.ctrl = true;
                m.command = true;
            }
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            k => key = Key::from_name(k).unwrap_or_else(|| panic!("unknown key {k}")),
        }
    }
    (m, key)
}

impl Driver {
    pub fn from_env() -> Option<Self> {
        let script = std::fs::read_to_string(std::env::var_os("RUSTPLAYER_UITEST")?).ok()?;
        let out = PathBuf::from(std::env::var_os("RUSTPLAYER_UITEST_OUT")?);
        Some(Self {
            steps: script
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect(),
            until: None,
            out,
            pointer: Pos2::new(-10.0, -10.0),
            mods: Modifiers::NONE,
            release: Vec::new(),
            pending_shot: None,
            start: Instant::now(),
            hovered: Vec::new(),
        })
    }

    fn log(&self, line: &str) {
        let f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.out.join("log.txt"));
        if let Ok(mut f) = f {
            let _ = writeln!(f, "{line}");
        }
    }

    fn button(&self, pressed: bool) -> Event {
        Event::PointerButton {
            pos: self.pointer,
            button: PointerButton::Primary,
            pressed,
            modifiers: self.mods,
        }
    }

    /// Runs at most one step per UI pass; real time only passes during `wait`.
    pub fn feed(&mut self, app: &mut RustPlayerApp, ctx: &egui::Context, raw: &mut RawInput) {
        for ev in &raw.events {
            if let (Event::Screenshot { image, .. }, Some(name)) = (ev, self.pending_shot.as_ref())
            {
                let [w, h] = image.size;
                let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &image.pixels {
                    ppm.extend_from_slice(&[p.r(), p.g(), p.b()]);
                }
                let _ = std::fs::write(self.out.join(format!("{name}.ppm")), ppm);
                self.pending_shot = None;
            }
        }
        // Ignore whatever the user's real mouse / keyboard does to this window meanwhile.
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone | Event::MouseWheel { .. } | Event::Key { .. } | Event::Text(_)));
        raw.focused = true;
        raw.hovered_files = self.hovered.clone();
        raw.modifiers = self.mods;
        if !self.release.is_empty() {
            raw.events.append(&mut self.release);
            ctx.request_repaint();
            return;
        }
        if self.pending_shot.is_some() {
            ctx.request_repaint();
            return;
        }
        if let Some(t) = self.until {
            let now = Instant::now();
            if now < t {
                return; // `update` schedules the wake-up; egui drops requests made this early.
            }
            self.until = None;
        }
        self.mods = Modifiers::NONE;
        raw.modifiers = self.mods;
        let Some(step) = self.steps.pop_front() else {
            return;
        };
        ctx.request_repaint();
        let (cmd, arg) = step.split_once(' ').unwrap_or((&step, ""));
        let nums: Vec<f32> = arg.split(' ').filter_map(|v| v.parse().ok()).collect();
        let key = |key, pressed, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        match cmd {
            "wait" => self.until = Some(Instant::now() + Duration::from_millis(nums[0] as u64)),
            "key" => {
                let (m, k) = parse_chord(arg);
                self.mods = m;
                raw.modifiers = m;
                raw.events.push(key(k, true, m));
                if k == Key::Space && m == Modifiers::NONE {
                    raw.events.push(Event::Text(" ".into()));
                }
                self.release.push(key(k, false, m));
            }
            // Auto-repeat: the key goes down several times without being released.
            "hold" => {
                let (m, k) = parse_chord(arg);
                for _ in 0..4 {
                    raw.events.push(key(k, true, m));
                }
                self.release.push(key(k, false, m));
            }
            "text" => raw.events.push(Event::Text(arg.to_string())),
            "ime" => raw.events.push(match arg.split_once(' ') {
                Some(("preedit", s)) => Event::Ime(egui::ImeEvent::Preedit(s.to_string())),
                Some(("commit", s)) => Event::Ime(egui::ImeEvent::Commit(s.to_string())),
                _ if arg == "enable" => Event::Ime(egui::ImeEvent::Enabled),
                _ => Event::Ime(egui::ImeEvent::Disabled),
            }),
            "move" | "down" | "click" | "dblclick" => {
                self.pointer = Pos2::new(nums[0], nums[1]);
                raw.events.push(Event::PointerMoved(self.pointer));
                if cmd != "move" {
                    raw.events.push(self.button(true));
                }
                if cmd == "click" || cmd == "dblclick" {
                    self.release.push(self.button(false));
                }
                if cmd == "dblclick" {
                    self.steps.push_front(format!("click {} {}", nums[0], nums[1]));
                }
            }
            "up" => raw.events.push(self.button(false)),
            "gone" => raw.events.push(Event::PointerGone),
            "wheel" => raw.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, nums[0]),
                modifiers: Modifiers::NONE,
            }),
            "size" => ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                nums[0], nums[1],
            ))),
            "zoom" => ctx.set_zoom_factor(nums[0]),
            "shot" => {
                self.pending_shot = Some(arg.to_string());
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            "drop" => {
                raw.dropped_files = arg
                    .split('|')
                    .map(|p| egui::DroppedFile {
                        path: Some(PathBuf::from(p)),
                        ..Default::default()
                    })
                    .collect()
            }
            "hover" => {
                self.hovered = arg
                    .split('|')
                    .filter(|p| !p.is_empty())
                    .map(|p| egui::HoveredFile {
                        path: Some(PathBuf::from(p)),
                        ..Default::default()
                    })
                    .collect()
            }
            "state" => {
                let s = app.debug_state(ctx);
                self.log(&format!("{arg} {s}"));
            }
            // `clock <every ms> <count>`: log the playback clock repeatedly to time seeks.
            "clock" => {
                self.log(&format!("clock@{:?}:t {}", self.start.elapsed().as_millis(), app.debug_state(ctx)));
                if nums[1] > 1.0 {
                    self.steps.push_front(format!("clock {} {}", nums[0], nums[1] - 1.0));
                    self.steps.push_front(format!("wait {}", nums[0]));
                }
            }
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => app.debug_command(ctx, cmd, arg),
        }
    }
}
