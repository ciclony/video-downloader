#![windows_subsystem = "windows"] // no console window on Windows

mod platform;
mod ytdlp;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, TextStyle, vec2};
use ytdlp::{AUDIO_FORMATS, Info, Job, Progress, SUB_LANGS, SUB_MODES, VIDEO_FORMATS};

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
    Folder(Option<PathBuf>),
}

/// Files saved by the last download and the error that stopped it, if any.
struct Outcome {
    files: Vec<String>,
    error: Option<String>,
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
    sub_mode: &'static str,
    sub_lang: &'static str,
    downloading: bool,
    progress: f32,
    progress_text: String,
    /// (current item, number of selected items) while a playlist downloads
    item: Option<(usize, usize)>,
    result: Option<Outcome>,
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
            sub_mode: SUB_MODES[0],
            sub_lang: SUB_LANGS[0].0,
            downloading: false,
            progress: 0.0,
            progress_text: String::new(),
            item: None,
            result: None,
            dest: ytdlp::load_dest(),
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
                Msg::Progress(Progress::Percent(p, text, item)) => {
                    (self.progress, self.progress_text) = (p, text);
                    if let (Some(i), Some((cur, _))) = (item, &mut self.item) {
                        *cur = i;
                    }
                }
                Msg::Progress(Progress::Done { files, error }) => {
                    self.downloading = false;
                    self.result = Some(Outcome { files, error });
                }
                Msg::Folder(Some(dir)) => {
                    ytdlp::save_dest(&dir);
                    self.dest = dir;
                }
                Msg::Folder(None) => {} // dialog cancelled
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

    /// Info of the link currently in the field, once loaded.
    fn current_info(&self) -> Option<&Info> {
        (self.info_url == self.url.trim()).then_some(self.info.as_ref()?.as_ref().ok()?)
    }

    /// Ready to download: info loaded and, for playlists, at least one video ticked.
    fn can_download(&self) -> bool {
        let selected = |i: &Info| {
            i.entries
                .as_ref()
                .is_none_or(|e| e.iter().any(|e| e.selected))
        };
        !self.downloading && self.bin().is_some() && self.current_info().is_some_and(selected)
    }

