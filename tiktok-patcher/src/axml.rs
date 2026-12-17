//! Binary XML. Borrow pool entries and defer writes until the full shape is checked.
use anyhow::{ensure, Context, Result};

const PACKAGES: [(&str, &str); 2] = [
    (
        "com.zhiliaoapp.musically",
        "d79f7cb8509a5e7e71c4f2afcfb75ea8c87177ca",
    ),
    (
        "com.ss.android.ugc.trill",
        "00a584e375b5573c89e1f06f5cf60d0d65ddb632",
    ),
];
const SCREEN: &str = "google_analytics_automatic_screen_reporting_enabled";
const CAST: &str = "com.google.android.gms.cast.framework.OPTIONS_PROVIDER_CLASS_NAME";
const PROVIDER: &str = "com.ss.chromecast.source.impl.CastOptionsProvider";
const WALLPAPERS: [&str; 2] = [
    "com.zhiliao.musically.livewallpaper",
    "com.ss.android.ugc.tiktok.livewallpaper",
];
const MICROG_PKG: &str = "app.revanced.android.gms";
const SPOOF_NAME_KEY: &str = "app.revanced.android.gms.SPOOFED_PACKAGE_NAME";
const SPOOF_SIG_KEY: &str = "app.revanced.android.gms.SPOOFED_PACKAGE_SIGNATURE";

fn u32_at(d: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        d.get(p..p + 4).context("truncated AXML")?.try_into()?,
    ))
}
fn u16_at(d: &[u8], p: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(d.get(p..p + 2).context("truncated AXML")?.try_into()?) as usize)
}

struct Pool<'a> {
    buf: &'a [u8],
    start: usize,
    count: u32,
    utf8: bool,
}
impl<'a> Pool<'a> {
    fn parse(d: &'a [u8]) -> Result<Self> {
        ensure!(
            u32_at(d, 0)? == 0x80003 && u32_at(d, 4)? as usize == d.len(),
            "invalid binary XML"
        );
        ensure!(
            u32_at(d, 8)? == 0x1c0001 && u32_at(d, 20)? == 0,
            "expected unstyled XML string pool"
        );
        let buf = d
            .get(..8 + u32_at(d, 12)? as usize)
            .context("truncated XML pool")?;
        let start = 8 + u32_at(buf, 28)? as usize;
        let count = u32_at(buf, 16)?;
        ensure!(
            36 + 4 * count as usize <= start && start <= buf.len(),
            "invalid XML string table"
        );
        Ok(Self {
            buf,
            start,
            count,
            utf8: u32_at(buf, 24)? & 0x100 != 0,
        })
    }
    fn entry(&self, id: u32) -> Result<(usize, &[u8])> {
        ensure!(id < self.count, "invalid AXML string index");
        let p = self.start + u32_at(self.buf, 36 + id as usize * 4)? as usize;
        let b = self.buf.get(p..).context("bad XML string offset")?;
        let (head, len) = if self.utf8 {
            ensure!(b.len() >= 4, "short UTF-8 length");
            let i = if b[0] & 128 != 0 { 2 } else { 1 };
            if b[i] & 128 != 0 {
                (i + 2, ((b[i] as usize & 127) << 8) + b[i + 1] as usize)
            } else {
                (i + 1, b[i] as usize)
            }
        } else {
            let n = u16_at(b, 0)?;
            if n & 32768 == 0 {
                (2, n * 2)
            } else {
                (4, (((n & 32767) << 16) + u16_at(b, 2)?) * 2)
            }
        };
        Ok((p, b.get(head..head + len).context("truncated XML string")?))
    }
    fn is(&self, id: u32, value: &str) -> Result<bool> {
        let (_, s) = self.entry(id)?;
        Ok(if self.utf8 {
            s == value.as_bytes()
        } else {
            s.len() == value.len() * 2 && s.iter().copied().eq(value.bytes().flat_map(|b| [b, 0]))
        })
    }
    fn find(&self, value: &str) -> Result<u32> {
        for i in 0..self.count {
            if self.is(i, value)? {
                return Ok(i);
            }
        }
        anyhow::bail!("missing XML pool entry {value}")
    }
}

