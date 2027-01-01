#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window around the app.
use eframe::egui::{self, UserData, ViewportBuilder, ViewportCommand, vec2};
use soundpad::files::Paths;
use soundpad::gfx::{self, Gfx, View, ink};
use soundpad::studio::Studio;
use soundpad::ui::App;
use std::path::PathBuf;
use std::time::Duration;

struct Window {
    a: App,
    full: bool,
    shots: Option<Shots>,
}
/// Goes through the pages and saves a picture of each (`--shots FOLDER`), for the README.
struct Shots {
    dir: PathBuf,
    /// Page, track, and whether play mode is on.
    todo: Vec<(&'static str, usize, bool)>,
    wait: u32,
    name: String,
}
impl Shots {
    fn new(dir: PathBuf) -> Shots {
        let pages = ["CLIPS", "SONG", "NOTES", "PADS", "SOUND", "FX", "MIXER", "TAPE", "IDEAS", "SETUP"];
        let mut todo: Vec<_> = pages.iter().map(|p| (*p, 3, false)).collect();
        todo.extend([("NOTES", 0, false), ("SOUND", 0, false), ("PADS", 0, true), ("IDEAS", 0, false)]);
        todo.reverse();
        Shots { dir, todo, wait: 0, name: String::new() }
    }
    fn frame(&mut self, a: &mut App, ctx: &egui::Context) {
        let got = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = got {
            let _ = std::fs::create_dir_all(&self.dir);
            let f = self.dir.join(format!("{}.png", self.name));
            if let Err(e) = image::save_buffer(&f, i.as_raw(), i.width() as u32, i.height() as u32, image::ColorType::Rgba8) {
                eprintln!("{}: {e}", f.display());
            }
            self.wait = 0;
        }
        self.wait += 1;
        // as it looks with a gamepad
        (a.keys, a.input.pad) = (true, true);
        if self.wait == 1 {
            let Some((page, track, play)) = self.todo.pop() else { return a.quit = true };
            if !a.s.live.playing {
                a.s.scene(1);
            }
            a.pick_bus(track);
            a.goto(page);
            if a.play_mode != play {
                a.toggle_play_mode();
            }
            a.s.hush();
            self.name = format!("{}{}", page.to_lowercase(), if track == 0 { "-drums" } else { "" });
        } else if self.wait == 90 {
            a.s.hush();
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(UserData::default()));
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let r = ctx.content_rect();
        let v = View::fit(r);
        if let Some(s) = &mut self.shots {
            s.frame(&mut self.a, &ctx);
        }
        let moving = self.a.frame(&ctx, v);
        let p = ctx.layer_painter(egui::LayerId::background());
        p.rect_filled(r, 0.0, ink::BG);
        self.a.draw(&Gfx { p, v });
        if self.a.full.take().is_some() {
            self.full = !self.full;
            self.a.s.prefs.set("full", self.full);
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.full));
        }
        if self.a.quit {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if moving || ctx.input(|i| !i.events.is_empty()) {
            ctx.request_repaint();
        } else {
            // something may start by itself, such as a note from a gamepad or a background job
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        ink::BG.to_normalized_gamma_f32()
    }
    fn on_exit(&mut self) {
        self.a.s.close();
    }
}

fn main() -> eframe::Result {
    let (mut shots, mut file, mut size) = (None, None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(x) = args.next() {
        match x.to_str() {
            Some("--shots") => shots = args.next().map(|d| Shots::new(d.into())),
            Some("--size") => size = args.next().and_then(|s| s.to_str()?.split_once('x').and_then(|(w, h)| Some(vec2(w.parse().ok()?, h.parse().ok()?)))),
            Some(s) if s.starts_with('-') => {}
            _ => file = Some(PathBuf::from(x)),
        }
    }
    let studio = Studio::new(Paths::usual(), true);
    // a handheld has no use for a window with edges
    let full = size.is_none() && shots.is_none() && studio.prefs.flag("full", cfg!(windows) || soundpad::files::steamos() || soundpad::files::gaming_mode());
    let mut view = ViewportBuilder::default()
        .with_title("SoundPad")
        .with_app_id("app.soundpad")
        .with_inner_size(size.unwrap_or(vec2(1280.0, 800.0)))
        .with_min_inner_size([640.0, 400.0])
        .with_fullscreen(full);
    if let Ok(i) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        view = view.with_icon(i);
    }
    let options = eframe::NativeOptions { viewport: view, ..Default::default() };
    eframe::run_native(
        "SoundPad",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(gfx::fonts());
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let mut a = App::new(studio);
            a.input.listen(cc.egui_ctx.clone());
            if let Some(f) = file {
                a.s.open_bundle(&f);
            }
            Ok(Box::new(Window { a, full, shots }))
        }),
    )
}
