use super::*;

#[test]
fn a_loaded_word_joins_a_descriptor_field() {
    let mut live = BTreeMap::from([(Reg::S(1), Defined::Word)]);
    let skipped = BTreeMap::from([(Reg::S(1), Defined::Descriptor(1))]);
    let written = BTreeSet::from([Reg::S(1)]);
    merge_defs(&mut live, &skipped, &written, true);
    assert!(matches!(live.get(&Reg::S(1)), Some(Defined::Word)));
}

#[test]
fn a_mesh_then_arm_word_survives_a_join() {
    let mut live = BTreeMap::from([(Reg::S(70), Defined::Word), (Reg::S(71), Defined::Word)]);
    let skipped = BTreeMap::new();
    let written = BTreeSet::from([Reg::S(70), Reg::S(71)]);
    merge_defs(&mut live, &skipped, &written, true);
    assert!(matches!(live.get(&Reg::S(70)), Some(Defined::Word)));
    assert!(matches!(live.get(&Reg::S(71)), Some(Defined::Word)));
}
