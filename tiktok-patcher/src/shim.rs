//! Emit one DEX 035 class with a loader, listener constructor and JNI declarations.
//! The tables are small and all descriptors are short ASCII constants.
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;

const H: &str = "Lrust/H;";
const OBJECT: &str = "Ljava/lang/Object;";
const SYSTEM: &str = "Ljava/lang/System;";
const STRING: &str = "Ljava/lang/String;";
const VIEW: &str = "Landroid/view/View;";
const ACTIVITY: &str = "Landroid/app/Activity;";
const KEY_EVENT: &str = "Landroid/view/KeyEvent;";
const MOTION_EVENT: &str = "Landroid/view/MotionEvent;";
const CLICK: &str = "Landroid/view/View$OnClickListener;";
const GENERIC: &str = "Landroid/view/View$OnGenericMotionListener;";
const TOUCH: &str = "Landroid/view/View$OnTouchListener;";
const RUNNABLE: &str = "Ljava/lang/Runnable;";
const INTENT: &str = "Landroid/content/Intent;";
const LIST: &str = "Ljava/util/List;";

fn push(d: &mut Vec<u8>, n: usize) {
    d.extend((n as u32).to_le_bytes());
}
fn short(d: &mut Vec<u8>, n: usize) {
    d.extend((n as u16).to_le_bytes());
}
fn set(d: &mut [u8], at: usize, n: usize) {
    d[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes())
}
fn align(d: &mut Vec<u8>) {
    d.resize(d.len().next_multiple_of(4), 0);
}
fn leb(d: &mut Vec<u8>, mut n: usize) {
    while n >= 128 {
        d.push(n as u8 | 128);
        n >>= 7;
    }
    d.push(n as u8);
}
fn code(d: &mut Vec<u8>, ins: u16, words: &[u16]) -> usize {
    align(d);
    let off = d.len();
    for n in [1, ins, 1, 0, 0, 0, words.len() as u16, 0]
        .iter()
        .chain(words)
    {
        d.extend(n.to_le_bytes())
    }
    off
}

fn is_virtual(owner: &str, name: &str) -> bool {
    owner == H && matches!(name, "onClick" | "onGenericMotion" | "onTouch" | "run")
}

