//! Login/verification cookies for yt-dlp, kept as safe as a desktop app can:
//!
//! - at rest: `cookies.bin` encrypted with AES-256-GCM; the random key lives in the OS
//!   credential store (Windows Credential Manager / Secret Service on Linux), never on disk;
//! - in use: yt-dlp only reads a cookie *file*, so a temp copy readable only by the user is
//!   created for each yt-dlp run and deleted right after (leftovers are wiped at startup);
//! - from the browser: received through a pipe, never written in plain text.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use aes_gcm::aead::{Aead, Generate, Key, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};

use crate::ytdlp::data_dir;

const SERVICE: &str = "video-downloader";
const KEY_NAME: &str = "cookie-encryption-key";
const TEMP_PREFIX: &str = "cookies-tmp-";
/// Google sign-in that hands the session over to youtube.com afterwards.
pub const YOUTUBE_SIGNIN: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3D%252F";

fn store() -> PathBuf {
    data_dir().join("cookies.bin")
}

fn keyring() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, KEY_NAME).map_err(|e| e.to_string())
}

fn cipher(create: bool) -> Result<Aes256Gcm, String> {
    let entry = keyring()?;
    let key = match entry.get_secret() {
        Ok(k) => Key::<Aes256Gcm>::try_from(k.as_slice())
            .map_err(|_| "chave inválida no cofre".to_string())?,
        Err(keyring::Error::NoEntry) if create => {
            let k = Key::<Aes256Gcm>::generate();
            entry.set_secret(&k).map_err(|e| e.to_string())?;
            k
        }
        Err(e) => return Err(e.to_string()),
    };
    Ok(Aes256Gcm::new(&key))
}

/// Decrypted cookie jar, if one was saved.
pub fn load() -> Option<String> {
    let blob = std::fs::read(store()).ok()?;
    let (nonce, data) = blob.split_at_checked(12)?;
    let plain = cipher(false)
        .ok()?
        .decrypt(&Nonce::try_from(nonce).ok()?, data)
        .ok()?;
    String::from_utf8(plain).ok()
}

/// Encrypts and saves the jar. Fails when the OS has no credential store.
pub fn save(jar: &str) -> Result<(), String> {
    let nonce = Nonce::generate();
    let data = cipher(true)?
        .encrypt(&nonce, jar.as_bytes())
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(store(), [nonce.as_slice(), &data].concat()).map_err(|e| e.to_string())
}

/// Forgets every saved session: encrypted file and key.
pub fn clear() {
    let _ = std::fs::remove_file(store());
    if let Ok(entry) = keyring() {
        let _ = entry.delete_credential();
    }
}

/// Netscape lines keyed by (domain, path, name); later jars win.
pub fn merge(old: &str, new: &str) -> String {
    let mut map = BTreeMap::new();
    for line in old.lines().chain(new.lines()) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() == 7 {
            map.insert((f[0].trim_start_matches("#HttpOnly_"), f[2], f[5]), line);
        }
    }
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    for line in map.values() {
        out += line;
        out.push('\n');
    }
    out
}

