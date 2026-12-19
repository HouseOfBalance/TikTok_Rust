mod dock;
mod hooks;
mod jni;
mod preferences;
mod settings;
mod spen;

#[cfg(test)]
mod tests;

pub(crate) const SPEEDS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
pub(crate) const AUTO_SCROLL_SECS: [u32; 5] = [0, 10, 15, 25, 40];
pub(crate) const BOTTOM_LIFTS: [u32; 3] = [10, 17, 24];
pub(crate) const GLASS_STYLES: [&str; 3] = ["Crystal", "Balanced", "Frosted"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpenAction {
    Next,
    Prev,
    Profile,
    Like,
    Pause,
    ToggleAutoScroll,
    ClearMode,
    Off,
}

impl SpenAction {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Next,
            1 => Self::Prev,
            2 => Self::Profile,
            3 => Self::Like,
            4 => Self::Pause,
            5 => Self::ToggleAutoScroll,
            7 => Self::ClearMode,
            _ => Self::Off,
        }
    }

    pub(crate) fn as_u8(self) -> u8 {
        match self {
            Self::Next => 0,
            Self::Prev => 1,
            Self::Profile => 2,
            Self::Like => 3,
            Self::Pause => 4,
            Self::ToggleAutoScroll => 5,
            Self::Off => 6,
            Self::ClearMode => 7,
        }
    }

    pub(crate) fn next_cycle(self) -> Self {
        match self {
            Self::Next => Self::Prev,
            Self::Prev => Self::Profile,
            Self::Profile => Self::Like,
            Self::Like => Self::Pause,
            Self::Pause => Self::ToggleAutoScroll,
            Self::ToggleAutoScroll => Self::ClearMode,
            Self::ClearMode => Self::Off,
            Self::Off => Self::Next,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Next => "Next video",
            Self::Prev => "Previous video",
            Self::Profile => "Creator profile",
            Self::Like => "Double-tap like",
            Self::Pause => "Pause / Play",
            Self::ToggleAutoScroll => "Toggle Auto-Scroll",
            Self::ClearMode => "Toggle Clear Mode",
            Self::Off => "Disabled",
        }
    }
}

pub(crate) fn speed_label(speed: f32) -> &'static str {
    if (speed - 1.25).abs() < 0.05 {
        "1.25x"
    } else if (speed - 1.5).abs() < 0.05 {
        "1.5x"
    } else if (speed - 2.0).abs() < 0.05 {
        "2.0x"
    } else {
        "1.0x"
    }
}

fn sanitize(mut input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    while let Some(index) = input.find("http") {
        out.push_str(&input[..index]);
        input = &input[index..];
        if !input.starts_with("http://") && !input.starts_with("https://") {
            out.push_str("http");
            input = &input[4..];
            continue;
        }
        let end = input
            .find(|c: char| c.is_ascii_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(input.len());
        let link = &input[..end];
        let fragment = link.find('#').unwrap_or(end);
        let query = link[..fragment].find('?').unwrap_or(fragment);
        out.push_str(&link[..query]);
        out.push_str(&link[fragment..]);
        input = &input[end..];
    }
    out.push_str(input);
    out
}

fn parse_range(text: &str) -> Option<(i64, i64)> {
    let (min, max) = text.split_once('-')?;
    let min = min.parse().ok()?;
    let max = max.parse().ok()?;
    (0 <= min && min <= max).then_some((min, max))
}

fn parse_keywords(text: &str) -> Vec<String> {
    text.split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn valid_path(path: &str) -> bool {
    let Some((root, tail)) = path.split_once('/') else {
        return false;
    };
    matches!(root, "DCIM" | "Movies" | "Pictures")
        && !tail.contains(|c: char| c.is_control() || c == '\\')
        && tail
            .split('/')
            .all(|s| !matches!(s.trim(), "" | "." | ".."))
}

#[derive(Default)]
struct Config {
    feed: bool,
    share: bool,
    download: bool,
    spen: bool,
    ui: bool,
}

impl Config {
    fn parse(asset: &str) -> Self {
        let get = |name: &str| {
            asset
                .lines()
                .filter_map(|s| s.split_once('='))
                .find(|(key, _)| *key == name)
                .is_some_and(|(_, s)| s == "1")
        };
        Self {
            feed: get("feed"),
            share: get("share"),
            download: get("download"),
            spen: get("spen"),
            ui: get("ui"),
        }
    }
}

#[derive(Clone, Default)]
struct Filters {
    ads: bool,
    live: bool,
    story: bool,
    image: bool,
    shop: bool,
    views: Option<(i64, i64)>,
    likes: Option<(i64, i64)>,
    duration: Option<(i64, i64)>,
    keywords: Vec<String>,
}

impl Filters {
    fn any_active(&self) -> bool {
        self.ads
            || self.live
            || self.story
            || self.image
            || self.shop
            || self.views.is_some()
            || self.likes.is_some()
            || self.duration.is_some()
            || !self.keywords.is_empty()
    }

    fn rejects(
        &self,
        mut flag: impl FnMut(&std::ffi::CStr) -> bool,
        counts: impl FnOnce() -> Option<(i64, i64)>,
        share_url: impl FnOnce() -> Option<String>,
        duration_sec: impl FnOnce() -> Option<i64>,
        desc: impl FnOnce() -> Option<String>,
    ) -> bool {
        if self.ads && (flag(c"isAd") || flag(c"isWithPromotionalMusic"))
            || self.live && (flag(c"isLive") || flag(c"isLiveReplay"))
            || self.story && flag(c"getIsTikTokStory")
            || self.image && (flag(c"isImage") || flag(c"isPhotoMode"))
        {
            return true;
        }
        if self.views.is_some() || self.likes.is_some() {
            if let Some((views, likes)) = counts() {
                if self.views.is_some_and(|(lo, hi)| views < lo || views > hi)
                    || self.likes.is_some_and(|(lo, hi)| likes < lo || likes > hi)
                {
                    return true;
                }
            }
        }
        if let Some((lo, hi)) = self.duration {
            if let Some(sec) = duration_sec() {
                if sec < lo || sec > hi {
                    return true;
                }
            }
        }
        if !self.keywords.is_empty() {
            if let Some(text) = desc() {
                let lower = text.to_lowercase();
                if self.keywords.iter().any(|kw| lower.contains(kw.as_str())) {
                    return true;
                }
            }
        }
        self.shop && share_url().is_some_and(|s| s.contains("placeholder_product_id"))
    }
}
