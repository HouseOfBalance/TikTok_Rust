use super::*;

// These are original pool IDs. Both injection sites belong to the same panel
// definition, so the DEX writer can remap them just like the original code.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Speed {
    pub getter: u16,
    pub getter_op: u16,
    pub value: u16,
    pub multiplier: u16,
    pub controller: u16,
    pub setter: u16,
    pub setter_op: u16,
    pub owner: String,
}

// Normalize 35c and 3rc to the range form and the first argument register.
fn invoke(w: &[u16]) -> (u16, u16) {
    match w[0] as u8 {
        0x6e..=0x72 => ((w[0] & 255) + 6, w[2] & 15),
        _ => (w[0] & 255, w[2]),
    }
}

impl Speed {
    pub fn resolve(d: &Dex, m: &Method) -> Result<Self> {
        ensure!(
            m.access & 8 == 0 && m.ret == "V",
            "unexpected speed handler"
        );
        let this = m.regs - m.ins;
        let mut getters = BTreeMap::new();
        let mut fields = BTreeMap::new();
        let mut helpers = vec![];
        let mut setters = vec![];
        for &pc in &m.offsets {
            let w = &m.code[pc..];
            match w[0] as u8 {
                0x54 if w[0] >> 12 == this => {
                    fields.insert((w[0] >> 8) & 15, w[1]);
                }
                0x6e | 0x71 | 0x72 | 0x74 | 0x77 | 0x78 => {
                    let (op, receiver) = invoke(w);
                    let (_, _, params, ret) = d.signature(w[1])?;
                    if op == 0x77 {
                        if params == [AWEME] && ret == "F" {
                            let getter = *getters
                                .get(&receiver)
                                .context("speed helper has no panel Aweme source")?;
                            helpers.push((getter, w[1]));
                        }
                    } else if receiver == this && params.is_empty() && ret == AWEME {
                        if let Some(&result) = w.get(3).filter(|&&r| r as u8 == 0x0c) {
                            getters.insert(result >> 8, (op, w[1]));
                        }
                    } else if params == ["F"] && ret == "V" {
                        if let Some(&field) = fields.get(&receiver) {
                            setters.push((field, op, w[1]));
                        }
                    }
                }
                _ => {}
            }
        }
        let &[(getter, value), (other, multiplier)] = helpers.as_slice() else {
            bail!("expected two speed helpers");
        };
        ensure!(
            getter == other && value != multiplier,
            "ambiguous speed helper sources"
        );
        let &[(controller, setter_op, setter)] = setters.as_slice() else {
            bail!("expected one controller speed setter");
        };
        Ok(Self {
            getter: getter.1,
            getter_op: getter.0,
            value,
            multiplier,
            controller,
            setter,
            setter_op,
            owner: d.signature(value)?.0.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_interface_and_virtual_dispatch_for_high_registers() {
        assert_eq!(invoke(&[0x106e, 1, 7]), (0x74, 7));
        assert_eq!(invoke(&[0x1072, 1, 7]), (0x78, 7));
        assert_eq!(invoke(&[0x0178, 1, 300]), (0x78, 300));
        assert_eq!(invoke(&[0x206e, 1, 0x12]), (0x74, 2));
    }
}
