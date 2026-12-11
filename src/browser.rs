//! Embedded browser, run as a separate process (`--browser <url>` on Windows,
//! `video-downloader-browser <url>` on Linux), where the user passes a bot check or logs in.
//!
//! The session is private (incognito): the webview keeps nothing on disk. The saved session
//! (if any) arrives on stdin and, when the window is closed, the cookies leave on stdout, both
//! in Netscape format through pipes, so they never touch the disk or the command line.

use std::io::{Read, Write};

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
    let mut saved = String::new();
    let _ = std::io::stdin().read_to_string(&mut saved);
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Video Downloader · Faça a verificação ou o login e feche esta janela")
        .with_inner_size(tao::dpi::LogicalSize::new(1024.0, 760.0))
        .build(&event_loop)
        .expect("failed to open browser window");
    // starts blank: the saved session is restored before the real page loads
    let builder = WebViewBuilder::new()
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
    for cookie in parse_netscape(&saved) {
        let _ = webview.set_cookie(&cookie);
    }
    let _ = webview.load_url(url);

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

/// Inverse of [`netscape`], to restore a saved session.
fn parse_netscape(jar: &str) -> Vec<wry::cookie::Cookie<'static>> {
    use wry::cookie::{Cookie, time::OffsetDateTime};
    jar.lines()
        .filter_map(|line| {
            let (http_only, line) = match line.strip_prefix("#HttpOnly_") {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let f: Vec<&str> = line.split('\t').collect();
            let [domain, _, path, secure, expires, name, value] = f[..] else {
                return None;
            };
            let mut c = Cookie::build((name.to_string(), value.to_string()))
                .domain(domain.to_string())
                .path(path.to_string())
                .secure(secure == "TRUE")
                .http_only(http_only);
            if let Some(t) = expires
                .parse()
                .ok()
                .filter(|t| *t > 0)
                .and_then(|t| OffsetDateTime::from_unix_timestamp(t).ok())
            {
                c = c.expires(t);
            }
            Some(c.build())
        })
        .collect()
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
