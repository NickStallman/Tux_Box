//! Single-entry pixel loops with scalar or wave-uniform VCC exits.
//! Each lane keeps its own accumulated VGPRs.
use super::*;

pub(in super::super) fn latches(code: &[Insn]) -> BTreeMap<usize, usize> {
    code.iter()
        .enumerate()
        .filter_map(|(i, ins)| {
            if ins.aux.imm >= 0
                || !matches!(
                    ins.mnemonic.as_str(),
                    "s_cbranch_vccnz" | "s_cbranch_vccz" | "s_cbranch_scc0" | "s_cbranch_scc1"
                )
            {
                return None;
            }
            let head = branch::target(code, ins).ok()?;
            (head < i).then_some((head, i))
        })
        .collect()
}

impl QuadExec {
    pub(in super::super) fn loop_header(
        &mut self,
        l: &mut Lowering,
        before: usize,
        latch: usize,
        defined: &mut BTreeMap<Reg, Defined>,
    ) -> Option<usize> {
        let scalar_loop = matches!(l.em.insns[latch].mnemonic.as_str(), "s_cbranch_scc0" | "s_cbranch_scc1");
        let full = self.exec.lanes == Lanes::All || scalar_loop && self.exec.lanes == Lanes::SurvivorQuads;
        if !(full || scalar_loop && matches!(self.exec.lanes, Lanes::Coverage | Lanes::Survivors)) {
            return None;
        }
        let body = &l.em.insns[l.current..latch];
        let and = if self.narrow { "s_and_b32" } else { "s_and_b64" };
        let mut scalar_writes = BTreeSet::new();
        for (i, ins) in body.iter().enumerate() {
            let numeric = matches!(ins.dst.as_slice(), [Opnd::Vgpr(_)])
                && (uniform_alu_sources(ins).is_some() || scalar_loop && ins.mnemonic == "v_fma_mix_f32");
            let sample = (full && ins.mnemonic == "image_sample"
                || scalar_loop
                    && matches!(ins.mnemonic.as_str(), "image_sample_l" | "image_sample_lz" | "image_sample_d"))
                && ins.enc == Enc::Mimg
                && ins.raw[1] >> 31 == 0
                && matches!(ins.dst.as_slice(), [Opnd::Vgpr(_)]);
            let scalar =
                scalar_loop && matches!(ins.dst.as_slice(), [Opnd::Sgpr(_)]) && super::super::alu::scalar_word_alu(ins);
            let scalar_compare = scalar_loop && ins.enc == Enc::Sopc && ins.mnemonic.starts_with("s_cmp_");
            let scalar_load = scalar_loop
                && ins.enc == Enc::Smem
                && (8..=12).contains(&ins.op)
                && matches!(
                    l.em.res.get(&(l.current + i)).map(Vec::as_slice),
                    Some([Res::Cb(_) | Res::Raw(_, false) | Res::Buf(_, false)])
                );
            if let [Opnd::Sgpr(dst)] = ins.dst.as_slice() {
                let width = if ins.enc == Enc::Smem { 1 << (ins.op % 8) } else { 1 };
                scalar_writes.extend((*dst..dst.checked_add(width)?).map(Reg::S));
            }
            let compare = ins.mnemonic.starts_with("v_cmp_")
                && ins.mnemonic.ends_with("32")
                && matches!(ins.enc, Enc::Vopc | Enc::Vop3)
                && ins.dst == [Opnd::VccLo]
                && ins.aux.sdwa.is_none();
            let mask = ins.mnemonic == and && ins.dst == [Opnd::VccLo] && ins.src == [Opnd::ExecLo, Opnd::VccLo];
            if l.em.epilog_pack.contains_key(&(l.current + i))
                || !(numeric
                    || sample
                    || scalar
                    || scalar_compare
                    || scalar_load
                    || compare
                    || mask
                    || matches!(ins.mnemonic.as_str(), "s_waitcnt" | "s_nop" | "v_nop"))
            {
                return None;
            }
        }
        // These writes are numeric on every trip. A descriptor or saved mask
        // in the same scalar registers cannot retain its entry interpretation.
        self.forget_guard_writes(&scalar_writes);
        defined.retain(|reg, value| !scalar_writes.contains(reg) || *value == Defined::Word);
        // A header phi is uniform only when both its incoming values are
        // uniform. Remove a candidate if any update can introduce lane data,
        // then propagate the loss through its dependent registers.
        let mut uniform: BTreeSet<_> =
            self.broadcasts.keys().copied().filter(|&n| self.scalar_value(l, before, n).is_some()).collect();
        loop {
            let count = uniform.len();
            for ins in body {
                let [Opnd::Vgpr(dst)] = ins.dst.as_slice() else { continue };
                if ins.mnemonic == "v_nop" {
                    continue;
                }
                let stays_uniform = uniform_alu_sources(ins).is_some_and(|mut src| {
                    src.all(|op| match op {
                        Opnd::Vgpr(n) => uniform.contains(n),
                        Opnd::Sgpr(_) | Opnd::ConstInt(_) | Opnd::ConstF32(_) | Opnd::Literal(_) => true,
                        Opnd::VccLo
                        | Opnd::VccHi
                        | Opnd::ExecLo
                        | Opnd::ExecHi
                        | Opnd::M0
                        | Opnd::Scc
                        | Opnd::Null
                        | Opnd::Raw(_)
                        | Opnd::Temp(_) => false,
                    })
                });
                if !stays_uniform {
                    for k in 0..crate::hlsl::heap_offsets::result_words(ins) {
                        uniform.remove(&dst.checked_add(u8::try_from(k).ok()?)?);
                    }
                }
            }
            if uniform.len() == count {
                break;
            }
        }
        let header = l.body.add_block();
        let zero = l.dx.i32(0);
        l.body.write(Reg::Guard, before, zero);
        l.body.push(before, Instruction::Branch(header.try_into().expect("loop header")), None);
        l.body.add_edge(before, header);
        l.body.write(Reg::ExecLo, header, self.exec.bit);
        self.broadcasts.clear();
        for n in uniform {
            let value = l.body.read(Reg::V(n), header);
            self.broadcasts.insert(n, (value, self.exec, value));
        }
        self.vcc = None;
        defined.remove(&Reg::VccLo);
        defined.remove(&Reg::VccHi);
        defined.remove(&Reg::Scc);
        Some(header)
    }

