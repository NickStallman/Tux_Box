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

#[test]
fn numeric_vcc_bits_cannot_join_a_normalized_lane_predicate() {
    for (a, b) in [(Defined::Word, Defined::WaveUniform), (Defined::WaveUniform, Defined::Word)] {
        let mut live = BTreeMap::from([(Reg::VccLo, a), (Reg::S(4), a)]);
        let skipped = BTreeMap::from([(Reg::VccLo, b), (Reg::S(4), b)]);
        merge_defs(&mut live, &skipped, &BTreeSet::new(), false);
        assert!(!live.contains_key(&Reg::VccLo));
        assert!(matches!(live.get(&Reg::S(4)), Some(Defined::Word)));
    }
}

#[test]
fn resource_arm_writes_follow_jumps_instead_of_instruction_layout() {
    let words: [u32; 5] = [0xbf820002, 0xbe840381, 0xbe850382, 0xbf800000, 0xbf810000];
    let code = crate::rdna2::disassemble(&words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
    assert_eq!(arm_instructions(&code, 0, 4), BTreeSet::from([0, 3]));
    let words: [u32; 5] = [0xbf850002, 0xbe840381, 0xbf820001, 0xbf800000, 0xbf810000];
    let code = crate::rdna2::disassemble(&words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
    assert_eq!(arm_instructions(&code, 0, 4), BTreeSet::from([0, 1, 2, 3]));
}
