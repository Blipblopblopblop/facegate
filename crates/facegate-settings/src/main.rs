//! "Face Unlock": graphical setup for Facegate.
//!
//! Talks to `facegated` over its socket. Enrolment asks for the user's own
//! password through polkit (handled by the daemon); turning face unlock on or
//! off for login services runs `facegate-pam` through `pkexec`.

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, ColorImage, Pos2, RichText, Stroke, TextureHandle, TextureOptions, Vec2};
use facegate_core::ipc::{self, FaceInfo, Request, Response};

const ACCENT: Color32 = Color32::from_rgb(0x3d, 0xae, 0xe9);
const OK: Color32 = Color32::from_rgb(0x27, 0xae, 0x60);
const WARN: Color32 = Color32::from_rgb(0xf6, 0x74, 0x00);
const PAM_MARK: &str = "# added by facegate";

/// Login services the app can switch, with friendly names.
const SERVICES: [(&str, &str); 4] = [
    ("kde", "Lock screen"),
    ("plasmalogin", "Login screen (Plasma Login Manager)"),
    ("sddm", "Login screen (SDDM)"),
    ("sudo", "sudo in terminals"),
];

fn socket() -> &'static Path {
    Path::new(ipc::DEFAULT_SOCKET)
}

fn user() -> String {
    std::env::var("USER").unwrap_or_default()
}

/// Messages from worker threads to the UI.
enum Event {
    Status(Result<String, String>),
    Faces(Result<Vec<FaceInfo>, String>),
    Progress { done: usize, needed: usize, hint: String, preview: Option<ColorImage> },
    EnrollDone(Result<String, String>),
    TestDone(Result<String, String>),
    PamChanged(Result<(), String>),
}

enum Screen {
    Home,
    Enrolling { done: usize, needed: usize, hint: String, started: Instant },
    Finished { ok: bool, message: String },
}

