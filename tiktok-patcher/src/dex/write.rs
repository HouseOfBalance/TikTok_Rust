use super::*;
use pool::Pool;
use sha1::{Digest, Sha1};
use std::collections::HashMap;

fn uleb(out: &mut Vec<u8>, mut n: u32) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}
fn put(out: &mut [u8], pos: usize, n: u32) {
    out[pos..pos + 4].copy_from_slice(&n.to_le_bytes());
}
fn pair(out: &mut [u8], pos: usize, a: u16, b: u16) {
    put(out, pos, u32::from(a) | (u32::from(b) << 16));
}
fn align(out: &mut Vec<u8>) {
    out.resize((out.len() + 3) & !3, 0);
}
fn mutf(out: &mut Vec<u8>, units: &[u16]) {
    uleb(out, units.len() as u32);
    for &c in units {
        let end = 0x80 | (c & 63) as u8;
        match c {
            1..=127 => out.push(c as u8),
            0..=2047 => out.extend([0xc0 | (c >> 6) as u8, end]),
            _ => out.extend([0xe0 | (c >> 12) as u8, 0x80 | ((c >> 6) & 63) as u8, end]),
        }
    }
    out.push(0);
}

struct Writer<'a> {
    d: &'a Dex<'a>,
    pool: Pool,
    out: Vec<u8>,
    ids: [usize; 9],
    map: Vec<(u16, u32, u32)>,
    moved: HashMap<u32, u32>,
}

impl Dex<'_> {
    pub fn rewrite(&self, edits: Vec<Edit>) -> Result<Vec<u8>> {
        if edits.is_empty() {
            return Ok(self.data.to_vec());
        }
        for &kind in self.sections.keys() {
            ensure!(
                matches!(kind,0..=8|0x1000..=0x1003|0x2000..=0x2006),
                "unsupported DEX section {kind:x}"
            );
        }
        let pool = Pool::build(self, &edits)?;
        let mut w = Writer {
            d: self,
            pool,
            out: Vec::with_capacity(self.data.len() + 4096),
            ids: [0; 9],
            map: vec![(0, 1, 0)],
            moved: HashMap::new(),
        };
        w.out.extend_from_slice(&self.data[..112]);
        for (kind, &width) in WIDTH.iter().enumerate().skip(1) {
            let count = match kind {
                1 => w.pool.strings.count,
                2 => w.pool.types.count,
                3 => w.pool.protos.count,
                5 => w.pool.methods.count,
                _ => self.section(kind as u16).count,
            };
            w.ids[kind] = w.out.len();
            let start = w.begin(kind as u16, count);
            if kind <= 6 {
                put(&mut w.out, 48 + kind * 8, count);
                put(&mut w.out, 52 + kind * 8, start);
            }
            w.out.resize(w.out.len() + count as usize * width, 0);
        }
        let data = w.out.len();
        w.tables()?;
        w.metadata()?;
        w.bodies(edits)?;
        w.classes()?;
        align(&mut w.out);
        let map = w.begin(0x1000, 1);
        w.out.extend((w.map.len() as u32).to_le_bytes());
        for (kind, n, off) in w.map {
            w.out.extend((kind as u32).to_le_bytes());
            w.out.extend(n.to_le_bytes());
            w.out.extend(off.to_le_bytes());
        }
        let size = u32::try_from(w.out.len())?;
        put(&mut w.out, 32, size);
        put(&mut w.out, 52, map);
        put(&mut w.out, 104, size - data as u32);
        put(&mut w.out, 108, data as u32);
        let hash = Sha1::digest(&w.out[32..]);
        w.out[12..32].copy_from_slice(&hash);
        let check = adler2::adler32_slice(&w.out[12..]);
        put(&mut w.out, 8, check);
        Ok(w.out)
    }
}

