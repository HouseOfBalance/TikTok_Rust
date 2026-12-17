//! Standard single-file DEX. Tables are borrowed, code is decoded one method at a time.
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;

mod code;
mod pool;
mod write;
use code::offsets;

pub struct Dex<'a> {
    data: &'a [u8],
    sections: BTreeMap<u16, Section>,
}

#[derive(Clone, Copy, Default)]
struct Section {
    count: u32,
    offset: u32,
}

pub struct Method<'a> {
    pub id: u16,
    pub class: &'a str,
    pub name: &'a str,
    pub access: u32,
    pub params: Vec<&'a str>,
    pub ret: &'a str,
    pub regs: u16,
    pub ins: u16,
    pub code: Vec<u16>,
    pub offsets: Vec<usize>,
}

#[derive(Debug, Clone)]
enum Binding {
    Method(String),
    String(String),
}

/// Positions are original code-unit offsets. Bindings point to operands in the inserted words.
#[derive(Debug, Clone)]
pub struct Edit {
    id: u16,
    pc: usize,
    remove: usize,
    words: Vec<u16>,
    refs: BTreeMap<usize, Binding>,
    extra_register: bool,
}
impl Edit {
    pub fn insert(id: u16, pc: usize, words: Vec<u16>) -> Self {
        Self::replace(id, pc, 0, words)
    }
    pub fn replace(id: u16, pc: usize, remove: usize, words: Vec<u16>) -> Self {
        Self {
            id,
            pc,
            remove,
            words,
            refs: BTreeMap::new(),
            extra_register: false,
        }
    }
    pub fn extra_register(mut self) -> Self {
        self.extra_register = true;
        self
    }
    pub fn method(mut self, operand: usize, signature: impl Into<String>) -> Self {
        self.refs.insert(operand, Binding::Method(signature.into()));
        self
    }
    pub fn string(mut self, operand: usize, value: impl Into<String>) -> Self {
        self.refs.insert(operand, Binding::String(value.into()));
        self
    }
}

#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let part = self
            .data
            .get(self.pos..)
            .and_then(|b| b.get(..n))
            .context("truncated dex")?;
        self.pos += n;
        Ok(part)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn short(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into()?))
    }
    fn int(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }
    fn leb(&mut self, signed: bool) -> Result<u32> {
        let mut n = 0;
        for shift in (0..32).step_by(7) {
            let b = self.byte()?;
            n |= u32::from(b & 127) << shift;
            if b < 128 {
                if signed && b & 64 != 0 && shift < 28 {
                    n |= u32::MAX << (shift + 7);
                }
                return Ok(n);
            }
        }
        bail!("bad DEX leb128")
    }
    fn uleb(&mut self) -> Result<u32> {
        self.leb(false)
    }
    fn align(&mut self) {
        self.pos = (self.pos + 3) & !3;
    }
    fn units(&mut self, n: u32) -> Result<Vec<u16>> {
        Ok(self
            .take((n as usize).checked_mul(2).context("DEX size overflow")?)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&x| u16::from_le_bytes(x))
            .collect())
    }
}
const WIDTH: [usize; 9] = [112, 4, 4, 12, 8, 8, 32, 4, 8];

