use super::*;

fn proof(words: &[u32], narrow: bool, aliases: &[u8], quads: bool) -> bool {
    let bytes: Vec<_> = words.iter().copied().chain([0xbf800000]).flat_map(u32::to_le_bytes).collect();
    let code = crate::rdna2::disassemble(&bytes);
    preserves(&code, 0, code.len() - 1, narrow, &aliases.iter().copied().collect(), quads)
}

#[test]
fn every_back_edge_must_restore_the_entry_mask() {
    assert!(proof(&[0x7daa0c80, 0xbefe0414, 0xbf85fffd], false, &[20, 21], false));
    assert!(proof(&[0x7daa0c80, 0xbefe0314, 0xbf85fffd], true, &[20], false));
    assert!(!proof(&[0x7daa0c80, 0xbefe0428, 0xbf85fffd], false, &[20, 21], false));
    // One edge skips the restore, even though the other one preserves it.
    assert!(!proof(&[0x7daa0c80, 0xbf840001, 0xbefe0414, 0xbf85fffc], false, &[20, 21], false));
}

#[test]
fn partial_and_late_clobbers_invalidate_the_next_trip() {
    assert!(!proof(&[0x7daa0c80, 0xbe950381, 0xbefe0414, 0xbf85fffc], false, &[20, 21], false));
    assert!(proof(&[0x7daa0c80, 0xbe950381, 0xbefe0314, 0xbf85fffc], true, &[20], false));
    assert!(!proof(&[0xbefe0414, 0xbe950381, 0xbf85fffd], false, &[20, 21], false));
}

#[test]
fn local_saves_are_reestablished_before_their_uses() {
    assert!(proof(&[0xbe96047e, 0x7daa0c80, 0xbefe0416, 0xbf85fffc], false, &[], false));
    assert!(!proof(&[0xbefe0416, 0xbe96047e, 0xbf85fffd], false, &[], false));
}

#[test]
fn wqm_is_an_identity_only_for_whole_quads() {
    assert!(proof(&[0xbefe0a7e, 0xbf85fffe], false, &[], true));
    assert!(!proof(&[0xbefe0a7e, 0xbf85fffe], false, &[], false));
    // GFX10 CMPX leaves VCC itself intact.
    assert!(proof(&[0x7daa0c80, 0xbefe046a, 0xbf85fffd], false, &[106, 107], false));
}

#[test]
fn implicit_scalar_outputs_destroy_an_entry_alias() {
    // VOP3B's carry destination is not among its printed primary VGPR destinations.
    assert!(!proof(&[0xd70f6a08, 0x02020b04, 0xbefe046a, 0xbf85fffc], false, &[106, 107], false));
    assert!(!proof(&[0xd70f1408, 0x02020b04, 0xbefe0414, 0xbf85fffc], false, &[20, 21], false));
}
