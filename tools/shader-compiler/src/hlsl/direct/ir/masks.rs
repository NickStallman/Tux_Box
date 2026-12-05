//! Prove mask containment from SSA: clearing the parent also clears the child.
//! This follows definitions rather than shader instruction patterns, including
//! the i1/i32 conversions around EXEC tests and joins of forward paths.
use super::{Body, Instruction, Value};
use std::collections::{HashMap, HashSet};
use tuxbox_dxil::module::{BinOp, Cast, Predicate};

impl Body {
    pub(in super::super) fn mask_contains(&self, parent: Value, child: Value, false_flag: Value) -> bool {
        self.mask_zero(parent, child, false_flag, &mut HashMap::new(), &mut 1024)
    }

    fn mask_zero(
        &self,
        parent: Value,
        child: Value,
        false_flag: Value,
        memo: &mut HashMap<Value, bool>,
        budget: &mut usize,
    ) -> bool {
        let (parent, child) = (self.resolve(parent), self.resolve(child));
        if child == parent || child == self.zero || child == false_flag {
            return true;
        }
        if let Some(&known) = memo.get(&child) {
            return known;
        }
        let Value::Result(id) = child else { return false };
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        // Cycles and incomplete loop phis establish no new proof.
        memo.insert(child, false);
        let mut zero = |v| self.mask_zero(parent, v, false_flag, memo, budget);
        let holds = match &self.insts[id as usize].0 {
            Instruction::Binary(BinOp::And, a, b) => zero(*a) || zero(*b),
            Instruction::Binary(BinOp::Or | BinOp::Xor, a, b) => zero(*a) && zero(*b),
            Instruction::Cast(Cast::ZExt | Cast::SExt | Cast::Trunc, v, _) => zero(*v),
            Instruction::Compare(Predicate::Ne, a, b) if *b == self.zero || *b == false_flag => zero(*a),
            Instruction::Compare(Predicate::Ne, a, b) if *a == self.zero || *a == false_flag => zero(*b),
            Instruction::Select(c, a, b) => zero(*b) && (zero(*a) || zero(*c)),
            Instruction::Phi(_, incoming) => {
                self.forward_phi(id) && !incoming.is_empty() && incoming.iter().all(|&(v, _)| zero(v))
            }
            Instruction::Binary(..)
            | Instruction::FastBinary(..)
            | Instruction::Cast(..)
            | Instruction::Compare(..)
            | Instruction::FastCompare(..)
            | Instruction::ExtractValue(..)
            | Instruction::Call(..)
            | Instruction::Branch(_)
            | Instruction::CondBranch(..)
            | Instruction::Return(_)
            | Instruction::Unreachable
            | Instruction::Alloca(..)
            | Instruction::Load(..)
            | Instruction::Store(..)
            | Instruction::GetElementPtr(..)
            | Instruction::AtomicRmw(..)
            | Instruction::CmpXchg(..) => false,
        };
        memo.insert(child, holds);
        holds
    }

    fn forward_phi(&self, id: u32) -> bool {
        let Some(owner) = self.blocks.iter().position(|b| b.phis.contains(&id) || b.code.contains(&id)) else {
            return false;
        };
        if !self.blocks[owner].sealed {
            return false;
        }
        let mut pending = self.blocks[owner].preds.clone();
        let mut seen = HashSet::new();
        while let Some(at) = pending.pop() {
            // A loop-carried incoming value describes a previous iteration.
            // An unsealed ancestor could still acquire such a back edge.
            if at == owner || !self.blocks[at].sealed {
                return false;
            }
            if seen.insert(at) {
                pending.extend_from_slice(&self.blocks[at].preds);
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "../../../tests/hlsl/ssa_mask_bounds.rs"]
mod tests;
