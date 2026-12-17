use super::*;
use std::collections::BTreeSet;

/// Sorted ID insertions preserve the relative order of every original ID.
/// Keep just the split points, even for a 65K-entry method pool.
pub(super) struct Table<T> {
    pub count: u32,
    shifts: Vec<u32>,
    pub added: BTreeMap<u32, T>,
    pub ids: BTreeMap<T, u32>,
}
impl<T: Ord + Clone> Table<T> {
    fn merge(
        count: u32,
        keys: impl IntoIterator<Item = T>,
        mut read: impl FnMut(u32) -> Result<T>,
    ) -> Result<Self> {
        let mut table = Self {
            count,
            shifts: vec![],
            added: BTreeMap::new(),
            ids: BTreeMap::new(),
        };
        for key in keys.into_iter().collect::<BTreeSet<_>>() {
            let (mut lo, mut hi) = (0, count);
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if read(mid)? < key {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            let id = table.old(lo);
            if lo == count || read(lo)? != key {
                table.shifts.push(lo);
                table.added.insert(id, key.clone());
                table.count += 1;
            }
            table.ids.insert(key, id);
        }
        Ok(table)
    }
    pub fn old(&self, id: u32) -> u32 {
        id.saturating_add(self.shifts.partition_point(|&x| x <= id) as u32)
    }
}

struct Signature<'a> {
    class: &'a str,
    name: &'a str,
    args: Vec<&'a str>,
    ret: &'a str,
}
impl<'a> Signature<'a> {
    fn parse(s: &'a str) -> Result<Self> {
        let (class, rest) = s.split_once("->").context("missing method class")?;
        let (name, proto) = rest.split_once('(').context("missing method name")?;
        let (mut params, ret) = proto.split_once(')').context("missing return descriptor")?;
        let mut args = vec![];
        while !params.is_empty() {
            let base = params.trim_start_matches('[');
            let width = match base.as_bytes().first() {
                Some(b'L') => base.find(';').context("unterminated object type")? + 1,
                Some(b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z') => 1,
                _ => bail!("invalid DEX method parameter {params}"),
            };
            let n = params.len() - base.len() + width;
            args.push(&params[..n]);
            params = &params[n..];
        }
        ensure!(
            !class.is_empty() && !name.is_empty() && !ret.is_empty(),
            "invalid method {s}"
        );
        Ok(Self {
            class,
            name,
            args,
            ret,
        })
    }
    fn shorty(&self) -> String {
        std::iter::once(&self.ret)
            .chain(&self.args)
            .map(|s| match s.as_bytes()[0] {
                b'[' => 'L',
                x => x as char,
            })
            .collect()
    }
}

// DEX sorts strings by UTF-16 code units, including unpaired surrogates and NUL.
pub(super) fn utf16(raw: &[u8]) -> Result<Vec<u16>> {
    let mut out = vec![];
    let mut r = Reader { data: raw, pos: 0 };
    while r.pos < raw.len() {
        let b = r.byte()? as u16;
        let next = |r: &mut Reader| -> Result<u16> { Ok(u16::from(r.byte()? & 63)) };
        out.push(match b {
            0..=127 => b,
            192..=223 => ((b & 31) << 6) | next(&mut r)?,
            224..=239 => ((b & 15) << 12) | (next(&mut r)? << 6) | next(&mut r)?,
            _ => bail!("invalid MUTF-8"),
        });
    }
    Ok(out)
}

fn key(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
pub(super) type Proto = (u16, Vec<u16>);
type MethodId = (u16, u32, u16);
pub(super) struct Pool {
    pub strings: Table<Vec<u16>>,
    pub types: Table<u32>,
    pub protos: Table<Proto>,
    pub methods: Table<MethodId>,
    pub shorties: BTreeMap<Proto, u32>,
    bindings: BTreeMap<String, u32>,
}
impl Pool {
    pub fn build(d: &Dex, edits: &[Edit]) -> Result<Self> {
        let mut text = vec![];
        let mut desc = vec![];
        let mut sigs = BTreeMap::new();
        for b in edits.iter().flat_map(|e| e.refs.values()) {
            match b {
                Binding::String(s) => text.push(key(s)),
                Binding::Method(s) => {
                    let f = Signature::parse(s)?;
                    desc.extend([f.class, f.ret]);
                    desc.extend(f.args.iter().copied());
                    text.extend([key(f.name), key(&f.shorty())]);
                    sigs.insert(s, f);
                }
            }
        }
        text.extend(desc.iter().map(|s| key(s)));
        let strings = Table::merge(d.section(1).count, text, |i| utf16(d.raw_string(i)?.1))?;
        let string = |s: &str| strings.ids[&key(s)];
        let types = Table::merge(d.section(2).count, desc.into_iter().map(string), |i| {
            Ok(strings.old(d.row(2, i)?.int()?))
        })?;
        ensure!(types.count <= 65535, "DEX type table full");
        let ty = |s: &str| types.ids[&string(s)] as u16;
        let proto = |s: &Signature| {
            (
                ty(s.ret),
                s.args.iter().map(|arg| ty(arg)).collect::<Vec<_>>(),
            )
        };
        let shorties: BTreeMap<_, _> = sigs
            .values()
            .map(|s| (proto(s), string(&s.shorty())))
            .collect();
        let protos = Table::merge(d.section(3).count, shorties.keys().cloned(), |i| {
            let (ret, mut args) = d.proto(i as u16)?;
            for t in &mut args {
                *t = types.old((*t).into()) as u16;
            }
            Ok((types.old(ret.into()) as u16, args))
        })?;
        ensure!(protos.count <= 65535, "DEX prototype table full");
        let method = |s: &Signature| (ty(s.class), string(s.name), protos.ids[&proto(s)] as u16);
        let methods = Table::merge(d.section(5).count, sigs.values().map(method), |i| {
            let mut r = d.row(5, i)?;
            let c = types.old(r.short()?.into()) as u16;
            let p = protos.old(r.short()?.into()) as u16;
            Ok((c, strings.old(r.int()?), p))
        })?;
        ensure!(
            methods.count <= 65536,
            "DEX method table full ({} references)",
            methods.count
        );
        let bindings = sigs
            .into_iter()
            .map(|(s, f)| (s.clone(), methods.ids[&method(&f)]))
            .collect();
        Ok(Self {
            strings,
            types,
            protos,
            methods,
            shorties,
            bindings,
        })
    }
    pub fn resolve(&self, b: &Binding) -> u32 {
        match b {
            Binding::Method(s) => self.bindings[s],
            Binding::String(s) => self.strings.ids[&key(s)],
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sort_and_share_ids() {
        let table = Table::merge(3, [7, 1, 6, 6, 8], |i| Ok([2, 6, 9][i as usize])).unwrap();
        assert_eq!(table.old(0), 1);
        assert_eq!(table.old(1), 2);
        assert_eq!(table.old(2), 5);
        assert_eq!(table.ids[&6], 2);
        assert_eq!(table.ids[&8], 4);
    }
    #[test]
    fn parse_signature() {
        let sig = Signature::parse("LAA;->a([II[[Lx;)V").unwrap();
        assert_eq!(sig.args, ["[I", "I", "[[Lx;"]);
        assert_eq!(sig.shorty(), "VLIL");
    }
}
