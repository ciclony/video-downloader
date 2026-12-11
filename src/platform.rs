//! Detects which platform a link belongs to, for the icon left of the URL field.

use eframe::egui::{Color32, ImageSource, include_image};

pub struct Platform {
    pub name: &'static str,
    pub color: Color32,
    pub icon: ImageSource<'static>,
}

/// (domains, name, brand color, icon)
fn table() -> [(
    &'static [&'static str],
    &'static str,
    Color32,
    ImageSource<'static>,
); 14] {
    [
        (
            &["youtube.com", "youtu.be", "youtube-nocookie.com"],
            "YouTube",
            Color32::from_rgb(255, 0, 0),
            include_image!("../assets/platforms/youtube.svg"),
        ),
        (
            &["instagram.com"],
            "Instagram",
            Color32::from_rgb(255, 0, 105),
            include_image!("../assets/platforms/instagram.svg"),
        ),
        (
            &["tiktok.com"],
            "TikTok",
            Color32::WHITE,
            include_image!("../assets/platforms/tiktok.svg"),
        ),
        (
            &["x.com", "twitter.com"],
            "X (Twitter)",
            Color32::WHITE,
            include_image!("../assets/platforms/x.svg"),
        ),
        (
            &["facebook.com", "fb.watch", "fb.com"],
            "Facebook",
            Color32::from_rgb(8, 102, 255),
            include_image!("../assets/platforms/facebook.svg"),
        ),
        (
            &["vimeo.com"],
            "Vimeo",
            Color32::from_rgb(26, 183, 234),
            include_image!("../assets/platforms/vimeo.svg"),
        ),
        (
            &["twitch.tv"],
            "Twitch",
            Color32::from_rgb(145, 70, 255),
            include_image!("../assets/platforms/twitch.svg"),
        ),
        (
            &["soundcloud.com"],
            "SoundCloud",
            Color32::from_rgb(255, 85, 0),
            include_image!("../assets/platforms/soundcloud.svg"),
        ),
        (
            &["reddit.com", "redd.it"],
            "Reddit",
            Color32::from_rgb(255, 69, 0),
            include_image!("../assets/platforms/reddit.svg"),
        ),
        (
            &["dailymotion.com", "dai.ly"],
            "Dailymotion",
            Color32::from_rgb(0, 102, 220),
            include_image!("../assets/platforms/dailymotion.svg"),
        ),
        (
            &["bilibili.com", "b23.tv"],
            "Bilibili",
            Color32::from_rgb(0, 161, 214),
            include_image!("../assets/platforms/bilibili.svg"),
        ),
        (
            &["kick.com"],
            "Kick",
            Color32::from_rgb(83, 252, 24),
            include_image!("../assets/platforms/kick.svg"),
        ),
        (
            &["pinterest.com", "pin.it"],
            "Pinterest",
            Color32::from_rgb(230, 0, 35),
            include_image!("../assets/platforms/pinterest.svg"),
        ),
        (
            &["bsky.app"],
            "Bluesky",
            Color32::from_rgb(17, 133, 254),
            include_image!("../assets/platforms/bluesky.svg"),
        ),
    ]
}

fn host(url: &str) -> String {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    host.split(':').next().unwrap_or_default().to_lowercase()
}

pub fn detect(url: &str) -> Platform {
    let host = host(url);
    table()
        .into_iter()
        .find(|(domains, ..)| {
            domains
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        })
        .map(|(_, name, color, icon)| Platform { name, color, icon })
        .unwrap_or(Platform {
            name: "Outro site",
            color: Color32::from_gray(160),
            icon: include_image!("../assets/platforms/generic.svg"),
        })
}

#[cfg(test)]
mod tests {
    use super::detect;

    #[test]
    fn detects_platforms() {
        assert_eq!(
            detect("https://www.youtube.com/watch?v=abc").name,
            "YouTube"
        );
        assert_eq!(detect("https://youtu.be/abc").name, "YouTube");
        assert_eq!(detect("https://m.tiktok.com/@a/video/1").name, "TikTok");
        assert_eq!(detect("twitter.com/a/status/1").name, "X (Twitter)");
        assert_eq!(detect("https://notyoutube.com/x").name, "Outro site");
        assert_eq!(detect("https://user@vimeo.com:443/1").name, "Vimeo");
    }
}
