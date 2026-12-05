//! Vector initialization survives masked writes. A saved mask can restore
//! the validity known at its save, even after an inner selection writes VGPRs.
use super::*;
use std::sync::Arc;

pub(super) type Snapshots = HashMap<Value, Arc<BTreeMap<Reg, Defined>>>;

impl QuadExec {
    /// A mask assembled through scalar operations may still be a strict
    /// subset of coverage, even when it has no named lane classification.
    pub(in super::super) fn covered_mask(&self, l: &mut Lowering) -> bool {
        let zero = l.dx.i32(0);
        l.body.mask_contains(self.coverage, self.exec.bit, zero)
    }

    pub(super) fn remember_definitions(&mut self, defined: &BTreeMap<Reg, Defined>) {
        self.definitions.insert(
            self.exec.bit,
            Arc::new(
                defined
                    .iter()
                    .filter_map(|(&reg, &kind)| {
                        (matches!(reg, Reg::V(_)) && kind == Defined::Word).then_some((reg, kind))
                    })
                    .collect(),
            ),
        );
    }

    pub(super) fn restore_definitions(&self, mask: Mask, defined: &mut BTreeMap<Reg, Defined>) {
        if let Some(prior) = self.definitions.get(&mask.bit) {
            for (&reg, &kind) in prior.iter() {
                defined.entry(reg).or_insert(kind);
            }
        }
    }

    pub(super) fn merge_definitions(&mut self, other: &Self) {
        self.definitions.retain(|mask, defined| {
            let Some(prior) = other.definitions.get(mask) else { return false };
            if Arc::ptr_eq(defined, prior) {
                return true;
            }
            Arc::make_mut(defined).retain(|reg, kind| prior.get(reg) == Some(kind));
            !defined.is_empty()
        });
    }

    pub(in super::super) fn forget_partial_definitions(&mut self, defined: &BTreeMap<Reg, Defined>) {
        // A half-only interpolation emitted without a known upper half must
        // not resurrect a full-word proof from an earlier mask interval.
        let partials: Vec<_> =
            defined.iter().filter_map(|(&reg, &kind)| (kind == Defined::LowHalf).then_some(reg)).collect();
        if partials.is_empty() {
            return;
        }
        for prior in self.definitions.values_mut() {
            if partials.iter().any(|reg| prior.contains_key(reg)) {
                for reg in &partials {
                    Arc::make_mut(prior).remove(reg);
                }
            }
        }
    }
}
