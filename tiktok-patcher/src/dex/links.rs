//! Link injected instructions against class_data, never just the reference pool.
use super::*;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Links(BTreeSet<(String, u8)>);

impl Links {
    pub fn collect(&mut self, dex: &Dex, edits: &[Edit]) -> Result<()> {
        for edit in edits {
            for pc in offsets(&edit.words)? {
                let w = &edit.words[pc..];
                let op = match w[0] as u8 {
                    op @ (0x54 | 0x6e..=0x72) => op,
                    op @ 0x74..=0x78 => op - 6,
                    _ => continue,
                };
                let sig = match edit.refs.get(&(pc + 1)) {
                    Some(Binding::Method(sig)) => sig.clone(),
                    Some(_) => bail!("invalid invoke binding"),
                    None if op == 0x54 => dex.field(w[1])?,
                    None => dex.method(w[1])?,
                };
                // These two framework calls reuse the original verified virtual
                // call sites. Their definitions live on the Android boot class path.
                if op == 0x6e && matches!(sig.as_str(),
                    "Landroid/content/Intent;->putExtra(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;"
                    | "Ljava/lang/StringBuilder;->append(Ljava/lang/String;)Ljava/lang/StringBuilder;") {
                    continue;
                }
                self.0.insert((sig, op));
            }
        }
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn verify(&self) -> Result<()> {
        if let Some((sig, op)) = self.0.first() {
            bail!("unresolved injected target {sig} (opcode {op:#x})");
        }
        Ok(())
    }

    pub fn resolve(&mut self, dex: &Dex) -> Result<()> {
        // There are only a handful of injected targets, even on a large APK.
        let pending = std::mem::take(&mut self.0);
        for (sig, op) in pending {
            let (owner, member) = sig
                .split_once("->")
                .context("invalid injected descriptor")?;
            let mut class = owner;
            let mut depth = 0;
            loop {
                let Some(def) = dex.definition(class)? else {
                    self.0.insert((format!("{class}->{member}"), op));
                    break;
                };
                let Some(parent) = dex.check_member(def, class, member, op)? else {
                    break;
                };
                depth += 1;
                ensure!(depth <= 64, "cyclic superclass chain for {sig}");
                class = parent;
            }
        }
        Ok(())
    }
}

impl<'a> Dex<'a> {
    fn definition(&self, class: &str) -> Result<Option<Reader<'a>>> {
        if self.has_name(class)? {
            for index in 0..self.section(6).count {
                let mut def = self.row(6, index)?;
                if self.ty(def.int()?.try_into()?)? == class {
                    return Ok(Some(def));
                }
            }
        }
        Ok(None)
    }

    // Return the superclass to search for an inherited instance member.
    fn check_member(
        &self,
        mut def: Reader<'a>,
        class: &str,
        member: &str,
        op: u8,
    ) -> Result<Option<&'a str>> {
        let flags = def.int()?;
        let parent = def.int()?;
        def.take(12)?;
        let data = def.int()?;
        let sig = format!("{class}->{member}");
        if data != 0 {
            let mut r = self.reader(data);
            let sizes = [r.uleb()?, r.uleb()?, r.uleb()?, r.uleb()?];
            for (kind, count) in sizes.into_iter().enumerate() {
                let mut index = 0u32;
                for _ in 0..count {
                    index = index
                        .checked_add(r.uleb()?)
                        .context("member index overflow")?;
                    let access = r.uleb()?;
                    if kind >= 2 {
                        r.uleb()?; // native and abstract methods have no code
                    }
                    if (kind < 2) != (op == 0x54) {
                        continue;
                    }
                    let id = index.try_into()?;
                    let target = if kind < 2 {
                        self.field(id)?
                    } else {
                        self.method(id)?
                    };
                    if target != sig {
                        continue;
                    }
                    let interface = flags & 0x200 != 0;
                    let valid = match op {
                        0x54 => kind == 1,
                        0x6e => kind == 3 && !interface,
                        0x71 => kind == 2,
                        0x72 => kind == 3 && interface,
                        _ => false,
                    };
                    ensure!(
                        valid && flags & 1 != 0 && access & 0xf == if op == 0x71 { 9 } else { 1 },
                        "incompatible injected target {sig} (opcode {op:#x}, access {access:#x})"
                    );
                    return Ok(None);
                }
            }
        }
        if matches!(op, 0x54 | 0x6e) && parent != u32::MAX {
            let ty = self.ty(parent.try_into()?)?;
            if ty != "Ljava/lang/Object;" {
                return Ok(Some(ty));
            }
        }
        bail!("missing declaration for injected target {sig}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shim_requires_exact_descriptor_and_dispatch() -> Result<()> {
        let bytes = crate::shim::build();
        let d = Dex::parse(&bytes)?;
        for (op, name, valid) in [
            (0x71, "getSpeed()F", true),
            (0x77, "getSpeed()F", true),
            (0x6e, "getSpeed()F", false),
            (0x72, "getSpeed()F", false),
            (0x71, "getSpeed()I", false),
            (0x71, "missing()F", false),
        ] {
            let mut links = Links::default();
            let edit = Edit::insert(0, 0, vec![op, 0, 0]).method(1, format!("Lrust/H;->{name}"));
            links.collect(&d, &[edit])?;
            assert_eq!(
                links.resolve(&d).and_then(|_| links.verify()).is_ok(),
                valid
            );
        }
        Ok(())
    }
}
