//! Uniform predicates relative to a selected, potentially empty EXEC mask.
//! Only a matching EXECZ guard can make their VCC branch wave-independent.
use super::*;

impl QuadExec {
    pub(in super::super) fn uniform_vcc(
        &self,
        l: &mut Lowering,
        block: usize,
        defined: &BTreeMap<Reg, Defined>,
    ) -> Option<Value> {
        self.operand(l, block, &Opnd::VccLo, if self.narrow { 1 } else { 2 }, defined)?.uniform
    }

    pub(in super::super) fn guarded_vcc(
        &self,
        l: &mut Lowering,
        block: usize,
        defined: &BTreeMap<Reg, Defined>,
        guarded: bool,
    ) -> Option<Value> {
        let mask = self.operand(l, block, &Opnd::VccLo, if self.narrow { 1 } else { 2 }, defined)?;
        mask.uniform.or_else(|| {
            let &(exec, predicate) = self.relative_conditions.get(&mask.bit)?;
            (guarded && exec == self.exec.bit).then_some(predicate)
        })
    }

    /// Evaluate a proven uniform comparison without predicating its result.
    /// Restore every temporary substitution before lowering the guest compare.
    pub(super) fn unmasked_comparison(&self, l: &mut Lowering, block: usize, ins: &Insn) -> Result<Value, String> {
        let mut inputs = BTreeMap::new();
        for source in &ins.src[..2] {
            if let Opnd::Vgpr(n) = *source {
                let scalar = self.scalar_value(l, block, n).ok_or("direct: missing uniform comparison input")?;
                inputs.insert(Reg::V(n), (l.body.read(Reg::V(n), block), scalar));
            }
        }
        let dst = l.reg(&ins.dst[0])?;
        let mut outputs = vec![(dst, l.body.read(dst, block))];
        let high = if let Opnd::Sgpr(n) = ins.dst[0] { Reg::S(n + 1) } else { Reg::VccHi };
        outputs.push((high, l.body.read(high, block)));
        let one = l.dx.i32(1);
        l.body.write(Reg::ExecLo, block, one);
        for (&reg, &(_, scalar)) in &inputs {
            l.body.write(reg, block, scalar);
        }
        l.instruction(l.current, block)?;
        let predicate = l.body.read(dst, block);
        for (reg, (prior, _)) in inputs {
            l.body.write(reg, block, prior);
        }
        for (reg, prior) in outputs {
            l.body.write(reg, block, prior);
        }
        l.body.write(Reg::ExecLo, block, self.exec.bit);
        Ok(predicate)
    }

    /// ANDing a comparison with the same EXEC leaves its relative predicate
    /// intact. Other mask operations need their own proof.
    pub(super) fn intersect_condition(
        &mut self,
        l: &mut Lowering,
        block: usize,
        ins: &Insn,
        bit: Value,
        defined: &BTreeMap<Reg, Defined>,
    ) {
        if !matches!(ins.mnemonic.as_str(), "s_and_b32" | "s_and_b64") {
            return;
        }
        let words = if self.narrow { 1 } else { 2 };
        let [a, b] = ins.src.as_slice() else { return };
        let (Some(a), Some(b)) = (self.operand(l, block, a, words, defined), self.operand(l, block, b, words, defined))
        else {
            return;
        };
        for (exec, predicate) in [(a, b), (b, a)] {
            if exec.bit == self.exec.bit
                && let Some(&(base, truth)) = self.relative_conditions.get(&predicate.bit)
                && base == exec.bit
            {
                self.relative_conditions.insert(bit, (base, truth));
                return;
            }
        }
    }
}
