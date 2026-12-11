//! Thin wrapper around the yt-dlp (and ffmpeg) executables.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::cookies::TempJar;

const YTDLP_URL: &str = if cfg!(windows) {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
} else {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
};
/// YouTube needs a JS runtime to solve its "n challenge" (else only images are listed).
const DENO_URL: &str = if cfg!(windows) {
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip"
} else {
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip"
};
const FFMPEG_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

pub const VIDEO_FORMATS: [&str; 3] = ["MP4", "MKV", "WEBM"];
pub const AUDIO_FORMATS: [&str; 4] = ["MP3", "M4A", "OPUS", "WAV"];

pub const SUB_MODES: [&str; 3] = ["Nenhuma", "Do vídeo", "Automáticas"];
pub const SUB_LANGS: [(&str, &str); 12] = [
    ("pt", "Português"),
    ("en", "Inglês"),
    ("es", "Espanhol"),
    ("fr", "Francês"),
    ("de", "Alemão"),
    ("it", "Italiano"),
    ("ja", "Japonês"),
    ("ko", "Coreano"),
    ("zh", "Chinês"),
    ("ru", "Russo"),
    ("ar", "Árabe"),
    ("hi", "Hindi"),
];

pub struct Entry {
    pub title: String,
    pub duration: String,
    pub url: String,
    /// Channel tab the video came from ("Videos", "Shorts"…), empty for plain playlists.
    pub section: String,
    pub selected: bool,
}

pub struct AudioTrack {
    pub code: String,
    pub label: String,
    pub original: bool,
}

pub struct Info {
    pub title: String,
    pub uploader: String,
    pub duration: String,
    pub thumbnail: Option<String>,
    /// Language codes of the uploader's own subtitles and of the automatic captions.
    pub subs: Vec<String>,
    pub auto_subs: Vec<String>,
    /// Audio languages offered (YouTube dubs, including automatic ones); empty if unknown.
    pub audio_tracks: Vec<AudioTrack>,
    /// `Some` when the link is a playlist or a channel, in listing order.
    pub entries: Option<Vec<Entry>>,
}

impl Info {
    pub fn has_sub(&self, mode: &str, lang: &str) -> bool {
        if mode != SUB_MODES[1] {
            // automatic captions get machine-translated into any language on demand
            return !self.auto_subs.is_empty();
        }
        self.subs
            .iter()
            .any(|c| c == lang || c.starts_with(&format!("{lang}-")))
    }
}

pub struct Job {
    pub url: String,
    pub format: &'static str,
    /// Audio language code to prefer ("" = original track).
    pub audio: String,
    pub dest: PathBuf,
    pub sub_mode: &'static str,
    pub sub_lang: &'static str,
    /// Playlist/channel title and the URLs of the ticked videos; `None` for a single video.
    pub list: Option<(String, Vec<String>)>,
    /// Saved login/verification cookies (Netscape format), if any.
    pub cookies: Option<String>,
}

pub enum Progress {
    /// percent, "speed · ETA"
    Percent(f32, String),
    /// a new video of the list started
    Next,
    Done {
        files: Vec<String>,
        error: Option<String>,
        /// videos whose subtitles the site refused (e.g. YouTube HTTP 429)
        sub_failures: usize,
    },
}

/// App-private folder where yt-dlp/ffmpeg get installed when not found on the system.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/share"));
    base.join("video-downloader")
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub fn downloads_dir() -> PathBuf {
    home().join("Downloads")
}