    fn start_download(&mut self, ctx: &egui::Context) {
        let Some(bin) = self.bin() else { return };
        let entries = self.current_info().and_then(|i| i.entries.as_ref());
        let picked: Option<Vec<String>> = entries.map(|e| {
            (1..)
                .zip(e)
                .filter(|(_, e)| e.selected)
                .map(|(i, _)| i.to_string())
                .collect()
        });
        self.item = picked.as_ref().map(|p| (1, p.len()));
        let job = Job {
            url: self.url.trim().to_string(),
            format: self.format,
            dest: self.dest.clone(),
            sub_mode: self.sub_mode,
            sub_lang: self.sub_lang,
            items: picked.map(|p| p.join(",")),
        };
        (
            self.downloading,
            self.progress,
            self.progress_text,
            self.result,
        ) = (true, 0.0, "Iniciando…".into(), None);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            ytdlp::download(&bin, &job, |p| {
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
                ui.add_space(12.0);
                ui.label(RichText::new("Legendas").color(MUTED));
                // subtitles only make sense next to a video file
                let is_video = VIDEO_FORMATS.contains(&self.format);
                ui.add_enabled_ui(is_video, |ui| self.subtitle_picker(ui));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Pasta").color(MUTED));
                if ui.button("Escolher pasta…").clicked() {
                    let start = self.dest.clone();
                    self.spawn(ui.ctx(), move || {
                        Msg::Folder(rfd::FileDialog::new().set_directory(start).pick_folder())
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ready = self.can_download();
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
                    ui.add(
                        egui::Label::new(RichText::new(self.dest.display().to_string()).size(13.0))
                            .truncate(),
                    )
                    .on_hover_text(self.dest.display().to_string());
                });
            });
        });
    }

    fn subtitle_picker(&mut self, ui: &mut egui::Ui) {
        egui::ComboBox::from_id_salt("sub_mode")
            .selected_text(self.sub_mode)
            .width(120.0)
            .show_ui(ui, |ui| {
                for m in SUB_MODES {
                    ui.selectable_value(&mut self.sub_mode, m, m);
                }
            });
        if self.sub_mode == SUB_MODES[0] {
            return;
        }
        let name = SUB_LANGS
            .iter()
            .find(|l| l.0 == self.sub_lang)
            .map_or("", |l| l.1);
        egui::ComboBox::from_id_salt("sub_lang")
            .selected_text(name)
            .width(110.0)
            .height(400.0)
            .show_ui(ui, |ui| {
                for (code, name) in SUB_LANGS {
                    ui.selectable_value(&mut self.sub_lang, code, name);
                }
            });
        // for a single video we know which languages exist
        if let Some(info) = self.current_info().filter(|i| i.entries.is_none()) {
            if info.has_sub(self.sub_mode, self.sub_lang) {
                ui.colored_label(Color32::from_rgb(110, 220, 140), "Disponível");
            } else {
                ui.colored_label(Color32::from_rgb(250, 200, 90), "Indisponível")
                    .on_hover_text(
                        "Este vídeo não tem legenda nesse idioma; o vídeo será baixado sem ela.",
                    );
            }
        }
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
                    let mut text = if self.progress >= 1.0 {
                        "Processando…".to_string()
                    } else {
                        format!("{:.0}%  ·  {}", self.progress * 100.0, self.progress_text)
                    };
                    if let Some((cur, total)) = self.item {
                        text = format!("Vídeo {cur} de {total}  ·  {text}");
                    }
                    ui.add(
                        egui::ProgressBar::new(self.progress)
                            .text(text)
                            .fill(ACCENT)
                            .desired_height(24.0),
                    );
                }
                Some(Outcome { files, error }) => {
                    if let Some(last) = files.last() {
                        let last = last.clone();
                        ui.horizontal(|ui| {
                            let msg = match files.len() {
                                1 => "Download concluído".to_string(),
                                n => format!("{n} arquivos baixados"),
                            };
                            ui.colored_label(Color32::from_rgb(110, 220, 140), msg);
                            if ui.button("Abrir pasta").clicked() {
                                ytdlp::reveal(&last);
                            }
                        });
                        ui.label(RichText::new(&last).size(12.0).color(MUTED));
                    }
                    if let Some(e) = error {
                        let prefix = if files.is_empty() {
                            "Erro"
                        } else {
                            "Alguns vídeos falharam"
                        };
                        ui.colored_label(Color32::LIGHT_RED, format!("{prefix}: {e}"));
                    }
                }
            });
        }
    }

    fn preview_card(&mut self, ui: &mut egui::Ui) {
        if self.info_url.is_empty() || self.info_url != self.url.trim() {
            return;
        }
        let platform = platform::detect(&self.info_url).name;
        card(ui, |ui| match &mut self.info {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Buscando informações do link…");
                });
            }
            Some(Err(e)) => {
                ui.colored_label(Color32::LIGHT_RED, e.as_str());
            }
            Some(Ok(info)) => {
                summary(ui, info, platform);
                if let Some(entries) = &mut info.entries {
                    ui.add_space(4.0);
                    playlist(ui, entries);
                }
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
                });
        });
        if self.about {
            self.about_modal(ui);
        }
    }
}

/// Small thumbnail on the left, title and details on the right.
fn summary(ui: &mut egui::Ui, info: &Info, platform: &str) {
    ui.horizontal_top(|ui| {
        if let Some(thumb) = &info.thumbnail {
            ui.add(
                egui::Image::from_uri(thumb)
                    .corner_radius(8)
                    .fit_to_exact_size(vec2(192.0, 108.0)),
            );
        }
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(&info.title).size(17.0).strong()).wrap());
            let count = info
                .entries
                .as_ref()
                .map(|e| format!("Playlist · {} vídeos", e.len()));
            let meta: Vec<&str> = [platform, &info.uploader, &info.duration]
                .into_iter()
                .chain(count.as_deref())
                .filter(|s| !s.is_empty())
                .collect();
            ui.label(RichText::new(meta.join("  ·  ")).color(MUTED));
            if info.entries.is_none() {
                let subs = if info.subs.is_empty() {
                    "nenhuma".into()
                } else {
                    info.subs.join(", ")
                };
                let auto = match info.auto_subs.len() {
                    0 => String::new(),
                    _ => "  ·  automáticas disponíveis".into(),
                };
                ui.label(
                    RichText::new(format!("Legendas: {subs}{auto}"))
                        .size(13.0)
                        .color(MUTED),
                );
            }
        });
    });
}

