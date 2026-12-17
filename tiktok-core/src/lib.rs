use std::ops::RangeInclusive;
mod hooks;
mod jni;
mod preferences;
mod settings;

#[cfg(test)]
mod tests;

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

fn parse_range(text: &str) -> Option<RangeInclusive<i64>> {
    let (min, max) = text.split_once('-')?;
    let min = min.parse().ok()?;
    let max = max.parse().ok()?;
    (0 <= min && min <= max).then_some(min..=max)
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
    sim: Option<[String; 3]>,
}

const ISO: &str = "simspoof_iso";
const MCC_MNC: &str = "simspoof_mccmnc";
const CARRIER: &str = "simspoof_op_name";

fn valid_sim(key: &str, s: &str) -> bool {
    match key {
        ISO => s.len() == 2 && s.bytes().all(|c| c.is_ascii_lowercase()),
        MCC_MNC => (5..=6).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()),
        CARRIER => {
            (1..=32).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b" ._-".contains(&c))
        }
        _ => false,
    }
}

impl Config {
    fn sim_settings(
        &self,
        enabled: bool,
        read: impl Fn(&str) -> Option<String>,
    ) -> Option<[String; 3]> {
        if !enabled {
            return None;
        }
        let defaults = self.sim.as_ref()?;
        let keys = [ISO, MCC_MNC, CARRIER];
        Some(std::array::from_fn(|i| {
            read(keys[i])
                .filter(|s| valid_sim(keys[i], s))
                .unwrap_or_else(|| defaults[i].clone())
        }))
    }
    fn parse(asset: &str) -> Self {
        let get = |name: &str| {
            asset
                .lines()
                .filter_map(|s| s.split_once('='))
                .find(|(key, _)| *key == name)
                .map_or("", |(_, s)| s)
        };
        let iso = get("country");
        let mcc = get("operator");
        let name = get("carrier");
        let valid = valid_sim(ISO, iso) && valid_sim(MCC_MNC, mcc) && valid_sim(CARRIER, name);
        Self {
            feed: get("feed") == "1",
            share: get("share") == "1",
            download: get("download") == "1",
            sim: valid.then(|| [iso.into(), mcc.into(), name.into()]),
        }
    }
}
#[derive(Default)]
struct Filters {
    ads: bool,
    live: bool,
    story: bool,
    image: bool,
    shop: bool,
    views: Option<RangeInclusive<i64>>,
    likes: Option<RangeInclusive<i64>>,
}
impl Filters {
    fn rejects(
        &self,
        flag: impl Fn(&std::ffi::CStr) -> bool,
        counts: impl FnOnce() -> Option<(i64, i64)>,
        share_url: impl FnOnce() -> Option<String>,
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
                if self.views.as_ref().is_some_and(|r| !r.contains(&views))
                    || self.likes.as_ref().is_some_and(|r| !r.contains(&likes))
                {
                    return true;
                }
            }
        }
        self.shop && share_url().is_some_and(|s| s.contains("placeholder_product_id"))
    }
}
