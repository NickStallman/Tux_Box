//! Prove that a forward region cannot enable a quad outside its entry EXEC.
//! WQM may enable neighbors within those quads. Scalar outputs still
//! need the resource guard's invalidation at the join; they are wave values.
use super::{Enc, Insn, Opnd, branch};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bound {
    Empty,
    Entry,
    Unknown,
}

impl Bound {
    fn join(self, other: Self) -> Self {
        if self == other {
            self
        } else if self == Self::Unknown || other == Self::Unknown {
            Self::Unknown
        } else {
            Self::Entry
        }
    }

    fn and(self, other: Self) -> Self {
        if self == Self::Empty || other == Self::Empty {
            Self::Empty
        } else if self == Self::Entry || other == Self::Entry {
            Self::Entry
        } else {
            Self::Unknown
        }
    }
}

type State = [Bound; 128];

fn register(op: &Opnd) -> Option<usize> {
    match *op {
        Opnd::Sgpr(n) => Some(usize::from(n)),
        Opnd::VccLo => Some(106),
        Opnd::VccHi => Some(107),
        Opnd::ExecLo => Some(126),
        Opnd::ExecHi => Some(127),
        Opnd::Vgpr(_)
        | Opnd::M0
        | Opnd::Scc
        | Opnd::Null
        | Opnd::ConstInt(_)
        | Opnd::ConstF32(_)
        | Opnd::Literal(_)
        | Opnd::Raw(_)
        | Opnd::Temp(_) => None,
    }
}

fn operand(state: &State, op: &Opnd, high: usize) -> Bound {
    if matches!(op, Opnd::ConstInt(0) | Opnd::Literal(0)) {
        return Bound::Empty;
    }
    register(op).and_then(|n| state.get(n + high)).copied().unwrap_or(Bound::Unknown)
}

fn transfer(state: &mut State, ins: &Insn, narrow: bool) -> Option<()> {
    if (ins.mnemonic.contains("saveexec")
        && !matches!(ins.mnemonic.as_str(), "s_and_saveexec_b32" | "s_and_saveexec_b64"))
        || ins.mnemonic.contains("wrexec")
    {
        return None;
    }
    let old = *state;
    // Partial and multiword writes invalidate their entire physical extent.
    for n in 0..106 {
        if crate::rdna2::clobbers_scalar(ins, n) {
            state[usize::from(n)] = Bound::Unknown;
        }
    }
    for dst in &ins.dst {
        if let Some(n) = register(dst) {
            state[n] = Bound::Unknown;
            if ins.mnemonic.ends_with("64") && n + 1 < state.len() {
                state[n + 1] = Bound::Unknown;
            }
            if *dst == Opnd::VccLo && !narrow {
                state[107] = Bound::Unknown;
            }
        }
    }
    let m = ins.mnemonic.as_str();
    if m.starts_with("v_cmpx_") {
        // GFX10 CMPX changes EXEC, not VCC. The decoder's printed VCC
        // operand must not manufacture a new mask provenance for it.
        state[106..108].copy_from_slice(&old[106..108]);
        state[126..128].copy_from_slice(&old[126..128]);
    } else if m.starts_with("v_cmp_") && matches!(ins.enc, Enc::Vopc | Enc::Vop3) {
        let dst = register(ins.dst.first()?)?;
        for k in 0..if narrow { 1 } else { 2 } {
            *state.get_mut(dst + k)? = old[126 + k];
        }
    } else if matches!(ins.enc, Enc::Sop1 | Enc::Sop2) {
        let width = if m.ends_with("_b64") { 2 } else { 1 };
        if let Some(dst) = ins.dst.first().and_then(register) {
            for k in 0..width {
                let a = ins.src.first().map_or(Bound::Unknown, |op| operand(&old, op, k));
                let b = ins.src.get(1).map_or(Bound::Unknown, |op| operand(&old, op, k));
                let value = match m {
                    "s_mov_b32" | "s_mov_b64" => a,
                    "s_wqm_b32" | "s_wqm_b64" => a,
                    "s_and_b32" | "s_and_b64" => a.and(b),
                    "s_andn2_b32" | "s_andn2_b64" => a,
                    "s_or_b32" | "s_or_b64" | "s_xor_b32" | "s_xor_b64" => a.join(b),
                    "s_cselect_b32" | "s_cselect_b64" => a.join(b),
                    "s_and_saveexec_b32" | "s_and_saveexec_b64" => {
                        state[126 + k] = old[126 + k].and(a);
                        old[126 + k]
                    }
                    _ => Bound::Unknown,
                };
                *state.get_mut(dst + k)? = value;
            }
        }
    }
    (state[126] != Bound::Unknown && (narrow || state[127] != Bound::Unknown)).then_some(())
}

/// Every reachable instruction executes within the entry mask's quads. Both
/// successors of a conditional branch are considered; joins retain only the
/// bounds established by all incoming paths. Back edges need a loop proof.
pub(super) fn bounded(code: &[Insn], start: usize, end: usize, narrow: bool) -> bool {
    if start > end || end >= code.len() {
        return false;
    }
    let mut entry = [Bound::Unknown; 128];
    entry[126] = Bound::Entry;
    entry[127] = if narrow { Bound::Empty } else { Bound::Entry };
    let mut incoming = vec![None; end - start + 1];
    incoming[0] = Some(entry);
    for at in start..end {
        let Some(mut state) = incoming[at - start] else { continue };
        let ins = &code[at];
        if ins.enc == Enc::Exp
            || ins.mnemonic.starts_with("s_setreg")
            || ins.dst.contains(&Opnd::M0)
                && !(ins.mnemonic == "s_mov_b32" && matches!(ins.src.as_slice(), [Opnd::Sgpr(_)]))
            || matches!(ins.mnemonic.as_str(), "s_endpgm" | "s_barrier" | "s_swappc_b64" | "s_setpc_b64")
        {
            return false;
        }
        if transfer(&mut state, ins, narrow).is_none() {
            return false;
        }
        let jump = ins.mnemonic == "s_branch";
        let conditional =
            branch::conditional(ins) || matches!(ins.mnemonic.as_str(), "s_cbranch_execz" | "s_cbranch_execnz");
        let target = if jump || conditional {
            let Ok(target) = branch::target(code, ins) else { return false };
            if target <= at || target > end {
                return false;
            }
            Some(target)
        } else {
            None
        };
        for next in target.into_iter().chain((!jump).then_some(at + 1)) {
            let merged = &mut incoming[next - start];
            if let Some(prior) = merged {
                for (dst, value) in prior.iter_mut().zip(state) {
                    *dst = dst.join(value);
                }
            } else {
                *merged = Some(state);
            }
        }
    }
    incoming[end - start].is_some()
}

#[cfg(test)]
#[path = "../../../tests/hlsl/pixel_mask_flow.rs"]
mod tests;