/// Playlist videos with a checkbox each.
fn playlist(ui: &mut egui::Ui, entries: &mut [ytdlp::Entry]) {
    let selected = entries.iter().filter(|e| e.selected).count();
    ui.horizontal(|ui| {
        if ui.button("Marcar todos").clicked() {
            entries.iter_mut().for_each(|e| e.selected = true);
        }
        if ui.button("Desmarcar todos").clicked() {
            entries.iter_mut().for_each(|e| e.selected = false);
        }
        ui.label(
            RichText::new(format!("{selected} de {} selecionados", entries.len())).color(MUTED),
        );
    });
    let row_h = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .auto_shrink([false, true])
        .show_rows(ui, row_h, entries.len(), |ui, range| {
            for i in range {
                let e = &mut entries[i];
                ui.horizontal(|ui| {
                    ui.checkbox(&mut e.selected, "");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(8.0);
                        ui.label(RichText::new(&e.duration).color(MUTED));
                        let title = egui::Label::new(format!("{}. {}", i + 1, e.title))
                            .truncate()
                            .sense(egui::Sense::click());
                        let title = ui
                            .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(title)
                            })
                            .inner;
                        if title.clicked() {
                            e.selected = !e.selected;
                        }
                    });
                });
            }
        });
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
        .with_inner_size([760.0, 720.0])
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
            .with_size([760.0, 720.0])
            .wgpu()
            .build_eframe(|cc| {
                let mut app = App::new(cc);
                app.url = "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into();
                app.dest = dest.clone();
                app.sub_mode = SUB_MODES[2];
                app
            });
        wait(&mut h, |a| {
            a.extractors.is_some() && matches!(a.info, Some(Ok(_)))
        });
        settle(&mut h); // thumbnail texture
        save(&mut h, "main");

        // playlist: list every video, untick all but the shortest (#84, ~1 min) and download it
        h.state_mut().url =
            "https://www.youtube.com/playlist?list=PLa1F2ddGya_8u-HEvmfCVuS_OImW8HaLd".into();
        wait(&mut h, |a| {
            a.current_info().is_some_and(|i| i.entries.is_some())
        });
        h.get_by_label("Desmarcar todos").click();
        settle(&mut h);
        fn entries(a: &mut App) -> &mut Vec<ytdlp::Entry> {
            a.info
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .entries
                .as_mut()
                .unwrap()
        }
        for i in [0, 2, 3] {
            entries(h.state_mut())[i].selected = true;
        }
        settle(&mut h);
        save(&mut h, "playlist");
        for e in entries(h.state_mut()).iter_mut() {
            e.selected = false;
        }
        entries(h.state_mut()).last_mut().unwrap().selected = true;
        h.state_mut().format = "MP3";
        settle(&mut h);
        h.get_by_label("Baixar").click();
        wait(&mut h, |a| a.result.is_some());
        let out = h.state().result.as_ref().unwrap();
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.files.len(), 1);
        assert!(
            out.files[0].contains("Blender Conference 2025"),
            "{}",
            out.files[0]
        );
        h.state_mut().format = "MP4";
        h.state_mut().url = "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into();
        h.state_mut().result = None;
        wait(&mut h, |a| a.current_info().is_some());
        settle(&mut h);

        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .next()
            .unwrap()
            .click();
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
        wait(&mut h, |a| a.current_info().is_some());
        settle(&mut h);
        h.get_by_label("Baixar").click();
        wait(&mut h, |a| a.result.is_some());
        settle(&mut h);
        save(&mut h, "download");
        let out = h.state().result.as_ref().unwrap();
        let path = &out.files[0];
        assert!(
            path.ends_with(".mp3") && std::path::Path::new(path).exists(),
            "{path}"
        );

        // video + automatic Portuguese subtitles (.srt next to it; YouTube may rate-limit
        // subtitle requests with HTTP 429, which yt-dlp -i turns into a warning)
        h.state_mut().format = "MP4";
        h.state_mut().sub_lang = "pt";
        h.state_mut().result = None;
        h.get_by_label("Baixar").click();
        wait(&mut h, |a| a.result.is_some());
        let out = h.state().result.as_ref().unwrap();
        assert!(out.error.is_none(), "{:?}", out.error);
        let video = std::path::Path::new(&out.files[0]);
        assert_eq!(video.extension().unwrap(), "mp4", "{video:?}");
    }
}