struct App {
    tx: Sender<Event>,
    rx: Receiver<Event>,
    screen: Screen,
    status: Option<Result<String, String>>,
    faces: Option<Result<Vec<FaceInfo>, String>>,
    test: Option<Result<String, String>>,
    testing: bool,
    pam_busy: bool,
    pam_error: Option<String>,
    preview: Option<TextureHandle>,
    cancel: Arc<AtomicBool>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (tx, rx) = channel();
        let app = Self {
            tx,
            rx,
            screen: Screen::Home,
            status: None,
            faces: None,
            test: None,
            testing: false,
            pam_busy: false,
            pam_error: None,
            preview: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        app.refresh(&cc.egui_ctx);
        app
    }

    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce(&Sender<Event>) + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            job(&tx);
            ctx.request_repaint();
        });
    }

    fn refresh(&self, ctx: &egui::Context) {
        self.spawn(ctx, |tx| {
            let status = match ipc::call(socket(), &Request::Ping, Duration::from_secs(2)) {
                Ok(Response::Pong { version, .. }) => Ok(format!("Facegate {version} is running")),
                Ok(other) => Err(format!("unexpected reply {other:?}")),
                Err(_) => {
                    Err("The Facegate service is not running (systemctl enable --now facegated)".into())
                }
            };
            let _ = tx.send(Event::Status(status));
            let faces = match ipc::call(socket(), &Request::List { user: user() }, Duration::from_secs(2)) {
                Ok(Response::Faces { faces }) => Ok(faces),
                Ok(Response::Denied { reason } | Response::Error { reason }) => Err(reason),
                Ok(other) => Err(format!("unexpected reply {other:?}")),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Event::Faces(faces));
        });
    }

    fn start_enroll(&mut self, ctx: &egui::Context) {
        self.cancel.store(false, Ordering::SeqCst);
        self.preview = None;
        self.screen = Screen::Enrolling {
            done: 0,
            needed: 8,
            hint: "Confirm your password to continue".into(),
            started: Instant::now(),
        };
        let cancel = Arc::clone(&self.cancel);
        let ctx2 = ctx.clone();
        let label = match &self.faces {
            Some(Ok(f)) if !f.is_empty() => format!("look {}", f.len() + 1),
            _ => "default".into(),
        };
        self.spawn(ctx, move |tx| {
            let req = Request::Enroll { user: user(), label, preview: true };
            let r = ipc::call_stream(socket(), &req, Duration::from_secs(120), |p| {
                if let Response::Progress { done, needed, hint, preview } = p {
                    let image = preview.as_ref().and_then(|pv| {
                        pv.pixels()
                            .map(|px| ColorImage::from_gray([pv.width as usize, pv.height as usize], &px))
                    });
                    let _ = tx.send(Event::Progress {
                        done: *done,
                        needed: *needed,
                        hint: hint.clone(),
                        preview: image,
                    });
                    ctx2.request_repaint();
                }
                !cancel.load(Ordering::SeqCst)
            });
            let result = match r {
                Ok(Response::Enrolled { samples, .. }) => {
                    Ok(format!("Face unlock is set up ({samples} samples)."))
                }
                Ok(
                    Response::Error { reason }
                    | Response::Denied { reason }
                    | Response::Unavailable { reason },
                ) => Err(reason),
                Ok(other) => Err(format!("unexpected reply {other:?}")),
                Err(_) if cancel.load(Ordering::SeqCst) => Err("Cancelled.".into()),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Event::EnrollDone(result));
        });
    }

    fn start_test(&mut self, ctx: &egui::Context) {
        self.testing = true;
        self.test = None;
        self.spawn(ctx, |tx| {
            let started = Instant::now();
            let req = Request::Authenticate { user: user(), service: "facegate-settings".into() };
            let r = match ipc::call(socket(), &req, Duration::from_secs(15)) {
                Ok(Response::Success { similarity }) => Ok(format!(
                    "Recognised in {:.1} s (match {:.0}%)",
                    started.elapsed().as_secs_f32(),
                    similarity * 100.0
                )),
                Ok(
                    Response::Failure { reason }
                    | Response::Unavailable { reason }
                    | Response::Denied { reason },
                ) => Err(reason),
                Ok(Response::NotEnrolled) => Err("No face set up yet.".into()),
                Ok(other) => Err(format!("unexpected reply {other:?}")),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Event::TestDone(r));
        });
    }

    fn remove(&self, ctx: &egui::Context, id: Option<u32>) {
        self.spawn(ctx, move |tx| {
            let _ = ipc::call(socket(), &Request::Remove { user: user(), id }, Duration::from_secs(5));
            let faces = match ipc::call(socket(), &Request::List { user: user() }, Duration::from_secs(2)) {
                Ok(Response::Faces { faces }) => Ok(faces),
                Ok(other) => Err(format!("{other:?}")),
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(Event::Faces(faces));
        });
    }

    fn set_pam(&mut self, ctx: &egui::Context, service: &'static str, enable: bool) {
        self.pam_busy = true;
        self.pam_error = None;
        self.spawn(ctx, move |tx| {
            let verb = if enable { "enable" } else { "disable" };
            let r = std::process::Command::new("pkexec")
                .args(["/usr/bin/facegate-pam", verb, service])
                .output()
                .map_err(|e| format!("pkexec: {e}"))
                .and_then(|o| {
                    if o.status.success() {
                        Ok(())
                    } else {
                        Err(String::from_utf8_lossy(&o.stderr).trim().to_owned())
                    }
                });
            let _ = tx.send(Event::PamChanged(r));
        });
    }

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Event::Status(s) => self.status = Some(s),
                Event::Faces(f) => self.faces = Some(f),
                Event::Progress { done, needed, hint, preview } => {
                    if let Screen::Enrolling { done: d, needed: n, hint: h, .. } = &mut self.screen {
                        (*d, *n, *h) = (done, needed, hint);
                    }
                    if let Some(img) = preview {
                        match &mut self.preview {
                            Some(t) => t.set(img, TextureOptions::LINEAR),
                            None => {
                                self.preview = Some(ctx.load_texture("preview", img, TextureOptions::LINEAR))
                            }
                        }
                    }
                }
                Event::EnrollDone(r) => {
                    self.screen = Screen::Finished {
                        ok: r.is_ok(),
                        message: r.unwrap_or_else(|e| format!("Setup did not finish: {e}")),
                    };
                    self.refresh(ctx);
                }
                Event::TestDone(r) => {
                    self.testing = false;
                    self.test = Some(r);
                }
                Event::PamChanged(r) => {
                    self.pam_busy = false;
                    self.pam_error = r.err().filter(|e| !e.is_empty());
                }
            }
        }
    }

    fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.add_space(8.0);
        ui.label(RichText::new("Face Unlock").size(26.0).strong());
        ui.label(
            "Unlock your computer and confirm sudo by looking at the camera. Your password always works too.",
        );
        ui.add_space(8.0);
        match &self.status {
            None => ui.label("Checking the Facegate service…"),
            Some(Ok(s)) => ui.colored_label(OK, format!("● {s}")),
            Some(Err(e)) => ui.colored_label(WARN, format!("● {e}")),
        };
        ui.separator();

        ui.label(RichText::new("Your face").size(18.0).strong());
        let faces = self.faces.as_ref().and_then(|f| f.as_ref().ok()).cloned().unwrap_or_default();
        if let Some(Err(e)) = &self.faces {
            ui.colored_label(WARN, e);
        }
        if faces.is_empty() {
            ui.label("Face unlock is not set up yet.");
            ui.add_space(4.0);
            if ui
                .add_sized([220.0, 36.0], egui::Button::new(RichText::new("Set up face unlock").size(16.0)))
                .clicked()
            {
                self.start_enroll(ctx);
            }
        } else {
            let mut remove = None;
            for f in &faces {
                ui.horizontal(|ui| {
                    ui.label(format!("• {} ({} samples)", f.label, f.samples));
                    if ui.small_button("Remove").clicked() {
                        remove = Some(Some(f.id));
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("Add another look (glasses, hat…)").clicked() {
                    self.start_enroll(ctx);
                }
                if ui.button("Remove all").clicked() {
                    remove = Some(None);
                }
            });
            if let Some(id) = remove {
                self.remove(ctx, id);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let label = if self.testing { "Looking…" } else { "Try it" };
                if ui.add_enabled(!self.testing, egui::Button::new(label)).clicked() {
                    self.start_test(ctx);
                }
                match &self.test {
                    Some(Ok(m)) => {
                        ui.colored_label(OK, format!("✔ {m}"));
                    }
                    Some(Err(e)) => {
                        ui.colored_label(WARN, format!("✖ {e}"));
                    }
                    None => {}
                }
            });
        }
        ui.separator();

        ui.label(RichText::new("Use face unlock for").size(18.0).strong());
        for (service, name) in SERVICES {
            let vendor = Path::new("/usr/lib/pam.d").join(service);
            let etc = Path::new("/etc/pam.d").join(service);
            if !vendor.exists() && !etc.exists() {
                continue;
            }
            let mut on = std::fs::read_to_string(&etc).is_ok_and(|t| t.contains(PAM_MARK));
            let was = on;
            ui.add_enabled_ui(!self.pam_busy, |ui| ui.checkbox(&mut on, name));
            if on != was {
                self.set_pam(ctx, service, on);
            }
        }
        if let Some(e) = &self.pam_error {
            ui.colored_label(WARN, e);
        }
        ui.small("On the lock or login screen, look at the camera and press Enter with an empty password.");
        ui.separator();
        ui.small(
            "Privacy: your face is stored only on this computer, as numbers rather than a photo, \
             readable only by the system. Security: face unlock is checked against the camera's own \
             infrared light, so screens and videos are rejected, but it is weaker than a strong \
             password. A printed photo may not be rejected yet.",
        );
    }

    fn enrolling(&mut self, ui: &mut egui::Ui) {
        let Screen::Enrolling { done, needed, hint, started } = &self.screen else { return };
        let (done, needed, hint, started) = (*done, *needed, hint.clone(), *started);
        ui.vertical_centered(|ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("Setting up face unlock").size(22.0).strong());
            ui.add_space(12.0);
            let size = 260.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            let c = rect.center();
            let r = size / 2.0 - 14.0;
            painter.circle_filled(c, r, Color32::from_gray(25));
            if let Some(tex) = &self.preview {
                let mut mesh = egui::Mesh::with_texture(tex.id());
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: c,
                    uv: Pos2::new(0.5, 0.5),
                    color: Color32::WHITE,
                });
                let steps = 96;
                for i in 0..=steps {
                    let a = i as f32 / steps as f32 * TAU;
                    let (s, co) = a.sin_cos();
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: Pos2::new(c.x + co * r, c.y + s * r),
                        uv: Pos2::new(0.5 + 0.5 * co, 0.5 + 0.5 * s),
                        color: Color32::WHITE,
                    });
                    if i > 0 {
                        mesh.add_triangle(0, i as u32, i as u32 + 1);
                    }
                }
                painter.add(egui::Shape::mesh(mesh));
            } else {
                let t = started.elapsed().as_secs_f32();
                let a = t * 3.0;
                painter.circle_stroke(
                    Pos2::new(c.x + a.cos() * 30.0, c.y + a.sin() * 30.0),
                    8.0,
                    Stroke::new(3.0_f32, ACCENT),
                );
            }
            // Progress ring: one segment per sample.
            let ring = r + 8.0;
            let n = needed.max(1);
            for i in 0..n {
                let gap = 0.06;
                let a0 = i as f32 / n as f32 * TAU - TAU / 4.0 + gap;
                let a1 = (i + 1) as f32 / n as f32 * TAU - TAU / 4.0 - gap;
                let pts: Vec<Pos2> = (0..=16)
                    .map(|k| {
                        let a = a0 + (a1 - a0) * k as f32 / 16.0;
                        Pos2::new(c.x + a.cos() * ring, c.y + a.sin() * ring)
                    })
                    .collect();
                let color = if i < done { ACCENT } else { Color32::from_gray(70) };
                painter.add(egui::Shape::line(pts, Stroke::new(6.0_f32, color)));
            }
            ui.add_space(14.0);
            ui.label(RichText::new(hint).size(18.0));
            ui.label(format!("{done} of {needed}"));
            ui.add_space(10.0);
            if ui.button("Cancel").clicked() {
                self.cancel.store(true, Ordering::SeqCst);
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    fn finished(&mut self, ui: &mut egui::Ui) {
        let Screen::Finished { ok, message } = &self.screen else { return };
        let (ok, message) = (*ok, message.clone());
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            let (icon, color) = if ok { ("✔", OK) } else { ("✖", WARN) };
            ui.label(RichText::new(icon).size(72.0).color(color));
            ui.add_space(10.0);
            ui.label(RichText::new(message).size(18.0));
            if ok {
                ui.label("Lock your screen (Meta+L) and press Enter with an empty password to try it.");
            }
            ui.add_space(20.0);
            if ui.button("Done").clicked() {
                self.screen = Screen::Home;
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.screen {
                Screen::Home => self.home(ui, ctx),
                Screen::Enrolling { .. } => self.enrolling(ui),
                Screen::Finished { .. } => self.finished(ui),
            });
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([520.0, 660.0])
            .with_min_inner_size([420.0, 520.0])
            .with_title("Face Unlock")
            .with_app_id("io.github.blipblopblopblop.facegate.settings"),
        ..Default::default()
    };
    eframe::run_native("Face Unlock", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