/// Command that never flashes a console window on Windows.
fn cmd(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn runs(bin: impl AsRef<std::ffi::OsStr>, arg: &str) -> bool {
    cmd(bin)
        .arg(arg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = dest.with_extension("part");
    let mut body = ureq::get(url)
        .call()
        .map_err(|e| e.to_string())?
        .into_body();
    let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut body.as_reader(), &mut file).map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// Finds yt-dlp (next to the app, on PATH, or in the data dir), downloading it if needed.
pub fn ensure_ytdlp() -> Result<PathBuf, String> {
    let name = format!("yt-dlp{EXE}");
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|e| Some(e.parent()?.join(&name)))
        && p.exists()
    {
        return Ok(p);
    }
    if runs(&name, "--version") {
        return Ok(PathBuf::from(name));
    }
    let p = data_dir().join(&name);
    if p.exists() {
        // Sites change often; keep our private copy fresh.
        let _ = cmd(&p)
            .arg("-U")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        download_file(YTDLP_URL, &p)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(p)
}

/// Directory holding our own ffmpeg, if one was installed through the app.
fn private_ffmpeg() -> Option<PathBuf> {
    let dir = data_dir().join("ffmpeg");
    dir.join(format!("ffmpeg{EXE}")).exists().then_some(dir)
}

pub fn has_ffmpeg() -> bool {
    private_ffmpeg().is_some() || runs("ffmpeg", "-version")
}

/// Windows only: fetch the ffmpeg build recommended by yt-dlp and keep ffmpeg/ffprobe.
pub fn install_ffmpeg() -> Result<(), String> {
    let dir = data_dir().join("ffmpeg");
    let zip_path = data_dir().join("ffmpeg.zip");
    download_file(FFMPEG_URL, &zip_path)?;
    unzip(&zip_path, &dir, &["ffmpeg.exe", "ffprobe.exe"])?;
    private_ffmpeg()
        .map(|_| ())
        .ok_or_else(|| "ffmpeg.exe não encontrado no pacote".into())
}

/// Extracts the named files (from any folder in the zip) into `dir`, then deletes the zip.
fn unzip(zip_path: &Path, dir: &Path, names: &[&str]) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry
            .name()
            .map_err(|e| e.to_string())?
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        if names.contains(&name.as_str()) {
            let path = dir.join(&name);
            let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    let _ = std::fs::remove_file(zip_path);
    Ok(())
}

/// Where the app keeps its own Deno (downloaded on first run unless one is on PATH).
fn private_deno() -> PathBuf {
    data_dir().join("deno").join(format!("deno{EXE}"))
}

/// Makes sure yt-dlp has a JS runtime; failures only cost YouTube formats, so they are ignored.
pub fn ensure_deno() {
    if private_deno().exists() || runs("deno", "--version") {
        return;
    }
    let zip_path = data_dir().join("deno.zip");
    let _ = download_file(DENO_URL, &zip_path).and_then(|_| {
        unzip(
            &zip_path,
            &data_dir().join("deno"),
            &[&format!("deno{EXE}")],
        )
    });
}

/// Points yt-dlp at our Deno (yt-dlp finds one on PATH by itself).
fn js_runtime(c: &mut Command) {
    let deno = private_deno();
    if deno.exists() {
        c.arg("--js-runtimes")
            .arg(format!("deno:{}", deno.display()));
    }
}

fn first_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().collect();
    let Some(i) = lines.iter().position(|l| l.starts_with("ERROR")) else {
        return lines
            .iter()
            .rfind(|l| !l.trim().is_empty())
            .unwrap_or(&"yt-dlp falhou")
            .to_string();
    };
    let msg = lines[i].trim_start_matches("ERROR: ");
    // errors like "[Errno 22] …" don't say which video; name the last one started
    let url = lines[..i]
        .iter()
        .rev()
        .find_map(|l| l.split_once("Extracting URL: ").map(|(_, u)| u.trim()));
    match url {
        Some(u) if !msg.starts_with('[') || msg.starts_with("[Errno") => format!("{msg} ({u})"),
        _ => msg.to_string(),
    }
}

/// Adds `--cookies` when there is a saved session; the returned temp file must outlive the run.
fn with_cookies(c: &mut Command, jar: Option<&str>) -> Result<Option<TempJar>, String> {
    let Some(jar) = jar else { return Ok(None) };
    let tmp =
        TempJar::new(jar).map_err(|e| format!("Não foi possível usar a sessão salva: {e}"))?;
    c.arg("--cookies").arg(tmp.path());
    Ok(Some(tmp))
}

pub fn fetch_info(bin: &Path, url: &str, jar: Option<&str>) -> Result<Info, String> {
    let mut c = cmd(bin);
    let _tmp = with_cookies(&mut c, jar)?;
    js_runtime(&mut c);
    let out = c
        .args([
            "-J",
            "--flat-playlist",
            "--no-warnings",
            "--encoding",
            "utf-8",
        ])
        .args(["--", url])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(first_error(&String::from_utf8_lossy(&out.stderr)));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let thumbnail = v["thumbnail"]
        .as_str()
        .or_else(|| v["thumbnails"].as_array()?.last()?["url"].as_str())
        .map(String::from);
    Ok(Info {
        title: s("title"),
        uploader: if s("uploader").is_empty() {
            s("channel")
        } else {
            s("uploader")
        },
        duration: v["duration"]
            .as_f64()
            .map(|d| fmt_duration(d as u64))
            .unwrap_or_default(),
        thumbnail,
        subs: keys(&v["subtitles"]),
        auto_subs: keys(&v["automatic_captions"]),
        audio_tracks: audio_tracks(&v["formats"]),
        entries: (v["_type"] == "playlist").then(|| {
            let mut out = Vec::new();
            collect_entries(&v["entries"], &s("title"), "", &mut out);
            out
        }),
    })
}

/// Flattens a playlist. Channels come back as nested playlists (one per tab: Videos, Shorts…).
fn collect_entries(list: &serde_json::Value, parent: &str, section: &str, out: &mut Vec<Entry>) {
    for e in list.as_array().into_iter().flatten() {
        let title = e["title"].as_str().unwrap_or_default();
        if e["entries"].is_array() {
            let tab = title.strip_prefix(&format!("{parent} - ")).unwrap_or(title);
            collect_entries(&e["entries"], parent, tab, out);
            continue;
        }
        out.push(Entry {
            title: if title.is_empty() {
                "(sem título)".into()
            } else {
                title.into()
            },
            duration: e["duration"]
                .as_f64()
                .map(|d| fmt_duration(d as u64))
                .unwrap_or_default(),
            url: e["url"]
                .as_str()
                .or(e["webpage_url"].as_str())
                .unwrap_or_default()
                .into(),
            section: section.into(),
            selected: true,
        });
    }
}

/// One entry per audio language, original first.
fn audio_tracks(formats: &serde_json::Value) -> Vec<AudioTrack> {
    let mut tracks: Vec<AudioTrack> = Vec::new();
    for f in formats.as_array().into_iter().flatten() {
        let audio_only = f["vcodec"] == "none" && f["acodec"] != "none";
        let Some(code) = f["language"].as_str().filter(|_| audio_only) else {
            continue;
        };
        // notes look like "Portuguese, low" (English name) or "हिन्दी - dubbed" (native script,
        // which the UI font may lack), so the English one wins
        let note = f["format_note"].as_str().unwrap_or(code);
        let label = note.split([',', '-']).next().unwrap_or(code).trim();
        let original = f["language_preference"].as_i64() == Some(10);
        match tracks.iter_mut().find(|t| t.code == code) {
            Some(t) => {
                t.original |= original;
                if note.contains(',') && !label.is_empty() {
                    t.label = label.into();
                }
            }
            None => tracks.push(AudioTrack {
                code: code.into(),
                label: if label.is_empty() {
                    code.into()
                } else {
                    label.into()
                },
                original,
            }),
        }
    }
    for t in &mut tracks {
        if let Some((c, name)) = SUB_LANGS
            .iter()
            .find(|(c, _)| t.code == *c || t.code.starts_with(&format!("{c}-")))
        {
            t.label = if t.code == *c {
                name.to_string()
            } else {
                format!("{name} ({})", t.code)
            };
        }
    }
    tracks.sort_by_key(|t| (!t.original, t.label.to_lowercase()));
    tracks
}

/// Folder name for a playlist: no characters Windows/Linux reject, `%` escaped for yt-dlp.
fn folder_name(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        "Playlist".into()
    } else {
        clean.replace('%', "%%")
    }
}