    pub(in super::super) fn loop_latch(
        &self,
        l: &mut Lowering,
        block: usize,
        header: usize,
        defined: &BTreeMap<Reg, Defined>,
    ) -> Result<(usize, Value), String> {
        let mnemonic = l.em.insns[l.current].mnemonic.as_str();
        let scalar = matches!(mnemonic, "s_cbranch_scc0" | "s_cbranch_scc1");
        let nz = if scalar {
            if defined.get(&Reg::Scc) != Some(&Defined::Word) {
                return Err("direct: pixel loop requires a defined scalar condition".into());
            }
            l.body.read(Reg::Scc, block)
        } else {
            self.uniform_vcc(l, block, defined).ok_or("direct: pixel loop requires a uniform back edge")?
        };
        let zero = l.dx.i32(0);
        let sense = if matches!(mnemonic, "s_cbranch_vccz" | "s_cbranch_scc0") { Predicate::Eq } else { Predicate::Ne };
        let repeat = l.compare(block, sense, nz, zero);
        let rounds = l.body.read(Reg::Guard, block);
        let one = l.dx.i32(1);
        let rounds = l.bin(block, BinOp::Add, rounds, one);
        l.body.write(Reg::Guard, block, rounds);
        let cap = l.dx.i32(crate::loop_guard::cap(Stage::Pixel));
        let allowed = l.compare(block, Predicate::Ult, rounds, cap);
        let repeat = l.both(block, repeat, allowed);
        let exit = l.body.add_block();
        l.body.push(
            block,
            Instruction::CondBranch(
                repeat,
                header.try_into().expect("loop header"),
                exit.try_into().expect("loop exit"),
            ),
            None,
        );
        l.body.add_edge(block, header);
        l.body.add_edge(block, exit);
        l.body.seal(header);
        l.body.seal(exit);
        Ok((exit, repeat))
    }
}