pub fn patch(d: &mut [u8], google: bool) -> Result<bool> {
    let pool = Pool::parse(d)?;
    let mut p = pool.buf.len();
    let mut stack = Vec::new();
    let mut values = Vec::new();
    let mut cast = false;
    let mut extract_native_libs = false;
    let mut package = None;
    while p < d.len() {
        let size = u32_at(d, p + 4)? as usize;
        ensure!(size >= 8, "bad AXML chunk length");
        let c = d.get(p..p + size).context("truncated XML chunk")?;
        match u16_at(c, 0)? {
            0x102 => {
                let tag = u32_at(c, 20)?;
                let root = stack.is_empty();
                let app = stack.len() == 1 && pool.is(tag, "application")?;
                let metadata = google
                    && stack.len() == 2
                    && pool.is(stack[1], "application")?
                    && pool.is(tag, "meta-data")?;
                if root || app || metadata {
                    let a = 16 + u16_at(c, 24)?;
                    let stride = u16_at(c, 26)?;
                    let count = u16_at(c, 28)?;
                    ensure!(
                        a >= 36 && stride >= 20 && a + stride * count <= c.len(),
                        "bad XML attributes"
                    );
                    let (mut name, mut value) = (None, None);
                    for j in 0..count {
                        let attr = a + stride * j;
                        let key = u32_at(c, attr + 4)?;
                        let raw = u32_at(c, attr + 8)?;
                        let string = if raw != u32::MAX {
                            Some(raw)
                        } else if c[attr + 15] == 3 {
                            Some(u32_at(c, attr + 16)?)
                        } else {
                            None
                        };
                        if root && pool.is(tag, "manifest")? && pool.is(key, "package")? {
                            package = string;
                        }
                        if app && pool.is(key, "extractNativeLibs")? && c[attr + 15] == 0x12 {
                            extract_native_libs = u32_at(c, attr + 16)? != 0;
                        }
                        if pool.is(key, "name")? {
                            name = string
                        }
                        if pool.is(key, "value")? {
                            value = Some(p + attr)
                        }
                    }
                    if let Some(id) = name.filter(|_| metadata) {
                        if pool.is(id, SCREEN)? {
                            values.push(value.context("missing analytics value")?);
                        }
                        if pool.is(id, CAST)? {
                            let attr = value.context("missing Cast value")?;
                            ensure!(
                                pool.is(u32_at(d, attr + 16)?, PROVIDER)?,
                                "unexpected Cast provider"
                            );
                            cast = true;
                        }
                    }
                }
                stack.push(tag);
            }
            0x103 => ensure!(stack.pop() == Some(u32_at(c, 20)?), "unbalanced AXML tags"),
            _ => {}
        }
        p += size;
    }
    let pkg = package.context("missing manifest package")?;
    let sig_sha1 = if pool.is(pkg, PACKAGES[0].0)? {
        Some(PACKAGES[0].1)
    } else if pool.is(pkg, PACKAGES[1].0)? {
        Some(PACKAGES[1].1)
    } else {
        None
    };
    ensure!(
        stack.is_empty() && sig_sha1.is_some(),
        "expected TikTok package ({} or {})",
        PACKAGES[0].0,
        PACKAGES[1].0
    );
    let sig_sha1 = sig_sha1.unwrap();
    if !google {
        return Ok(extract_native_libs);
    }
    ensure!(
        !values.is_empty() && cast,
        "expected analytics entry and Cast options"
    );
    let utf8 = pool.utf8;
    let wallpaper_id = pool
        .find(WALLPAPERS[0])
        .or_else(|_| pool.find(WALLPAPERS[1]))?;
    let replacements = [
        (SCREEN, SPOOF_NAME_KEY),
        (CAST, SPOOF_SIG_KEY),
        (PROVIDER, sig_sha1),
    ];
    let mut edits = [(0usize, ""); 4];
    for (i, (key, val)) in replacements.iter().enumerate() {
        let (off, s) = pool.entry(pool.find(key)?)?;
        ensure!(
            val.len() <= key.len()
                && off + 2 + s.len() + if utf8 { 1 } else { 2 } <= pool.buf.len(),
            "no space for metadata"
        );
        edits[i] = (off, *val);
    }
    let (wp_off, wp_s) = pool.entry(wallpaper_id)?;
    let wp_chars = if utf8 { wp_s.len() } else { wp_s.len() / 2 };
    ensure!(
        MICROG_PKG.len() <= wp_chars
            && wp_off + 2 + wp_s.len() + if utf8 { 1 } else { 2 } <= pool.buf.len(),
        "no space for metadata"
    );
    edits[3] = (wp_off, MICROG_PKG);
    for p in values {
        d[p + 8..p + 12].copy_from_slice(&pkg.to_le_bytes());
        d[p + 15] = 3;
        d[p + 16..p + 20].copy_from_slice(&pkg.to_le_bytes());
    }
    for (off, val) in edits {
        // All four names and replacements are short ASCII.
        d[off] = val.len() as u8;
        d[off + 1] = if utf8 { val.len() as u8 } else { 0 };
        for (j, b) in val.bytes().chain([0]).enumerate() {
            let pos = off + 2 + j * if utf8 { 1 } else { 2 };
            d[pos] = b;
            if !utf8 {
                d[pos + 1] = 0
            }
        }
    }
    Ok(extract_native_libs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set32(data: &mut [u8], at: usize, v: u32) {
        data[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn fixture_for(pkg: &str, wallpaper: &str, extract_libs: Option<bool>) -> Vec<u8> {
        let strings = [
            "manifest",
            "package",
            pkg,
            "application",
            "meta-data",
            "name",
            "value",
            SCREEN,
            CAST,
            PROVIDER,
            wallpaper,
            "extractNativeLibs",
        ];
        let mut data = vec![0; 36 + 4 * strings.len()];
        let base = data.len();
        set32(&mut data, 0, 0x80003);
        set32(&mut data, 8, 0x1c0001);
        set32(&mut data, 16, strings.len() as u32);
        set32(&mut data, 28, (base - 8) as u32);
        for (i, s) in strings.iter().enumerate() {
            let off = data.len() - base;
            set32(&mut data, 36 + 4 * i, off as u32);
            data.extend((s.len() as u16).to_le_bytes());
            data.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        let pool = data.len() - 8;
        set32(&mut data, 12, pool as u32);
        let app_attrs = match extract_libs {
            Some(v) => vec![(11u32, if v { u32::MAX } else { 0u32 }, 0x12000008u32)],
            None => vec![],
        };
        for (start, tag, attrs) in [
            (true, 0, vec![(1, 2, 0x03000008)]),
            (true, 3, app_attrs),
            (true, 4, vec![(5, 7, 0x03000008), (6, 9, 0x03000008)]),
            (false, 4, vec![]),
            (true, 4, vec![(5, 7, 0x03000008), (6, 9, 0x03000008)]),
            (false, 4, vec![]),
            (true, 4, vec![(5, 8, 0x03000008), (6, 9, 0x03000008)]),
            (false, 4, vec![]),
            (false, 3, vec![]),
            (false, 0, vec![]),
        ] {
            let mut chunk = vec![0; if start { 36 + 20 * attrs.len() } else { 24 }];
            let size = chunk.len();
            set32(&mut chunk, 0, if start { 0x100102 } else { 0x100103 });
            set32(&mut chunk, 4, size as u32);
            set32(&mut chunk, 20, tag);
            if start {
                set32(&mut chunk, 24, 0x140014);
                set32(&mut chunk, 28, attrs.len() as u32);
                for (i, (name, value, ty)) in attrs.into_iter().enumerate() {
                    let p = 36 + i * 20;
                    set32(&mut chunk, p + 4, name);
                    set32(&mut chunk, p + 8, u32::MAX);
                    set32(&mut chunk, p + 12, ty);
                    set32(&mut chunk, p + 16, value);
                }
            }
            data.extend(chunk);
        }
        let size = data.len();
        set32(&mut data, 4, size as u32);
        data
    }

    fn fixture() -> Vec<u8> {
        fixture_for(PACKAGES[0].0, WALLPAPERS[0], None)
    }

    #[test]
    fn metadata_is_replaced_in_place() {
        for ((pkg, sig), wp) in PACKAGES.into_iter().zip(WALLPAPERS) {
            let mut d = fixture_for(pkg, wp, None);
            let n = d.len();
            let first = 8 + u32_at(&d, 12).unwrap() as usize + 56 + 36;
            assert!(!patch(&mut d, true).unwrap());
            assert_eq!(d.len(), n);
            for p in [first, first + 100] {
                assert_eq!(u32_at(&d, p + 64).unwrap(), 2);
                assert_eq!(u32_at(&d, p + 72).unwrap(), 2);
            }
            for v in [SPOOF_NAME_KEY, SPOOF_SIG_KEY, sig, MICROG_PKG] {
                assert!(Pool::parse(&d).unwrap().find(v).is_ok(), "missing {v}");
            }
        }
        let mut enabled = fixture_for(PACKAGES[1].0, WALLPAPERS[1], Some(true));
        assert!(patch(&mut enabled, false).unwrap());
        let mut disabled = fixture_for(PACKAGES[1].0, WALLPAPERS[1], Some(false));
        assert!(!patch(&mut disabled, false).unwrap());
    }

    #[test]
    fn malformed_and_wrong_package_rejected_without_partial_edits() {
        for p in [4, 12, 16, 28, 36 + 2 * 4] {
            let mut d = fixture();
            set32(&mut d, p, u32::MAX);
            let before = d.clone();
            assert!(patch(&mut d, true).is_err());
            assert_eq!(before, d);
        }
        let mut d = fixture();
        set32(&mut d, 36 + 2 * 4, 0);
        assert!(patch(&mut d, false).is_err());
    }
}