fn keys(v: &serde_json::Value) -> Vec<String> {
    v.as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

fn fmt_duration(d: u64) -> String {
    if d >= 3600 {
        format!("{}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60)
    } else {
        format!("{}:{:02}", d / 60, d % 60)
    }
}

/// `audio` = language code to prefer ("" = original); the selectors fall back to the
/// original track when a video has no such dub.
fn format_args(format: &str, audio: &str, ffmpeg: bool) -> Vec<String> {
    let l = if audio.is_empty() {
        String::new()
    } else {
        format!("[language^={audio}]")
    };
    // video files keep the original track too ({O}): original first, the dub second
    let dub = |chain: &str| {
        if l.is_empty() {
            String::new()
        } else {
            chain
                .replace("{L}", &format!("{l}[format_note!*=original]"))
                .replace("{O}", "[format_note*=original]")
        }
    };
    let lower = format.to_lowercase();
    let (selector, extra): (String, Vec<&str>) = match format {
        "MP4" if !ffmpeg => ("b[ext=mp4]/b".into(), vec![]), // no ffmpeg: single-file formats only
        "MP4" => (
            dub("bv*[ext=mp4]+ba[ext=m4a]{O}+ba[ext=m4a]{L}/bv*+ba{O}+ba{L}/")
                + "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b",
            vec!["--merge-output-format", "mp4"],
        ),
        "WEBM" => (
            dub("bv*[ext=webm]+ba[ext=webm]{O}+ba[ext=webm]{L}/")
                + "bv*[ext=webm]+ba[ext=webm]/b[ext=webm]",
            vec!["--merge-output-format", "webm"],
        ),
        "MKV" => (
            dub("bv*+ba{O}+ba{L}/") + "bv*+ba/b",
            vec!["--merge-output-format", "mkv", "--remux-video", "mkv"],
        ),
        _ => (
            (if l.is_empty() {
                String::new()
            } else {
                format!("ba{l}/")
            }) + "ba/b",
            vec!["-x", "--audio-format", &lower, "--audio-quality", "0"],
        ),
    };
    let mut args = vec!["-f".to_string(), selector];
    if !l.is_empty() && extra.contains(&"--merge-output-format") {
        // the dub track gets its language and plays by default; when the video has no such
        // dub there is no second track and ffmpeg ignores these
        let lang: String = audio
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        args.extend([
            "--audio-multistreams".into(),
            "--postprocessor-args".into(),
            format!(
                "Merger+ffmpeg_o:-metadata:s:a:1 language={lang} -disposition:a:0 0 -disposition:a:1 default"
            ),
        ]);
    }
    args.extend(extra.into_iter().map(String::from));
    args
}

fn job_args(job: &Job, ffmpeg: bool) -> Vec<String> {
    let mut args = format_args(job.format, &job.audio, ffmpeg);
    let is_video = VIDEO_FORMATS.contains(&job.format);
    if is_video && job.sub_mode != SUB_MODES[0] {
        let flag = if job.sub_mode == SUB_MODES[1] {
            "--write-subs"
        } else {
            "--write-auto-subs"
        };
        // "pt", "pt-BR" or an automatic translation such as "pt-en"; not "pt-PT-en" (one request per track)
        let langs = format!("{}(-[A-Za-z0-9]+)?", job.sub_lang);
        args.extend([flag.into(), "--sub-langs".into(), langs]);
        if ffmpeg {
            // embed as a track the player can toggle; webm only takes WebVTT.
            // no-keep-subs: drop the loose subtitle file once it is inside the video
            let sub = if job.format == "WEBM" { "vtt" } else { "srt" };
            args.extend(
                [
                    "--convert-subs",
                    sub,
                    "--embed-subs",
                    "--compat-options",
                    "no-keep-subs",
                ]
                .map(String::from),
            );
        }
        if job.list.is_some() {
            // yt-dlp downloads one video at a time; also pause before each subtitle request,
            // YouTube answers HTTP 429 to bursts of them
            args.extend(["--sleep-subtitles", "5"].map(String::from));
        }
    }
    let name = "%(title).150B [%(id)s].%(ext)s";
    match &job.list {
        // playlists/channels go to a sub-folder named after them
        Some((title, _)) => args.extend(["-o".into(), format!("{}/{name}", folder_name(title))]),
        None => args.extend(["--no-playlist".into(), "-o".into(), name.into()]),
    }
    // -i: an unavailable playlist video or a failed subtitle must not stop the download
    args.push("-i".into());
    args
}

/// Runs the download, streaming progress through `on_progress`.
pub fn download(bin: &Path, job: &Job, mut on_progress: impl FnMut(Progress)) {
    let mut c = cmd(bin);
    c.args(job_args(job, has_ffmpeg()));
    let _tmp = match with_cookies(&mut c, job.cookies.as_deref()) {
        Ok(tmp) => tmp,
        Err(error) => {
            return on_progress(Progress::Done {
                files: vec![],
                error: Some(error),
                sub_failures: 0,
            });
        }
    };
    // a batch file: thousands of URLs would overflow the Windows command line
    if let Some((_, urls)) = &job.list {
        let batch = data_dir().join("batch.txt");
        if let Err(e) = std::fs::create_dir_all(data_dir())
            .and_then(|_| std::fs::write(&batch, urls.join("\n")))
        {
            let error = Some(format!("Não foi possível criar a lista de vídeos: {e}"));
            return on_progress(Progress::Done {
                files: vec![],
                error,
                sub_failures: 0,
            });
        }
        c.arg("-a").arg(batch);
    }
    if let Some(dir) = private_ffmpeg() {
        c.arg("--ffmpeg-location").arg(dir);
    }
    js_runtime(&mut c);
    c.args([
        "--encoding",
        "utf-8", // the Windows default (cp1252) mangles paths like "POV： You’re"
        "--newline",
        "--progress",
        "--color",
        "never",
        "--print",
        // a bare word would be read as a field name (and print "NA")
        "before_dl:NEXT|%(id)s",
        "--print",
        "after_move:FILE|%(filepath)s",
    ])
    .args([
        "--progress-template",
        "download:PROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
    ])
    .arg("-P")
    .arg(&job.dest)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    if job.list.is_none() {
        c.args(["--", &job.url]); // last: anything after "--" is read as a URL
    }

    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => {
            return on_progress(Progress::Done {
                files: vec![],
                error: Some(e.to_string()),
                sub_failures: 0,
            });
        }
    };
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut files = Vec::new();
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        match parse_progress(&line) {
            Some((pct, detail)) => on_progress(Progress::Percent(pct, detail)),
            None if line.starts_with("NEXT|") => on_progress(Progress::Next),
            None => {
                // "NA": yt-dlp prints that for an empty field
                if let Some(f) = line.trim().strip_prefix("FILE|").filter(|f| *f != "NA") {
                    files.push(f.to_string());
                }
            }
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    let stderr = err_thread.join().unwrap_or_default();
    let error = (!ok).then(|| first_error(&stderr));
    let sub_failures = stderr.matches("Unable to download video subtitles").count();
    on_progress(Progress::Done {
        files,
        error,
        sub_failures,
    });
}

fn parse_progress(line: &str) -> Option<(f32, String)> {
    let mut parts = line.strip_prefix("PROG|")?.split('|').map(str::trim);
    let pct = parts.next()?.trim_end_matches('%').parse::<f32>().ok()? / 100.0;
    let speed = parts.next().unwrap_or_default();
    let eta = parts.next().unwrap_or_default();
    Some((pct, format!("{speed} · ETA {eta}")))
}

/// Remembered download folder (set through the folder picker).
fn dest_file() -> PathBuf {
    data_dir().join("download_dir.txt")
}

pub fn load_dest() -> PathBuf {
    std::fs::read_to_string(dest_file())
        .map(|s| PathBuf::from(s.trim()))
        .ok()
        .filter(|p| p.is_dir())
        .unwrap_or_else(downloads_dir)
}

pub fn save_dest(dir: &Path) {
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(dest_file(), dir.to_string_lossy().as_bytes());
}

/// Site names yt-dlp supports, deduplicated (sub-extractors like "youtube:tab" collapse to "youtube").
pub fn list_extractors(bin: &Path) -> Vec<String> {
    let out = cmd(bin)
        .arg("--list-extractors")
        .output()
        .map(|o| o.stdout)
        .unwrap_or_default();
    let mut names: Vec<String> = String::from_utf8_lossy(&out)
        .lines()
        .map(|l| l.split(':').next().unwrap_or(l).trim().to_string())
        .filter(|n| !n.is_empty() && n != "generic")
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

pub fn reveal(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("explorer")
            .raw_arg(format!("/select,\"{path}\""))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let dir = Path::new(path).parent().unwrap_or(Path::new("."));
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_lines() {
        let (p, d) = parse_progress("PROG|  45.3%|2.10MiB/s|00:12").unwrap();
        assert!((p - 0.453).abs() < 1e-4);
        assert_eq!(d, "2.10MiB/s · ETA 00:12");
        let (_, d) = parse_progress("PROG|10.0%|Unknown B/s|Unknown").unwrap();
        assert_eq!(d, "Unknown B/s · ETA Unknown");
        assert!(parse_progress("C:\\file.mp4").is_none());
    }

    #[test]
    fn errors_name_the_video() {
        let log = "[youtube] Extracting URL: https://y/a
ERROR: [Errno 22] Invalid argument
";
        assert_eq!(
            first_error(log),
            "[Errno 22] Invalid argument (https://y/a)"
        );
        let log = "[youtube] Extracting URL: https://y/a
ERROR: [youtube] a: Video unavailable
";
        assert_eq!(first_error(log), "[youtube] a: Video unavailable");
    }

    #[test]
    fn format_selectors() {
        assert_eq!(
            format_args("MP3", "", true)[..4],
            ["-f", "ba/b", "-x", "--audio-format"]
        );
        assert_eq!(format_args("MP4", "pt", false), ["-f", "b[ext=mp4]/b"]);
        // the dub comes first and the original rides along; without a dub, the original only
        assert_eq!(
            format_args("MKV", "pt", true)[1..3],
            [
                "bv*+ba[format_note*=original]+ba[language^=pt][format_note!*=original]/bv*+ba/b",
                "--audio-multistreams"
            ]
        );
        assert_eq!(
            format_args("MKV", "", true)[1..3],
            ["bv*+ba/b", "--merge-output-format"]
        );
        assert_eq!(format_args("MP3", "pt", true)[1], "ba[language^=pt]/ba/b");
    }

    #[test]
    fn job_args_cover_subtitles_and_lists() {
        let mut job = Job {
            url: String::new(),
            format: "MP4",
            audio: String::new(),
            dest: PathBuf::new(),
            sub_mode: SUB_MODES[2],
            sub_lang: "pt",
            list: Some(("Canal: 100% \"bom\"".into(), vec![])),
            cookies: None,
        };
        let a = job_args(&job, true).join(" ");
        assert!(
            a.contains(
                r"--write-auto-subs --sub-langs pt(-[A-Za-z0-9]+)? --convert-subs srt --embed-subs"
            ),
            "{a}"
        );
        assert!(a.contains("--sleep-subtitles 5"), "{a}");
        assert!(a.contains("-o Canal_ 100%% _bom_/%(title)"), "{a}");
        job.format = "MP3"; // audio: never subtitles
        job.list = None;
        let a = job_args(&job, true).join(" ");
        assert!(!a.contains("subs") && a.contains("--no-playlist"), "{a}");
    }

    #[test]
    fn channel_tabs_are_flattened() {
        let v = serde_json::json!([
            {"title": "Ch - Videos", "entries": [
                {"title": "A", "url": "https://y/a", "duration": 61.0},
                {"title": "B", "url": "https://y/b"}
            ]},
            {"title": "Ch - Shorts", "entries": [{"title": "C", "url": "https://y/c"}]}
        ]);
        let mut out = Vec::new();
        collect_entries(&v, "Ch", "", &mut out);
        let got: Vec<_> = out
            .iter()
            .map(|e| (e.title.as_str(), e.section.as_str(), e.url.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("A", "Videos", "https://y/a"),
                ("B", "Videos", "https://y/b"),
                ("C", "Shorts", "https://y/c")
            ]
        );
        assert_eq!(out[0].duration, "1:01");
    }

    #[test]
    fn audio_tracks_one_per_language_original_first() {
        let f = serde_json::json!([
            {"vcodec": "none", "acodec": "mp4a", "language": "pt", "format_note": "Português - dubbed"},
            {"vcodec": "none", "acodec": "mp4a", "language": "pt", "format_note": "Portuguese, low"},
            {"vcodec": "none", "acodec": "opus", "language": "en-US", "language_preference": 10, "format_note": "American English - original (original)"},
            {"vcodec": "none", "acodec": "mp4a", "language": "ta", "format_note": "தமிழ் - dubbed"},
            {"vcodec": "none", "acodec": "mp4a", "language": "ta", "format_note": "Tamil, low"},
            {"vcodec": "avc1", "acodec": "none", "language": "fr"}
        ]);
        let t = audio_tracks(&f);
        let got: Vec<_> = t
            .iter()
            .map(|t| (t.code.as_str(), t.label.as_str(), t.original))
            .collect();
        assert_eq!(
            got,
            [
                ("en-US", "Inglês (en-US)", true),
                ("pt", "Português", false),
                ("ta", "Tamil", false)
            ]
        );
    }
}

/// Live check against YouTube with the saved session: `cargo test -- --ignored dub_selection`
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore = "needs network + a saved session"]
    fn dub_selection() {
        let bin = ensure_ytdlp().unwrap();
        ensure_deno();
        let jar = crate::cookies::load();
        let url = "https://www.youtube.com/watch?v=0e3GPea1Tyg"; // has YouTube dubs
        let info = fetch_info(&bin, url, jar.as_deref()).unwrap();
        assert!(
            info.audio_tracks.iter().any(|t| t.code == "pt"),
            "no pt dub listed"
        );
        assert!(info.audio_tracks.first().is_some_and(|t| t.original));

        let mut c = cmd(&bin);
        let _tmp = with_cookies(&mut c, jar.as_deref()).unwrap();
        js_runtime(&mut c);
        let out = c
            .args(format_args("MP4", "pt", true))
            .args([
                "--no-warnings",
                "--print",
                "%(requested_formats.2.language)s|%(requested_formats.1.format_note)s",
                "--",
                url,
            ])
            .output()
            .unwrap();
        let chosen = String::from_utf8_lossy(&out.stdout);
        // original kept as the first track, the dub second
        let (dub, original) = chosen.trim().split_once('|').unwrap();
        assert!(
            dub == "pt" && original.contains("original"),
            "picked: {chosen}"
        );
    }
}
