//! Linux: the embedded browser as its own binary, so the main app does not link WebKitGTK
//! and still starts on systems without it. (Windows runs `video-downloader --browser`.)
#![windows_subsystem = "windows"]

#[path = "../browser.rs"]
mod browser;

fn main() {
    browser::run(&std::env::args().nth(1).unwrap_or_default());
}
