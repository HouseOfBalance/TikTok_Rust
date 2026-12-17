use super::*;

fn wide(words: &[u16], at: usize) -> u32 {
    u32::from(words[at]) | (u32::from(words[at + 1]) << 16)
}

pub(super) fn offsets(code: &[u16]) -> Result<Vec<usize>> {
    let mut offsets = Vec::new();
    let mut pc = 0;
    while pc < code.len() {
        offsets.push(pc);
        let w = &code[pc..];
        let width = match w[0] as u8 {
            0 if w[0] != 0 => {
                ensure!(w.len() >= 4, "truncated DEX payload");
                match w[0] {
                    0x100 => 4 + 2 * w[1] as usize,
                    0x200 => 2 + 4 * w[1] as usize,
                    0x300 => {
                        usize::try_from(4 + (u64::from(w[1]) * u64::from(wide(w, 2))).div_ceil(2))?
                    }
                    _ => bail!("unknown DEX payload"),
                }
            }
            0x00
            | 0x01
            | 0x04
            | 0x07
            | 0x0a..=0x12
            | 0x1d
            | 0x1e
            | 0x21
            | 0x27
            | 0x28
            | 0x7b..=0x8f
            | 0xb0..=0xcf => 1,
            0x02
            | 0x05
            | 0x08
            | 0x13
            | 0x15
            | 0x16
            | 0x19
            | 0x1a
            | 0x1c
            | 0x1f
            | 0x20
            | 0x22
            | 0x23
            | 0x29
            | 0x2d..=0x3d
            | 0x44..=0x6d
            | 0x90..=0xaf
            | 0xd0..=0xe2
            | 0xfe
            | 0xff => 2,
            0x03
            | 0x06
            | 0x09
            | 0x14
            | 0x17
            | 0x1b
            | 0x24..=0x26
            | 0x2a..=0x2c
            | 0x6e..=0x72
            | 0x74..=0x78
            | 0xfc
            | 0xfd => 3,
            0xfa | 0xfb => 4,
            0x18 => 5,
            op => bail!("unsupported DEX opcode 0x{op:02x}"),
        };
        ensure!(width <= w.len(), "truncated DEX instruction");
        pc += width;
    }
    Ok(offsets)
}

use pool::Pool;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Positions(Vec<usize>);
impl Positions {
    pub fn pc(&self, old: u32) -> Result<u32> {
        if self.0.is_empty() {
            return Ok(old);
        }
        let pc = *self
            .0
            .get(old as usize)
            .context("target outside DEX code")?;
        ensure!(pc != usize::MAX, "target inside replaced instruction");
        Ok(pc.try_into()?)
    }
}

fn put_wide(w: &mut [u16], index: usize, value: u32) {
    w[index] = value as u16;
    w[index + 1] = (value >> 16) as u16;
}

fn branch_delta(w: &[u16]) -> i32 {
    match w[0] as u8 {
        0x28 => (w[0] >> 8) as i8 as i32,
        0x29 | 0x32..=0x3d => w[1] as i16 as i32,
        _ => wide(w, 1) as i32,
    }
}
fn relocate(code: &[u16], edits: &[Edit]) -> Result<(Vec<u16>, Positions)> {
    let mut boundaries = offsets(code)?;
    boundaries.push(code.len());
    let mut expand = BTreeSet::new();
    loop {
        let mut remaining = edits.iter().peekable();
        let mut resume = 0;
        let mut out = vec![];
        let mut branches = vec![];
        let mut map = Positions(vec![usize::MAX; code.len() + 1]);
        for (i, &pc) in boundaries.iter().enumerate() {
            if pc < resume {
                continue;
            }
            while let Some(e) = remaining.next_if(|e| e.pc == pc) {
                ensure!(pc >= resume, "overlapping DEX edits at {pc}");
                resume = pc.checked_add(e.remove).context("invalid edit size")?;
                ensure!(
                    boundaries.binary_search(&resume).is_ok(),
                    "partial instruction removed at {pc}"
                );
                if e.remove != 0 {
                    map.0[pc] = out.len();
                }
                out.extend_from_slice(&e.words);
            }
            if pc < resume {
                continue;
            }
            if pc == code.len() {
                map.0[pc] = out.len();
                break;
            }
            let w = &code[pc..boundaries[i + 1]];
            if w[0] as u8 == 0 && w[0] != 0 && out.len() % 2 == 1 {
                out.push(0);
            }
            map.0[pc] = out.len();
            let op = w[0] as u8;
            match op {
                0x26 | 0x28..=0x2c | 0x32..=0x3d => {
                    let delta = branch_delta(w);
                    let target = (pc as u32)
                        .checked_add_signed(delta)
                        .context("negative DEX branch")?;
                    branches.push((pc, target));
                    if expand.contains(&pc) {
                        if op >= 0x32 {
                            out.extend([w[0] ^ 1, 5]);
                        }
                        out.extend([0x2a, 0, 0]);
                        continue;
                    }
                }
                _ => {}
            }
            out.extend_from_slice(w);
        }
        ensure!(remaining.next().is_none(), "overlapping or unaligned edit");
        let mut retry = false;
        for (pc, target) in branches {
            let orig = map.0[pc];
            let pos = map.pc(target)? as usize;
            ensure!(pos < out.len(), "branch outside DEX code");
            let mut at = orig;
            if expand.contains(&pc) && code[pc] as u8 >= 0x32 {
                at += 2;
            }
            let delta = i32::try_from(pos as i64 - at as i64)?;
            match out[at] as u8 {
                0x28 if i8::try_from(delta).is_ok() => out[at] = 0x28 | ((delta as u16) << 8),
                0x29 | 0x32..=0x3d if i16::try_from(delta).is_ok() => out[at + 1] = delta as u16,
                0x28 | 0x29 | 0x32..=0x3d => {
                    expand.insert(pc);
                    retry = true;
                }
                op => {
                    put_wide(&mut out, at + 1, delta as u32);
                    if op == 0x2b || op == 0x2c {
                        let base = target as usize;
                        ensure!(
                            code.get(base) == Some(&(if op == 0x2b { 0x100 } else { 0x200 })),
                            "bad DEX switch"
                        );
                        let n = code[base + 1] as usize;
                        let start = if op == 0x2b { 4 } else { 2 + 2 * n };
                        ensure!(pos + start + 2 * n <= out.len(), "switch payload removed");
                        for j in (start..start + 2 * n).step_by(2) {
                            let dst = (pc as u32)
                                .checked_add_signed(wide(code, base + j) as i32)
                                .context("bad switch target")?;
                            put_wide(&mut out, pos + j, map.pc(dst)?.wrapping_sub(orig as u32));
                        }
                    }
                }
            }
        }
        if !retry {
            return Ok((out, map));
        }
    }
}