/// Sites with a saved session, e.g. ["google.com", "youtube.com"].
pub fn sites(jar: &str) -> Vec<String> {
    let mut sites: Vec<String> = jar
        .lines()
        .filter_map(|l| l.split('\t').next())
        .filter(|d| !d.is_empty() && (!d.starts_with('#') || d.starts_with("#HttpOnly_")))
        .map(|d| {
            let d = d.trim_start_matches("#HttpOnly_").trim_start_matches('.');
            let parts: Vec<&str> = d.rsplitn(3, '.').collect();
            // shortcut: keeps the last two labels, so "bbc.co.uk" shows as "co.uk"; display only
            match parts.as_slice() {
                [tld, name, ..] => format!("{name}.{tld}"),
                _ => d.to_string(),
            }
        })
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

/// Plain-text copy of the jar for one yt-dlp run; deleted when dropped.
pub struct TempJar(PathBuf);

impl TempJar {
    pub fn new(jar: &str) -> std::io::Result<Self> {
        use std::io::Write;
        std::fs::create_dir_all(data_dir())?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = data_dir().join(format!("{TEMP_PREFIX}{}-{nanos}.txt", std::process::id()));
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600); // owner only (the data dir already is per-user on Windows)
        }
        opts.open(&path)?.write_all(jar.as_bytes())?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempJar {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Removes temp jars left behind by a crash.
pub fn wipe_leftovers() {
    for f in std::fs::read_dir(data_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        if f.file_name().to_string_lossy().starts_with(TEMP_PREFIX) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Opens the embedded browser at `url`, restoring the `saved` session, and returns its
/// cookies when the user closes it. Both jars travel through pipes, never argv or disk.
pub fn browse(url: &str, saved: &str) -> Result<String, String> {
    browse_with(
        std::env::current_exe().map_err(|e| e.to_string())?,
        url,
        saved,
    )
}

fn browse_with(exe: PathBuf, url: &str, saved: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut c = if cfg!(windows) {
        let mut c = Command::new(exe);
        c.arg("--browser");
        c
    } else {
        // separate binary on Linux, so the main app starts even without WebKitGTK
        Command::new(exe.with_file_name("video-downloader-browser"))
    };
    let mut child = c
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível abrir o navegador: {e}"))?;
    // dropping stdin after writing closes it, so the browser stops reading
    let _ = child
        .stdin
        .take()
        .map(|mut s| s.write_all(saved.as_bytes()));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let hint = if cfg!(windows) {
            ""
        } else {
            " (no Linux, instale o pacote libwebkit2gtk-4.1)"
        };
        return Err(format!("O navegador embutido falhou{hint}: {err}"));
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

/// Google login that never reached youtube.com (window closed on a Google page).
pub fn youtube_login_missing(jar: &str) -> bool {
    let has = |domain: &str, name: &str| {
        jar.lines().any(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            f.len() == 7
                && f[0]
                    .trim_start_matches("#HttpOnly_")
                    .trim_start_matches('.')
                    == domain
                && f[5] == name
        })
    };
    has("google.com", "SID") && !has("youtube.com", "SID") && !has("youtube.com", "LOGIN_INFO")
}

/// Errors that a logged-in / verified session can fix.
pub fn needs_login(error: &str) -> bool {
    let e = error.to_lowercase();
    [
        "sign in",
        "log in",
        "login",
        "logged",
        "cookies",
        "authenticat",
        "not a bot",
        "registered users",
        "account",
    ]
    .iter()
    .any(|k| e.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_newest_cookie_per_key() {
        let old = "# Netscape HTTP Cookie File\n.a.com\tTRUE\t/\tTRUE\t0\tSID\told\n.b.com\tTRUE\t/\tTRUE\t0\tX\t1\n";
        let new = "#HttpOnly_.a.com\tTRUE\t/\tTRUE\t0\tSID\tnew\n";
        let jar = merge(old, new);
        assert!(
            jar.contains("SID\tnew") && !jar.contains("SID\told") && jar.contains("X\t1"),
            "{jar}"
        );
        assert_eq!(sites(&jar), ["a.com", "b.com"]);
    }

    #[test]
    fn temp_jar_is_deleted_on_drop() {
        let jar = TempJar::new("x").unwrap();
        let path = jar.path().to_path_buf();
        assert!(path.exists());
        drop(jar);
        assert!(!path.exists());
    }

    #[test]
    fn detects_login_errors() {
        assert!(needs_login("Sign in to confirm you’re not a bot"));
        assert!(needs_login(
            "This video is only available for registered users. Use --cookies"
        ));
        assert!(!needs_login("Requested format is not available"));
    }

    #[test]
    fn spots_google_login_that_missed_youtube() {
        let google = ".google.com	TRUE	/	TRUE	0	SID	x
";
        let yt = "#HttpOnly_.youtube.com	TRUE	/	TRUE	0	LOGIN_INFO	x
";
        assert!(youtube_login_missing(google));
        assert!(!youtube_login_missing(&format!("{google}{yt}")));
        assert!(!youtube_login_missing("")); // no login at all is not this case
    }

    /// Reopens the browser with the saved session and saves what it returns, like the app's
    /// Contas button: `cargo test -- --ignored refresh_session` (close the window to finish)
    #[test]
    #[ignore = "opens the browser on the saved session"]
    fn refresh_session() {
        let old = load().expect("no saved session");
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/video-downloader.exe");
        let jar = merge(&old, &browse_with(app, YOUTUBE_SIGNIN, &old).unwrap());
        save(&jar).unwrap();
        assert!(
            !youtube_login_missing(&jar),
            "login still not on youtube.com"
        );
    }

    /// Uses the real OS credential store: `cargo test -- --ignored keyring_roundtrip`
    #[test]
    #[ignore = "touches the OS credential store"]
    fn keyring_roundtrip() {
        assert!(
            !store().exists(),
            "a real session is saved; not overwriting it"
        );
        let jar = "# Netscape HTTP Cookie File\n.a.com\tTRUE\t/\tTRUE\t0\tSID\tsecret\n";
        save(jar).unwrap();
        let on_disk = std::fs::read(store()).unwrap();
        assert!(
            !on_disk.windows(6).any(|w| w == b"secret"),
            "stored in plain text"
        );
        assert_eq!(load().as_deref(), Some(jar));
        clear();
        assert!(!store().exists() && load().is_none());
    }
}
