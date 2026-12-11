//! Thin wrapper around the yt-dlp (and ffmpeg) executables.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const YTDLP_URL: &str = if cfg!(windows) {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
} else {
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
};
const FFMPEG_URL: &str = "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

pub const VIDEO_FORMATS: [&str; 3] = ["MP4", "MKV", "WEBM"];
pub const AUDIO_FORMATS: [&str; 4] = ["MP3", "M4A", "OPUS", "WAV"];

pub struct Info {
    pub title: String,
    pub uploader: String,
    pub duration: String,
    pub thumbnail: Option<String>,
}

pub enum Progress {
    Percent(f32, String),
    Done(Result<String, String>),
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
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry
            .name()
            .map_err(|e| e.to_string())?
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_string();
        if name == "ffmpeg.exe" || name == "ffprobe.exe" {
            let mut out = std::fs::File::create(dir.join(name)).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    }
    let _ = std::fs::remove_file(zip_path);
    private_ffmpeg()
        .map(|_| ())
        .ok_or_else(|| "ffmpeg.exe não encontrado no pacote".into())
}

fn first_error(stderr: &str) -> String {
    stderr
        .lines()
        .find(|l| l.starts_with("ERROR"))
        .or_else(|| stderr.lines().rfind(|l| !l.trim().is_empty()))
        .unwrap_or("yt-dlp falhou")
        .trim_start_matches("ERROR: ")
        .to_string()
}

pub fn fetch_info(bin: &Path, url: &str) -> Result<Info, String> {
    let out = cmd(bin)
        .args(["-J", "--no-playlist", "--no-warnings", "--", url])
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
    })
}

fn fmt_duration(d: u64) -> String {
    if d >= 3600 {
        format!("{}:{:02}:{:02}", d / 3600, d / 60 % 60, d % 60)
    } else {
        format!("{}:{:02}", d / 60, d % 60)
    }
}

fn format_args(format: &str, ffmpeg: bool) -> Vec<String> {
    let lower = format.to_lowercase();
    let args: Vec<&str> = match format {
        "MP4" if !ffmpeg => vec!["-f", "b[ext=mp4]/b"], // no ffmpeg: single-file formats only
        "MP4" => vec![
            "-f",
            "bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b",
            "--merge-output-format",
            "mp4",
        ],
        "WEBM" => vec![
            "-f",
            "bv*[ext=webm]+ba[ext=webm]/b[ext=webm]",
            "--merge-output-format",
            "webm",
        ],
        "MKV" => vec![
            "-f",
            "bv*+ba/b",
            "--merge-output-format",
            "mkv",
            "--remux-video",
            "mkv",
        ],
        _ => vec!["-x", "--audio-format", &lower, "--audio-quality", "0"],
    };
    args.into_iter().map(String::from).collect()
}

/// Runs the download, streaming progress through `on_progress`.
pub fn download(
    bin: &Path,
    url: &str,
    format: &str,
    dest: &Path,
    mut on_progress: impl FnMut(Progress),
) {
    let mut c = cmd(bin);
    c.args(format_args(format, has_ffmpeg()));
    if let Some(dir) = private_ffmpeg() {
        c.arg("--ffmpeg-location").arg(dir);
    }
    c.args([
        "--no-playlist",
        "--newline",
        "--progress",
        "--color",
        "never",
        "--print",
        "after_move:filepath",
    ])
    .args([
        "--progress-template",
        "download:PROG %(progress._percent_str)s %(progress._speed_str)s %(progress._eta_str)s",
    ])
    .arg("-P")
    .arg(dest)
    .args(["-o", "%(title).150B [%(id)s].%(ext)s", "--", url])
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return on_progress(Progress::Done(Err(e.to_string()))),
    };
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let mut filepath = String::new();
    for line in BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
    {
        match parse_progress(&line) {
            Some((pct, detail)) => on_progress(Progress::Percent(pct, detail)),
            None if !line.trim().is_empty() => filepath = line.trim().to_string(),
            None => {}
        }
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    let stderr = err_thread.join().unwrap_or_default();
    on_progress(Progress::Done(if ok {
        Ok(filepath)
    } else {
        Err(first_error(&stderr))
    }));
}

fn parse_progress(line: &str) -> Option<(f32, String)> {
    let mut parts = line.strip_prefix("PROG")?.split_whitespace();
    let pct = parts.next()?.trim_end_matches('%').parse::<f32>().ok()? / 100.0;
    let speed = parts.next().unwrap_or_default();
    let eta = parts.next().unwrap_or_default();
    Some((pct, format!("{speed} · ETA {eta}")))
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
        let (p, d) = parse_progress("PROG  45.3% 2.10MiB/s 00:12").unwrap();
        assert!((p - 0.453).abs() < 1e-4);
        assert_eq!(d, "2.10MiB/s · ETA 00:12");
        assert!(parse_progress("C:\\file.mp4").is_none());
    }

    #[test]
    fn audio_formats_extract_audio() {
        assert_eq!(
            format_args("MP3", true)[..3],
            ["-x", "--audio-format", "mp3"]
        );
        assert_eq!(format_args("MP4", false), ["-f", "b[ext=mp4]/b"]);
    }
}
