#![windows_subsystem = "windows"] // no console window on Windows

mod platform;
mod ytdlp;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, TextStyle, vec2};
use ytdlp::{AUDIO_FORMATS, Info, Progress, VIDEO_FORMATS};

const ACCENT: Color32 = Color32::from_rgb(124, 92, 255);
const CARD: Color32 = Color32::from_rgb(24, 24, 36);
const MUTED: Color32 = Color32::from_rgb(150, 150, 175);
const GITHUB: &str = "https://github.com/ciclony";

enum Msg {
    Ready(Result<PathBuf, String>, bool),
    Info(String, Result<Info, String>),
    Progress(Progress),
    Extractors(Vec<String>),
    Ffmpeg(Result<(), String>),
}

struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ytdlp: Option<Result<PathBuf, String>>,
    ffmpeg: bool,
    ffmpeg_busy: bool,
    ffmpeg_error: Option<String>,
    url: String,
    last_edit: f64,
    info_url: String,
    info: Option<Result<Info, String>>,
    format: &'static str,
    downloading: bool,
    progress: f32,
    progress_text: String,
    result: Option<Result<String, String>>,
    dest: PathBuf,
    about: bool,
    extractors: Option<Vec<String>>,
    filter: String,
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let app = Self {
            tx,
            rx,
            ytdlp: None,
            ffmpeg: true,
            ffmpeg_busy: false,
            ffmpeg_error: None,
            url: std::env::args().nth(1).unwrap_or_default(), // allows "video-downloader <link>"
            last_edit: 0.0,
            info_url: String::new(),
            info: None,
            format: "MP4",
            downloading: false,
            progress: 0.0,
            progress_text: String::new(),
            result: None,
            dest: ytdlp::downloads_dir(),
            about: false,
            extractors: None,
            filter: String::new(),
        };
        app.spawn(&cc.egui_ctx, || {
            Msg::Ready(ytdlp::ensure_ytdlp(), ytdlp::has_ffmpeg())
        });
        app
    }

    /// Runs `job` on a worker thread and wakes the UI when it reports back.
    fn spawn(&self, ctx: &egui::Context, job: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job());
            ctx.request_repaint();
        });
    }

    fn bin(&self) -> Option<PathBuf> {
        self.ytdlp.as_ref()?.as_ref().ok().cloned()
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Ready(res, ffmpeg) => {
                    self.ffmpeg = ffmpeg;
                    if let Ok(bin) = &res {
                        let bin = bin.clone();
                        self.spawn(ctx, move || Msg::Extractors(ytdlp::list_extractors(&bin)));
                    }
                    self.ytdlp = Some(res);
                }
                Msg::Info(url, res) if url == self.info_url => self.info = Some(res),
                Msg::Info(..) => {} // stale answer for a link that was since edited
                Msg::Progress(Progress::Percent(p, text)) => {
                    (self.progress, self.progress_text) = (p, text)
                }
                Msg::Progress(Progress::Done(res)) => {
                    (self.downloading, self.result) = (false, Some(res))
                }
                Msg::Extractors(list) => self.extractors = Some(list),
                Msg::Ffmpeg(res) => {
                    self.ffmpeg_busy = false;
                    self.ffmpeg = res.is_ok();
                    self.ffmpeg_error = res.err();
                }
            }
        }
    }

    /// Fetches title/thumbnail once the user stops typing for half a second.
    fn maybe_fetch_info(&mut self, ctx: &egui::Context) {
        let url = self.url.trim().to_string();
        let Some(bin) = self.bin() else { return };
        if url.is_empty() || !url.contains('.') || url == self.info_url {
            return;
        }
        let wait = 0.5 - (ctx.input(|i| i.time) - self.last_edit);
        if wait > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
            return;
        }
        self.info_url = url.clone();
        self.info = None;
        self.spawn(ctx, move || {
            Msg::Info(url.clone(), ytdlp::fetch_info(&bin, &url))
        });
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let Some(bin) = self.bin() else { return };
        let (url, format, dest) = (self.url.trim().to_string(), self.format, self.dest.clone());
        (
            self.downloading,
            self.progress,
            self.progress_text,
            self.result,
        ) = (true, 0.0, "Iniciando…".into(), None);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            ytdlp::download(&bin, &url, format, &dest, |p| {
                let _ = tx.send(Msg::Progress(p));
                ctx.request_repaint();
            })
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::Image::new(egui::include_image!("../assets/icon.png"))
                    .fit_to_exact_size(vec2(36.0, 36.0)),
            );
            ui.vertical(|ui| {
                ui.add_space(-2.0);
                ui.label(RichText::new("Video Downloader").size(22.0).strong());
                ui.label(
                    RichText::new("Baixe vídeos e áudios de milhares de sites")
                        .size(13.0)
                        .color(MUTED),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let icon = egui::Image::new(egui::include_image!("../assets/ui/info.svg"))
                    .fit_to_exact_size(vec2(16.0, 16.0));
                if ui
                    .add(egui::Button::image_and_text(icon, "Sobre"))
                    .clicked()
                {
                    self.about = true;
                }
            });
        });
    }

    fn input_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(RichText::new("Link do vídeo").color(MUTED));
            ui.horizontal(|ui| {
                let p = platform::detect(&self.url);
                let color = if self.url.trim().is_empty() {
                    MUTED
                } else {
                    p.color
                };
                egui::Frame::new()
                    .fill(Color32::from_rgb(36, 36, 54))
                    .corner_radius(8)
                    .inner_margin(7)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Image::new(p.icon)
                                .tint(color)
                                .fit_to_exact_size(vec2(22.0, 22.0)),
                        )
                        .on_hover_text(p.name);
                    });
                let edit = egui::TextEdit::singleline(&mut self.url)
                    .hint_text("Cole o link aqui (Ctrl+V)…")
                    .font(FontId::proportional(16.0))
                    .margin(vec2(10.0, 9.0))
                    .desired_width(f32::INFINITY);
                if ui.add(edit).changed() {
                    self.last_edit = ui.input(|i| i.time);
                    self.result = None;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Formato").color(MUTED));
                egui::ComboBox::from_id_salt("format")
                    .selected_text(self.format)
                    .width(110.0)
                    .height(400.0)
                    .show_ui(ui, |ui| {
                        ui.label(RichText::new("Vídeo").small().color(MUTED));
                        for f in VIDEO_FORMATS {
                            ui.selectable_value(&mut self.format, f, f);
                        }
                        ui.separator();
                        ui.label(RichText::new("Áudio").small().color(MUTED));
                        for f in AUDIO_FORMATS {
                            ui.selectable_value(&mut self.format, f, f);
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ready =
                        self.bin().is_some() && !self.downloading && !self.url.trim().is_empty();
                    let icon = egui::Image::new(egui::include_image!("../assets/ui/download.svg"))
                        .fit_to_exact_size(vec2(18.0, 18.0));
                    let btn = egui::Button::image_and_text(
                        icon,
                        RichText::new("Baixar")
                            .size(16.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT)
                    .min_size(vec2(130.0, 38.0));
                    if ui.add_enabled(ready, btn).clicked() {
                        self.start_download(ui.ctx());
                    }
                });
            });
        });
    }

    fn status_card(&mut self, ui: &mut egui::Ui) {
        match &self.ytdlp {
            None => {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Preparando yt-dlp (o primeiro uso baixa o executável)…");
                    });
                });
                return;
            }
            Some(Err(e)) => {
                let e = e.clone();
                card(ui, |ui| {
                    ui.colored_label(
                        Color32::LIGHT_RED,
                        format!("Não foi possível obter o yt-dlp: {e}"),
                    );
                });
                return;
            }
            Some(Ok(_)) => {}
        }
        if !self.ffmpeg {
            card(ui, |ui| {
                ui.colored_label(
                    Color32::from_rgb(250, 200, 90),
                    "ffmpeg não encontrado: necessário para áudio (MP3, M4A…), MKV/WEBM e vídeo em alta qualidade.",
                );
                if cfg!(windows) {
                    ui.horizontal(|ui| {
                        if self.ffmpeg_busy {
                            ui.spinner();
                            ui.label("Baixando ffmpeg (~200 MB)…");
                        } else if ui.button("Instalar ffmpeg automaticamente").clicked() {
                            self.ffmpeg_busy = true;
                            self.spawn(ui.ctx(), || Msg::Ffmpeg(ytdlp::install_ffmpeg()));
                        }
                    });
                    if let Some(e) = &self.ffmpeg_error {
                        ui.colored_label(Color32::LIGHT_RED, e);
                    }
                } else {
                    ui.label(
                        RichText::new(
                            "Instale pelo gerenciador de pacotes, ex.: sudo apt install ffmpeg",
                        )
                        .color(MUTED),
                    );
                }
            });
        }
        if self.downloading || self.result.is_some() {
            card(ui, |ui| match &self.result {
                None => {
                    let text = if self.progress >= 1.0 {
                        "Processando…".to_string()
                    } else {
                        format!("{:.0}%  ·  {}", self.progress * 100.0, self.progress_text)
                    };
                    ui.add(
                        egui::ProgressBar::new(self.progress)
                            .text(text)
                            .fill(ACCENT)
                            .desired_height(24.0),
                    );
                }
                Some(Ok(path)) => {
                    let path = path.clone();
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(110, 220, 140), "Download concluído");
                        if ui.button("Abrir pasta").clicked() {
                            ytdlp::reveal(&path);
                        }
                    });
                    ui.label(RichText::new(path).size(12.0).color(MUTED));
                }
                Some(Err(e)) => {
                    ui.colored_label(Color32::LIGHT_RED, format!("Erro: {e}"));
                }
            });
        }
    }

    fn preview_card(&mut self, ui: &mut egui::Ui) {
        if self.info_url.is_empty() || self.info_url != self.url.trim() {
            return;
        }
        card(ui, |ui| match &self.info {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Buscando informações do vídeo…");
                });
            }
            Some(Err(e)) => {
                ui.colored_label(Color32::LIGHT_RED, e);
            }
            Some(Ok(info)) => {
                if let Some(thumb) = &info.thumbnail {
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Image::from_uri(thumb)
                                .corner_radius(10)
                                .max_height(260.0)
                                .max_width(ui.available_width())
                                .maintain_aspect_ratio(true),
                        );
                    });
                    ui.add_space(4.0);
                }
                ui.label(RichText::new(&info.title).size(17.0).strong());
                let meta: Vec<&str> = [
                    platform::detect(&self.info_url).name,
                    &info.uploader,
                    &info.duration,
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
                ui.label(RichText::new(meta.join("  ·  ")).color(MUTED));
            }
        });
    }

    fn about_modal(&mut self, ui: &mut egui::Ui) {
        let modal = egui::Modal::new(egui::Id::unique("about")).show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::Image::new(egui::include_image!("../assets/icon.png"))
                        .fit_to_exact_size(vec2(48.0, 48.0)),
                );
                ui.vertical(|ui| {
                    ui.label(RichText::new("Video Downloader").size(20.0).strong());
                    ui.label(
                        RichText::new(format!("Versão {}", env!("CARGO_PKG_VERSION"))).color(MUTED),
                    );
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("Baseado no");
                ui.hyperlink_to("yt-dlp", "https://github.com/yt-dlp/yt-dlp");
                ui.label("(fork do youtube-dl), software livre sob licença Unlicense.");
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label("Feito por");
                ui.hyperlink_to(RichText::new("ciclony").strong(), GITHUB);
                ui.label("·");
                ui.hyperlink_to(
                    format!("{} github.com/ciclony", egui::special_emojis::GITHUB),
                    GITHUB,
                );
            });
            ui.separator();
            match &self.extractors {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Carregando plataformas suportadas…");
                    });
                }
                Some(list) => {
                    ui.label(
                        RichText::new(format!("Plataformas suportadas ({})", list.len())).strong(),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("Filtrar…")
                            .desired_width(f32::INFINITY),
                    );
                    let filter = self.filter.to_lowercase();
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for name in list.iter().filter(|n| n.to_lowercase().contains(&filter)) {
                                ui.label(name);
                            }
                        });
                }
            }
            ui.add_space(6.0);
            ui.vertical_centered(|ui| {
                if ui.button("Fechar").clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.about = false;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_messages(&ctx);
        self.maybe_fetch_info(&ctx);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    self.header(ui);
                    ui.add_space(10.0);
                    self.input_card(ui);
                    self.status_card(ui);
                    self.preview_card(ui);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Salvando em: {}", self.dest.display()))
                            .size(12.0)
                            .color(MUTED),
                    );
                });
        });
        if self.about {
            self.about_modal(ui);
        }
    }
}