impl Writer<'_> {
    fn begin(&mut self, kind: u16, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let off = self.out.len() as u32;
        self.map.push((kind, n, off));
        off
    }
    fn moved(&self, old: u32) -> Result<u32> {
        if old == 0 {
            return Ok(0);
        }
        self.moved
            .get(&old)
            .copied()
            .with_context(|| format!("missing DEX offset 0x{old:x}"))
    }

    fn tables(&mut self) -> Result<()> {
        let d = self.d;
        self.begin(0x2002, self.pool.strings.count);
        let p = &self.pool;
        let mut old = 0;
        for id in 0..p.strings.count {
            let off = self.out.len() as u32;
            put(&mut self.out, self.ids[1] + 4 * id as usize, off);
            if let Some(s) = p.strings.added.get(&id) {
                mutf(&mut self.out, s);
            } else {
                let (len, raw) = d.raw_string(old)?;
                uleb(&mut self.out, len);
                self.out.extend_from_slice(raw);
                self.out.push(0);
                old += 1;
            }
        }
        for id in 0..d.section(2).count {
            put(
                &mut self.out,
                self.ids[2] + 4 * p.types.old(id) as usize,
                p.strings.old(d.row(2, id)?.int()?),
            );
        }
        for (&id, &s) in &p.types.added {
            put(&mut self.out, self.ids[2] + 4 * id as usize, s);
        }
        let lists = d.section(0x1001);
        let extra = p
            .protos
            .added
            .values()
            .filter(|(_, args)| !args.is_empty())
            .count();
        align(&mut self.out);
        self.begin(0x1001, lists.count + extra as u32);
        let p = &self.pool;
        let mut r = d.reader(lists.offset);
        for _ in 0..lists.count {
            r.align();
            align(&mut self.out);
            self.moved.insert(r.pos as u32, self.out.len() as u32);
            let n = r.int()?;
            self.out.extend(n.to_le_bytes());
            for _ in 0..n {
                self.out
                    .extend((p.types.old(r.short()?.into()) as u16).to_le_bytes());
            }
        }
        for id in 0..d.section(3).count {
            let mut r = d.row(3, id)?;
            let at = self.ids[3] + 12 * p.protos.old(id) as usize;
            put(&mut self.out, at, p.strings.old(r.int()?));
            put(&mut self.out, at + 4, p.types.old(r.int()?));
            let args = self.moved(r.int()?)?;
            put(&mut self.out, at + 8, args);
        }
        for (&id, proto) in &p.protos.added {
            let at = self.ids[3] + 12 * id as usize;
            let (ret, args) = proto;
            put(&mut self.out, at, p.shorties[proto]);
            put(&mut self.out, at + 4, (*ret).into());
            if !args.is_empty() {
                align(&mut self.out);
                let off = self.out.len() as u32;
                put(&mut self.out, at + 8, off);
                self.out.extend((args.len() as u32).to_le_bytes());
                for t in args {
                    self.out.extend(t.to_le_bytes());
                }
            }
        }
        for kind in [4, 5] {
            for id in 0..d.section(kind).count {
                let mut r = d.row(kind, id)?;
                let target = if kind == 4 { id } else { p.methods.old(id) };
                let at = self.ids[kind as usize] + 8 * target as usize;
                let c = p.types.old(r.short()?.into());
                let t = r.short()?.into();
                let t = if kind == 4 {
                    p.types.old(t)
                } else {
                    p.protos.old(t)
                };
                pair(&mut self.out, at, c.try_into()?, t.try_into()?);
                put(&mut self.out, at + 4, p.strings.old(r.int()?));
            }
        }
        for (&id, &(c, name, proto)) in &p.methods.added {
            let at = self.ids[5] + 8 * id as usize;
            pair(&mut self.out, at, c, proto);
            put(&mut self.out, at + 4, name);
        }
        Ok(())
    }

    fn classes(&mut self) -> Result<()> {
        for i in 0..self.d.section(6).count {
            let mut r = self.d.row(6, i)?;
            let at = self.ids[6] + 32 * i as usize;
            for j in 0..8 {
                let val = r.int()?;
                let new = match j {
                    0 | 2 => self.pool.types.old(val),
                    1 => val,
                    4 => self.pool.strings.old(val),
                    _ => self.moved(val)?,
                };
                put(&mut self.out, at + 4 * j, new);
            }
        }
        for i in 0..self.d.section(7).count {
            let off = self.moved(self.d.row(7, i)?.int()?)?;
            put(&mut self.out, self.ids[7] + 4 * i as usize, off);
        }
        for i in 0..self.d.section(8).count {
            let mut r = self.d.row(8, i)?;
            let at = self.ids[8] + 8 * i as usize;
            let kind = r.int()?;
            let id = r.int()?;
            put(&mut self.out, at, kind);
            put(
                &mut self.out,
                at + 4,
                if kind <= 3 {
                    id
                } else {
                    self.pool.methods.old(id)
                },
            );
        }
        Ok(())
    }
    fn metadata(&mut self) -> Result<()> {
        // Emit dependencies first. Each annotation directory can then resolve all sets.
        for kind in [0x2004, 0x2005, 0x1003, 0x1002, 0x2006, 0x2003] {
            let section = self.d.section(kind);
            if section.count == 0 {
                continue;
            }
            if matches!(kind, 0x1003 | 0x1002 | 0x2006) {
                align(&mut self.out);
            }
            self.begin(kind, section.count);
            let mut r = self.d.reader(section.offset);
            for _ in 0..section.count {
                self.moved.insert(r.pos as u32, self.out.len() as u32);
                match kind {
                    0x2004 => {
                        self.out.push(r.byte()?);
                        self.values(&mut r, true, 0)?;
                    }
                    0x2005 => self.values(&mut r, false, 0)?,
                    0x1002 | 0x1003 => {
                        let n = r.int()?;
                        self.out.extend(n.to_le_bytes());
                        for _ in 0..n {
                            let off = self.moved(r.int()?)?;
                            self.out.extend(off.to_le_bytes());
                        }
                    }
                    0x2006 => {
                        let off = self.moved(r.int()?)?;
                        self.out.extend(off.to_le_bytes());
                        let sizes = [r.int()?, r.int()?, r.int()?];
                        for n in sizes {
                            self.out.extend(n.to_le_bytes());
                        }
                        for (j, n) in sizes.into_iter().enumerate() {
                            for _ in 0..n {
                                let index = r.int()?;
                                let id = if j == 0 {
                                    index
                                } else {
                                    self.pool.methods.old(index)
                                };
                                self.out.extend(id.to_le_bytes());
                                let off = self.moved(r.int()?)?;
                                self.out.extend(off.to_le_bytes());
                            }
                        }
                    }
                    _ => self.debug(&mut r)?,
                }
            }
        }
        Ok(())
    }

    fn values(&mut self, r: &mut Reader, annotation: bool, depth: u8) -> Result<()> {
        ensure!(depth < 64, "DEX annotations nested too deep");
        if annotation {
            uleb(&mut self.out, self.pool.types.old(r.uleb()?));
        }
        let n = r.uleb()?;
        uleb(&mut self.out, n);
        for _ in 0..n {
            if annotation {
                uleb(&mut self.out, self.pool.strings.old(r.uleb()?));
            }
            let h = r.byte()?;
            let size = (h >> 5) as usize + 1;
            let tag = h & 31;
            match tag {
                0x1c | 0x1d => {
                    self.out.push(h);
                    self.values(r, tag == 0x1d, depth + 1)?;
                }
                0x1e | 0x1f => self.out.push(h),
                0x15 | 0x17 | 0x18 | 0x1a => {
                    ensure!(size <= 4, "invalid encoded DEX ID");
                    let mut bytes = [0; 4];
                    bytes[..size].copy_from_slice(r.take(size)?);
                    let x = u32::from_le_bytes(bytes);
                    let id = match tag {
                        0x15 => self.pool.protos.old(x),
                        0x17 => self.pool.strings.old(x),
                        0x18 => self.pool.types.old(x),
                        _ => self.pool.methods.old(x),
                    };
                    let size = (4 - id.leading_zeros() / 8).max(1) as usize;
                    self.out.push(tag | (((size - 1) as u8) << 5));
                    self.out.extend_from_slice(&id.to_le_bytes()[..size]);
                }
                _ => {
                    self.out.push(h);
                    self.out.extend_from_slice(r.take(size)?);
                }
            }
        }
        Ok(())
    }

    fn debug(&mut self, r: &mut Reader) -> Result<()> {
        let p = &self.pool;
        let string = |x: u32| {
            if x == 0 {
                0
            } else {
                p.strings.old(x - 1).saturating_add(1)
            }
        };
        uleb(&mut self.out, r.uleb()?);
        let n = r.uleb()?;
        uleb(&mut self.out, n);
        for _ in 0..n {
            uleb(&mut self.out, string(r.uleb()?));
        }
        loop {
            let op = r.byte()?;
            self.out.push(op);
            match op {
                0 => break,
                1 | 5 | 6 => uleb(&mut self.out, r.uleb()?),
                2 => {
                    let start = r.pos;
                    r.leb(true)?;
                    self.out.extend_from_slice(&r.data[start..r.pos]);
                }
                3 | 4 => {
                    uleb(&mut self.out, r.uleb()?);
                    uleb(&mut self.out, string(r.uleb()?));
                    let t = r.uleb()?;
                    uleb(
                        &mut self.out,
                        if t == 0 {
                            0
                        } else {
                            p.types.old(t - 1).saturating_add(1)
                        },
                    );
                    if op == 4 {
                        uleb(&mut self.out, string(r.uleb()?));
                    }
                }
                9 => uleb(&mut self.out, string(r.uleb()?)),
                _ => {}
            }
        }
        Ok(())
    }

    fn bodies(&mut self, edits: Vec<Edit>) -> Result<()> {
        let mut pending: BTreeMap<u16, Vec<Edit>> = BTreeMap::new();
        for edit in edits {
            pending.entry(edit.id).or_default().push(edit);
        }
        let classes = self.d.section(0x2000);
        let mut r = self.d.reader(classes.offset);
        let mut data = vec![];
        let mut class_offsets = vec![];
        let mut codes = HashMap::new();
        align(&mut self.out);
        let start = self.out.len() as u32;
        let mut count = 0u32;
        for _ in 0..classes.count {
            class_offsets.push((r.pos as u32, data.len() as u32));
            let from = r.pos;
            let (sf, ifields, direct, virt) = (r.uleb()?, r.uleb()?, r.uleb()?, r.uleb()?);
            for _ in 0..sf.saturating_add(ifields) {
                r.uleb()?;
                r.uleb()?;
            }
            data.extend_from_slice(&r.data[from..r.pos]);
            for n in [direct, virt] {
                let (mut old, mut prev) = (0u32, 0u32);
                for _ in 0..n {
                    old = old
                        .checked_add(r.uleb()?)
                        .context("invalid DEX method diff")?;
                    let new = self.pool.methods.old(old);
                    uleb(&mut data, new - prev);
                    prev = new;
                    uleb(&mut data, r.uleb()?);
                    let off = r.uleb()?;
                    if off == 0 {
                        data.push(0);
                        continue;
                    }
                    let edits = pending.remove(&old.try_into()?).unwrap_or_default();
                    // D8 can share a code item across multiple methods. Split on write.
                    if edits.is_empty() {
                        if let Some(&dest) = codes.get(&off) {
                            uleb(&mut data, dest);
                            continue;
                        }
                    }
                    align(&mut self.out);
                    let dest = self.out.len() as u32;
                    if edits.is_empty() {
                        codes.insert(off, dest);
                    }
                    uleb(&mut data, dest);
                    self.body(self.d.reader(off), edits)
                        .with_context(|| format!("rewriting method #{old}"))?;
                    count += 1;
                }
            }
        }
        ensure!(
            pending.is_empty(),
            "DEX edit references a method without code"
        );
        if count > 0 {
            self.map.push((0x2001, count, start));
        }
        let base = self.begin(0x2000, classes.count);
        for (old, off) in class_offsets {
            self.moved.insert(old, base + off);
        }
        self.out.extend(data);
        Ok(())
    }

    fn body(&mut self, mut r: Reader, edits: Vec<Edit>) -> Result<()> {
        let extra = u16::from(edits.iter().any(|e| e.extra_register));
        let regs = r.short()?.checked_add(extra).context("register overflow")?;
        self.out.extend(regs.to_le_bytes());
        self.out.extend_from_slice(r.take(2)?);
        let mut outs = r.short()?;
        let tries = r.short()?;
        let debug = r.int()?;
        let size = r.int()?;
        let replace = edits.iter().any(|e| e.pc == 0 && e.remove == size as usize);
        let (words, positions) = code::patch(&self.pool, r.units(size)?, edits)?;
        let debug = if positions.unchanged() {
            self.moved(debug)?
        } else {
            // Drop stale source PCs on edited bodies. Other methods keep their debug programs.
            for pc in offsets(&words)? {
                let head = words[pc];
                match head as u8 {
                    0x6e..=0x72 | 0xfa | 0xfc => outs = outs.max(head >> 12),
                    0x74..=0x78 | 0xfb | 0xfd => outs = outs.max(head >> 8),
                    _ => {}
                }
            }
            0
        };
        self.out.extend(outs.to_le_bytes());
        self.out
            .extend(if replace { 0u16 } else { tries }.to_le_bytes());
        self.out.extend(debug.to_le_bytes());
        self.out.extend(u32::try_from(words.len())?.to_le_bytes());
        for w in words {
            self.out.extend(w.to_le_bytes());
        }
        if tries == 0 || replace {
            return Ok(());
        }
        align(&mut self.out);
        r.align();
        let mut regions = r;
        r.take(8 * tries as usize)?;
        let start = r.pos;
        let mut handlers = vec![];
        let mut moved = HashMap::new();
        let n = r.uleb()?;
        uleb(&mut handlers, n);
        for _ in 0..n {
            moved.insert(
                u16::try_from(r.pos - start)?,
                u16::try_from(handlers.len())?,
            );
            let at = r.pos;
            let count = r.leb(true)? as i32;
            handlers.extend_from_slice(&r.data[at..r.pos]);
            for _ in 0..count.unsigned_abs() {
                uleb(&mut handlers, self.pool.types.old(r.uleb()?));
                uleb(&mut handlers, positions.pc(r.uleb()?)?);
            }
            if count <= 0 {
                uleb(&mut handlers, positions.pc(r.uleb()?)?);
            }
        }
        for _ in 0..tries {
            let old = regions.int()?;
            let end = old
                .checked_add(regions.short()?.into())
                .context("invalid DEX try range")?;
            let from = positions.pc(old)?;
            let size = u16::try_from(
                positions
                    .pc(end)?
                    .checked_sub(from)
                    .context("reversed DEX try")?,
            )?;
            ensure!(size > 0, "empty DEX try");
            self.out.extend(from.to_le_bytes());
            self.out.extend(size.to_le_bytes());
            self.out.extend(
                moved
                    .get(&regions.short()?)
                    .context("invalid DEX handler")?
                    .to_le_bytes(),
            );
        }
        self.out.extend(handlers);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encode_mutf() {
        let mut bytes = vec![];
        mutf(&mut bytes, &[0, 0x41, 0x7ff, 0xd800]);
        assert_eq!(
            &bytes,
            &[4, 0xc0, 0x80, 65, 0xdf, 0xbf, 0xed, 0xa0, 0x80, 0]
        );
    }
    #[test]
    fn resize_unsigned_leb() {
        let mut bytes = vec![];
        for v in [0, 127, 128, 16383, 16384, u32::MAX] {
            uleb(&mut bytes, v);
        }
        assert_eq!(
            &bytes,
            &[0, 127, 128, 1, 255, 127, 128, 128, 1, 255, 255, 255, 255, 15]
        );
    }
}