impl<'a> Dex<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        ensure!(
            data.len() >= 112
                && &data[..4] == b"dex\n"
                && data[7] == 0
                && matches!(&data[4..7], b"035" | b"037" | b"038" | b"039" | b"040"),
            "unsupported DEX header"
        );
        let mut header = Reader { data, pos: 32 };
        ensure!(
            header.int()? as usize == data.len()
                && header.int()? == 112
                && header.int()? == 0x12345678,
            "invalid DEX dimensions or endianness"
        );
        ensure!(
            header.int()? == 0 && header.int()? == 0,
            "linked DEX unsupported"
        );
        let mut map = Reader {
            data,
            pos: header.int()? as usize,
        };
        let mut sections = BTreeMap::new();
        for _ in 0..map.int()? {
            let kind = map.short()?;
            map.short()?;
            let count = map.int()?;
            let offset = map.int()?;
            let width = WIDTH.get(kind as usize).copied().unwrap_or(1);
            ensure!(
                offset as usize <= data.len()
                    && count as usize <= (data.len() - offset as usize) / width,
                "invalid DEX section {kind:x}"
            );
            ensure!(
                sections.insert(kind, Section { count, offset }).is_none(),
                "duplicate DEX section"
            );
        }
        let dex = Self { data, sections };
        for kind in 1..=6 {
            let s = dex.section(kind);
            ensure!(
                s.count == header.int()? && s.offset == header.int()?,
                "DEX map mismatch for table {kind}"
            );
            if (2..=5).contains(&kind) {
                ensure!(s.count <= 65536, "DEX ID overflow");
            }
        }
        Ok(dex)
    }

    fn reader(&self, offset: u32) -> Reader<'a> {
        Reader {
            data: self.data,
            pos: offset as usize,
        }
    }
    fn section(&self, kind: u16) -> Section {
        self.sections.get(&kind).copied().unwrap_or_default()
    }
    fn row(&self, kind: u16, id: u32) -> Result<Reader<'a>> {
        let s = self.section(kind);
        ensure!(id < s.count, "invalid DEX id {id} in table {kind}");
        Ok(Reader {
            data: self.data,
            pos: s.offset as usize + WIDTH[kind as usize] * id as usize,
        })
    }
    fn raw_string(&self, id: u32) -> Result<(u32, &'a [u8])> {
        let mut s = self.reader(self.row(1, id)?.int()?);
        let n = s.uleb()?;
        let tail = &self.data[s.pos..];
        let end = tail
            .iter()
            .position(|&b| b == 0)
            .context("unterminated DEX string")?;
        Ok((n, &tail[..end]))
    }
    // Binary search the sorted string IDs without materializing the pool.
    pub fn has_name(&self, name: &str) -> Result<bool> {
        let mut lo = 0;
        let mut hi = self.section(1).count;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let units = pool::utf16(self.raw_string(mid)?.1)?;
            match units.into_iter().cmp(name.encode_utf16()) {
                std::cmp::Ordering::Equal => return Ok(true),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        Ok(false)
    }
    /// Match fingerprints on regular UTF-8. The writer preserves all MUTF-8 bytes.
    pub fn string(&self, id: u32) -> Result<&'a str> {
        Ok(std::str::from_utf8(self.raw_string(id)?.1).unwrap_or("\u{fffd}"))
    }
    pub fn ty(&self, id: u16) -> Result<&'a str> {
        self.string(self.row(2, id.into())?.int()?)
    }
    pub fn field(&self, id: u16) -> Result<String> {
        let mut r = self.row(4, id.into())?;
        let class = self.ty(r.short()?)?;
        let ty = self.ty(r.short()?)?;
        Ok(format!("{class}->{}:{ty}", self.string(r.int()?)?))
    }
    pub fn find_field(&self, signature: &str) -> Result<u16> {
        for i in 0..self.section(4).count {
            if self.field(i as u16)? == signature {
                return Ok(i as u16);
            }
        }
        bail!("field {signature} not found")
    }
    pub fn method_name(&self, id: u16) -> Result<&'a str> {
        let mut r = self.row(5, id.into())?;
        r.take(4)?;
        self.string(r.int()?)
    }
    pub fn method_count(&self) -> usize {
        self.section(5).count as usize
    }
    fn proto(&self, id: u16) -> Result<(u16, Vec<u16>)> {
        let mut p = self.row(3, id.into())?;
        p.int()?;
        let ret = p.int()?.try_into()?;
        let off = p.int()?;
        let args = if off == 0 {
            Vec::new()
        } else {
            let mut r = self.reader(off);
            let n = r.int()?;
            r.units(n)?
        };
        Ok((ret, args))
    }
    fn signature(&self, id: u16) -> Result<(&'a str, &'a str, Vec<&'a str>, &'a str)> {
        let mut r = self.row(5, id.into())?;
        let class = self.ty(r.short()?)?;
        let (ret, args) = self.proto(r.short()?)?;
        let name = self.string(r.int()?)?;
        Ok((
            class,
            name,
            args.into_iter()
                .map(|t| self.ty(t))
                .collect::<Result<_>>()?,
            self.ty(ret)?,
        ))
    }
    pub fn method(&self, id: u16) -> Result<String> {
        let (class, name, args, ret) = self.signature(id)?;
        Ok(format!("{class}->{name}({}){ret}", args.concat()))
    }
    pub fn visit(&self, mut visit: impl FnMut(&Method<'a>) -> Result<()>) -> Result<()> {
        for class in 0..self.section(6).count {
            let mut def = self.row(6, class)?;
            def.take(24)?;
            let data = def.int()?;
            if data == 0 {
                continue;
            }
            let mut r = self.reader(data);
            let (sf, ifields, direct, virt) = (r.uleb()?, r.uleb()?, r.uleb()?, r.uleb()?);
            for _ in 0..sf.saturating_add(ifields) {
                r.uleb()?;
                r.uleb()?;
            }
            for n in [direct, virt] {
                let mut index = 0u32;
                for _ in 0..n {
                    index = index
                        .checked_add(r.uleb()?)
                        .context("invalid method diff")?;
                    let id = index.try_into()?;
                    let access = r.uleb()?;
                    let off = r.uleb()?;
                    if off == 0 {
                        continue;
                    }
                    let (class, name, params, ret) = self.signature(id)?;
                    let mut body = self.reader(off);
                    let regs = body.short()?;
                    let ins = body.short()?;
                    ensure!(regs >= ins, "invalid DEX register count");
                    body.take(8)?;
                    let len = body.int()?;
                    let code = body.units(len)?;
                    let offsets = offsets(&code)?;
                    visit(&Method {
                        id,
                        class,
                        name,
                        access,
                        params,
                        ret,
                        regs,
                        ins,
                        code,
                        offsets,
                    })?;
                }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_truncated_header() {
        assert!(Dex::parse(b"dex\n038\0").is_err());
    }
    #[test]
    fn instruction_boundaries() {
        assert_eq!(
            offsets(&[0x31, 0, 0x71, 0, 0, 0x0e, 0x100, 1, 0, 0, 1, 0]).unwrap(),
            [0, 2, 5, 6]
        );
        assert!(offsets(&[0x300, 4, 0xffff, 0xffff]).is_err());
        assert!(offsets(&[0x71, 0]).is_err());
    }

    #[test]
    fn rewrites_shim_with_new_ids_and_branch_to_original_code() -> Result<()> {
        use sha1::{Digest, Sha1};
        let input = crate::shim::build();
        let dex = Dex::parse(&input)?;
        assert!(dex.has_name("onClick")?);
        assert!(!dex.has_name("notPresent")?);
        let mut loader = None;
        dex.visit(|m| {
            if m.name == "<clinit>" {
                loader = Some(m.id);
            }
            Ok(())
        })?;
        let id = loader.unwrap();
        let edit = Edit::insert(id, 0, vec![0x71, 0, 0, 0xa, 0x38, 4, 0x1012, 0xe])
            .method(1, "LAA;->a()Z");
        let out = dex.rewrite(vec![edit])?;
        assert_eq!(&out[12..32], &Sha1::digest(&out[32..])[..]);
        assert_eq!(&out[8..12], adler2::adler32_slice(&out[12..]).to_le_bytes());
        let dex = Dex::parse(&out)?;
        let mut checked = false;
        dex.visit(|m| {
            if m.name == "<clinit>" {
                checked = true;
                assert_eq!(dex.method(m.code[1])?, "LAA;->a()Z");
                let target = 4 + m.code[5] as usize;
                assert_eq!(m.code[target], 0x1a);
                assert_eq!(dex.string(m.code[target + 1].into())?, "tiktok_core");
                assert_eq!(
                    dex.method(m.code[target + 3])?,
                    "Ljava/lang/System;->loadLibrary(Ljava/lang/String;)V"
                );
            }
            Ok(())
        })?;
        assert!(checked);
        Ok(())
    }

    #[test]
    fn rejects_out_of_range_ids_and_branches() -> Result<()> {
        let input = crate::shim::build();
        let dex = Dex::parse(&input)?;
        let mut id = None;
        dex.visit(|m| {
            id = Some(m.id);
            Ok(())
        })?;
        for words in [vec![0x71, u16::MAX, 0], vec![0x38, 3], vec![0x38, 1]] {
            assert!(
                dex.rewrite(vec![Edit::insert(id.unwrap(), 0, words.clone())])
                    .is_err(),
                "{words:?}"
            );
        }
        assert!(dex.method(u16::MAX).is_err());
        assert!(dex.string(u32::MAX).is_err());
        Ok(())
    }
}