fn card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
    ui.add_space(8.0);
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        let v = &mut s.visuals;
        v.panel_fill = Color32::from_rgb(15, 15, 23);
        v.window_fill = CARD;
        v.extreme_bg_color = Color32::from_rgb(32, 32, 48);
        v.hyperlink_color = Color32::from_rgb(167, 139, 250);
        v.selection.bg_fill = ACCENT;
        v.window_corner_radius = CornerRadius::same(16);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
        }
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(40, 40, 60);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(55, 55, 82);
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 7.0);
        s.spacing.interact_size.y = 30.0;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0));
    });
}

fn main() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Video Downloader")
        .with_app_id("video-downloader")
        .with_inner_size([720.0, 680.0])
        .with_min_inner_size([520.0, 480.0])
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap(),
        );
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Video Downloader",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

/// Regenerates the README screenshots (needs network + GPU):
/// `cargo test --release -- --ignored screenshots`
#[cfg(test)]
mod screenshots {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn wait(h: &mut Harness<App>, done: impl Fn(&App) -> bool) {
        for _ in 0..1200 {
            h.step();
            if done(h.state()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("timed out");
    }

    fn settle(h: &mut Harness<App>) {
        for _ in 0..30 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    fn save(h: &mut Harness<App>, name: &str) {
        h.render()
            .unwrap()
            .save(format!("docs/{name}.png"))
            .unwrap();
    }

    #[test]
    #[ignore = "needs network + GPU"]
    fn screenshots() {
        let dest = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("Downloads");
        let mut h = Harness::builder()
            .with_size([720.0, 660.0])
            .wgpu()
            .build_eframe(|cc| {
                let mut app = App::new(cc);
                app.url = "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into();
                app.dest = dest.clone();
                app
            });
        wait(&mut h, |a| {
            a.extractors.is_some() && matches!(a.info, Some(Ok(_)))
        });
        settle(&mut h); // thumbnail texture
        save(&mut h, "main");

        h.get_by_role(egui::accesskit::Role::ComboBox).click();
        settle(&mut h);
        save(&mut h, "formats");
        h.key_press(egui::Key::Escape);
        settle(&mut h);

        h.get_by_label("Sobre").click();
        settle(&mut h);
        save(&mut h, "about");
        h.get_by_label("Fechar").click();
        settle(&mut h);

        h.state_mut().url = "https://www.youtube.com/watch?v=jNQXAC9IVRw".into();
        h.state_mut().format = "MP3";
        wait(&mut h, |a| {
            a.info_url == a.url && matches!(a.info, Some(Ok(_)))
        });
        settle(&mut h);
        h.get_by_label("Baixar").click();
        wait(&mut h, |a| a.result.is_some());
        settle(&mut h);
        save(&mut h, "download");
        let path = h.state().result.clone().unwrap().unwrap();
        assert!(
            path.ends_with(".mp3") && std::path::Path::new(&path).exists(),
            "{path}"
        );
    }
}