pub fn build() -> Vec<u8> {
    type Prototype<'a> = (&'a str, &'a [&'a str]);
    let mut methods: Vec<(&str, &str, Prototype)> = vec![
        (OBJECT, "<init>", ("V", &[])),
        (SYSTEM, "loadLibrary", ("V", &[STRING])),
        (H, "<init>", ("V", &[])),
        (H, "<clinit>", ("V", &[])),
        (H, "onClick", ("V", &[VIEW])),
        (H, "onGenericMotion", ("Z", &[VIEW, MOTION_EVENT])),
        (H, "onTouch", ("Z", &[VIEW, MOTION_EVENT])),
        (H, "run", ("V", &[])),
        (H, "attach", ("V", &[ACTIVITY])),
        (H, "key", ("Z", &[ACTIVITY, KEY_EVENT])),
        (H, "videoEnded", ("V", &[])),
        (H, "commentShow", ("V", &[])),
        (H, "commentHide", ("V", &[])),
        (H, "context", ("V", &["Landroid/content/Context;"])),
        (H, "feed", ("V", &[OBJECT])),
        (H, "follow", ("V", &[OBJECT])),
        (H, "settingsList", ("V", &[LIST])),
        (H, "profileTabs", ("V", &[LIST])),
        (H, "adaptVideo", ("V", &[VIEW, OBJECT])),
        (H, "sanitize", (STRING, &[STRING])),
        (H, "hasGms", ("Z", &[])),
        (H, "redirect", (INTENT, &[INTENT])),
        (H, "wrap", (VIEW, &[OBJECT, VIEW])),
        (H, "init", ("Z", &[ACTIVITY])),
        (H, "path", (STRING, &[])),
        (H, "watermark", ("Z", &[])),
        (H, "getSpeed", ("F", &[])),
        (H, "speed", ("V", &["F"])),
    ];
    methods.sort_unstable();
    let mut protos: Vec<_> = methods.iter().map(|m| m.2).collect();
    protos.sort_unstable();
    protos.dedup();
    let ifaces: &[&str] = &[CLICK, GENERIC, TOUCH, RUNNABLE];
    let mut types = vec![OBJECT, SYSTEM, H, CLICK, GENERIC, TOUCH, RUNNABLE];
    let mut lists = vec![ifaces];
    let mut strings = vec!["tiktok_core"];
    let mut shorties = Vec::new();
    for &(ret, args) in &protos {
        types.push(ret);
        types.extend_from_slice(args);
        if !args.is_empty() {
            lists.push(args);
        }
        shorties.push(
            std::iter::once(ret)
                .chain(args.iter().copied())
                .map(|s| s.as_bytes()[0] as char)
                .collect::<String>(),
        );
    }
    lists.sort_unstable();
    lists.dedup();
    types.sort_unstable();
    types.dedup();
    strings.extend_from_slice(&types);
    strings.extend(methods.iter().map(|m| m.1));
    strings.extend(shorties.iter().map(String::as_str));
    strings.sort_unstable();
    strings.dedup();
    let s = |x: &str| strings.binary_search(&x).unwrap();
    let t = |x: &str| types.binary_search(&x).unwrap();
    let mid = |c: &str, n: &str| methods.iter().position(|m| m.0 == c && m.1 == n).unwrap() as u16;
    let mut d = vec![0; 112];
    d[..8].copy_from_slice(b"dex\n035\0");
    set(&mut d, 36, 112);
    set(&mut d, 40, 0x12345678);
    let mut map = vec![(0, 1, 0)];
    let mut fixed = |kind: usize, count: usize, width: usize| {
        let off = d.len();
        map.push((kind, count, off));
        set(&mut d, 48 + kind * 8, count);
        set(&mut d, 52 + kind * 8, off);
        d.resize(off + count * width, 0);
        off
    };
    let str_ids = fixed(1, strings.len(), 4);
    let type_ids = fixed(2, types.len(), 4);
    let proto_ids = fixed(3, protos.len(), 12);
    let method_ids = fixed(5, methods.len(), 8);
    let class = fixed(6, 1, 32);
    let data = d.len();
    map.push((0x1001, lists.len(), data));
    let mut offsets = BTreeMap::new();
    for args in lists {
        align(&mut d);
        offsets.insert(args, d.len());
        push(&mut d, args.len());
        for a in args {
            short(&mut d, t(a));
        }
    }
    for (i, ty) in types.iter().enumerate() {
        set(&mut d, type_ids + 4 * i, s(ty));
    }
    for (i, &(ret, args)) in protos.iter().enumerate() {
        let p = proto_ids + i * 12;
        set(&mut d, p, s(&shorties[i]));
        set(&mut d, p + 4, t(ret));
        set(
            &mut d,
            p + 8,
            offsets.get(args).copied().unwrap_or_default(),
        );
    }
    for (i, &(owner, name, proto)) in methods.iter().enumerate() {
        let p = method_ids + i * 8;
        set(
            &mut d,
            p,
            t(owner) | (protos.binary_search(&proto).unwrap() << 16),
        );
        set(&mut d, p + 4, s(name));
    }
    let loader = code(
        &mut d,
        0,
        &[
            0x1a,
            s("tiktok_core") as u16,
            0x1071,
            mid(SYSTEM, "loadLibrary"),
            0,
            0xe,
        ],
    );
    let ctor = code(&mut d, 1, &[0x1070, mid(OBJECT, "<init>"), 0, 0xe]);
    map.push((0x2001, 2, loader));
    let defs = d.len();
    map.push((0x2000, 1, defs));
    for (i, v) in [
        t(H),
        0x11,
        t(OBJECT),
        offsets[ifaces],
        u32::MAX as usize,
        0,
        defs,
        0,
    ]
    .into_iter()
    .enumerate()
    {
        set(&mut d, class + 4 * i, v);
    }
    let direct_count = methods
        .iter()
        .filter(|m| m.0 == H && !is_virtual(m.0, m.1))
        .count();
    let virtual_count = methods.iter().filter(|m| is_virtual(m.0, m.1)).count();
    d.extend([0, 0, direct_count as u8, virtual_count as u8]);
    let mut prev = 0;
    for (i, &(owner, name, _)) in methods.iter().enumerate() {
        if owner != H || is_virtual(owner, name) {
            continue;
        }
        let (flags, off) = match name {
            "<clinit>" => (0x10008, loader),
            "<init>" => (0x10001, ctor),
            _ => (0x109, 0),
        };
        leb(&mut d, i - prev);
        leb(&mut d, flags);
        leb(&mut d, off);
        prev = i;
    }
    let mut prev = 0;
    for (i, &(owner, name, _)) in methods.iter().enumerate() {
        if !is_virtual(owner, name) {
            continue;
        }
        leb(&mut d, i - prev);
        leb(&mut d, 0x101);
        leb(&mut d, 0);
        prev = i;
    }
    map.push((0x2002, strings.len(), d.len()));
    for (i, v) in strings.iter().enumerate() {
        let off = d.len();
        set(&mut d, str_ids + 4 * i, off);
        leb(&mut d, v.len());
        d.extend(v.bytes());
        d.push(0);
    }
    align(&mut d);
    let map_off = d.len();
    map.push((0x1000, 1, map_off));
    push(&mut d, map.len());
    for (kind, count, off) in map {
        push(&mut d, kind);
        push(&mut d, count);
        push(&mut d, off);
    }
    let size = d.len();
    set(&mut d, 32, size);
    set(&mut d, 52, map_off);
    set(&mut d, 104, size - data);
    set(&mut d, 108, data);
    let hash = Sha1::digest(&d[32..]);
    d[12..32].copy_from_slice(&hash);
    let sum = adler2::adler32_slice(&d[12..]);
    set(&mut d, 8, sum as usize);
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loader_and_entry_points() {
        let d = build();
        assert_eq!(
            u32::from_le_bytes(d[32..36].try_into().unwrap()) as usize,
            d.len()
        );
        assert_eq!(&d[12..32], &Sha1::digest(&d[32..])[..]);
        assert_eq!(&d[8..12], adler2::adler32_slice(&d[12..]).to_le_bytes());
        crate::dex::Dex::parse(&d)
            .unwrap()
            .visit(|_| Ok(()))
            .unwrap();
        for s in [
            "Lrust/H;",
            "onClick",
            "onGenericMotion",
            "onTouch",
            "run",
            "attach",
            "key",
            "videoEnded",
            "commentShow",
            "commentHide",
            "settingsList",
            "profileTabs",
            "adaptVideo",
            "hasGms",
            "loadLibrary",
            "tiktok_core",
            "watermark",
            "getSpeed",
        ] {
            assert!(d.windows(s.len()).any(|x| x == s.as_bytes()), "missing {s}");
        }
    }
}
