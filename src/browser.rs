//! Embedded browser, run as a separate process (`--browser <url>` on Windows,
//! `video-downloader-browser <url>` on Linux), where the user passes a bot check or logs in.
//!
//! The session is private (incognito): the webview keeps nothing on disk. When the window
//! is closed, its cookies are written to stdout in Netscape format, read by the main app
//! through a pipe, so they never touch the disk in plain text.

use std::io::Write;

use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

pub fn run(url: &str) -> ! {
    // the URL comes from our own process, but only ever open web pages
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        eprintln!("URL inválida: {url}");
        std::process::exit(2);
    }
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Video Downloader · Faça a verificação ou o login e feche esta janela")
        .with_inner_size(tao::dpi::LogicalSize::new(1024.0, 760.0))
        .build(&event_loop)
        .expect("failed to open browser window");
    let builder = WebViewBuilder::new()
        .with_url(url)
        .with_incognito(true)
        // login pop-ups ("Sign in with Google"…) open in this same private window
        .with_new_window_req_handler(move |url, _| {
            let _ = proxy.send_event(url);
            wry::NewWindowResponse::Deny
        });

    #[cfg(not(target_os = "linux"))]
    let webview = builder.build(&window);
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().expect("no GTK container"))
    };
    let webview = webview.unwrap_or_else(|e| {
        eprintln!("Não foi possível abrir o navegador embutido: {e}");
        std::process::exit(1);
    });

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(url) => {
                let _ = webview.load_url(&url);
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let cookies = webview.cookies().unwrap_or_default();
                let mut out = std::io::stdout().lock();
                let _ = out.write_all(netscape(&cookies).as_bytes());
                let _ = out.flush();
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    })
}

/// Netscape cookies.txt, the format yt-dlp's `--cookies` reads.
fn netscape(cookies: &[wry::cookie::Cookie]) -> String {
    let mut s = String::from("# Netscape HTTP Cookie File\n");
    for c in cookies {
        let Some(domain) = c
            .domain()
            .map(|d| d.trim_start_matches('.'))
            .filter(|d| !d.is_empty())
        else {
            continue;
        };
        let prefix = if c.http_only().unwrap_or(false) {
            "#HttpOnly_"
        } else {
            ""
        };
        let secure = if c.secure().unwrap_or(false) {
            "TRUE"
        } else {
            "FALSE"
        };
        let expires = c
            .expires_datetime()
            .map_or(0, |t| t.unix_timestamp().max(0));
        let path = c.path().unwrap_or("/");
        s += &format!(
            "{prefix}.{domain}\tTRUE\t{path}\t{secure}\t{expires}\t{}\t{}\n",
            c.name(),
            c.value()
        );
    }
    s
}