// Edits use original IDs unless an operand has a symbolic binding.
fn remap(
    pool: &Pool,
    words: &mut [u16],
    mut refs: BTreeMap<usize, Binding>,
    edits: &mut Vec<Edit>,
    original: bool,
) -> Result<()> {
    let boundaries = offsets(words)?;
    for &pc in &boundaries {
        let w = &mut words[pc..];
        let op = w[0] as u8;

        if !original && matches!(op,0x28..=0x2a|0x32..=0x3d) {
            let delta = branch_delta(w);
            let target = (pc as u32)
                .checked_add_signed(delta)
                .context("negative edit branch")? as usize;
            // A branch to the end of an insertion continues at the original instruction.
            ensure!(
                target == pc + w.len() || boundaries.binary_search(&target).is_ok(),
                "invalid inserted branch target"
            );
        }
        if matches!(op, 0xfa | 0xfb) {
            w[3] = pool.protos.old(w[3].into()).try_into()?;
            ensure!(
                u32::from(w[3]) < pool.protos.count,
                "invalid polymorphic prototype"
            );
        }
        let index = match op {
            0x1a => pool.strings.old(w[1].into()),
            0x1b => pool.strings.old(wide(w, 1)),
            0x1c | 0x1f | 0x20 | 0x22..=0x25 => pool.types.old(w[1].into()),
            0x6e..=0x72 | 0x74..=0x78 | 0xfa | 0xfb => pool.methods.old(w[1].into()),
            0xff => pool.protos.old(w[1].into()),
            _ => continue,
        };
        let value = if let Some(binding) = refs.remove(&(pc + 1)) {
            ensure!(
                matches!((op,&binding),(0x1a|0x1b,Binding::String(_))|(0x6e..=0x72|0x74..=0x78|0xfa|0xfb,Binding::Method(_))),
                "wrong DEX operand kind"
            );
            pool.resolve(&binding)
        } else {
            index
        };

        let count = match op {
            0x1a | 0x1b => pool.strings.count,
            0x1c | 0x1f | 0x20 | 0x22..=0x25 => pool.types.count,
            0xff => pool.protos.count,
            _ => pool.methods.count,
        };
        ensure!(
            value < count,
            "invalid DEX operand {value} in opcode {op:x}"
        );
        if op == 0x1b {
            put_wide(w, 1, value);
        } else if op == 0x1a && value > 65535 && original {
            if !edits
                .iter()
                .any(|e| pc >= e.pc && pc < e.pc.saturating_add(e.remove))
            {
                edits.push(Edit::replace(
                    0,
                    pc,
                    2,
                    vec![w[0] + 1, value as u16, (value >> 16) as u16],
                ));
            }
        } else {
            w[1] = value
                .try_into()
                .context("DEX ID too large, use const-string/jumbo")?;
        }
    }
    ensure!(refs.is_empty(), "unbound DEX operand");
    Ok(())
}
pub(super) fn patch(
    pool: &Pool,
    mut words: Vec<u16>,
    mut edits: Vec<Edit>,
) -> Result<(Vec<u16>, Positions)> {
    for e in &mut edits {
        remap(
            pool,
            &mut e.words,
            std::mem::take(&mut e.refs),
            &mut vec![],
            false,
        )?;
    }
    remap(pool, &mut words, BTreeMap::new(), &mut edits, true)?;
    if edits.is_empty() {
        return Ok((words, Positions::default()));
    }
    edits.sort_by_key(|e| (e.pc, e.remove));
    relocate(&words, &edits)
}
impl Positions {
    pub fn unchanged(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widen_goto_when_insertion_pushes_target_past_127() {
        let (words, map) =
            relocate(&[0x0228, 0, 0x0e], &[Edit::insert(0, 1, vec![0; 126])]).unwrap();
        assert_eq!(&words[..3], &[0x2a, 130, 0]);
        assert_eq!(map.pc(2).unwrap(), 130);
    }
    #[test]
    fn switch_payload_and_targets_move_independently() {
        let original = [0x002b, 4, 0, 0x0e, 0x100, 1, 0, 0, 3, 0];
        let (words, _) = relocate(&original, &[Edit::insert(0, 3, vec![0])]).unwrap();
        assert_eq!(words[1], 6);
        assert_eq!(words[10], 4);
    }
}
