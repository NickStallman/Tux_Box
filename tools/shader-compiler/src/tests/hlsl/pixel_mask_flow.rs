use super::*;

fn proof(words: &[u32], narrow: bool) -> bool {
    let bytes: Vec<_> = words.iter().copied().chain([0xbf800000]).flat_map(u32::to_le_bytes).collect();
    let code = crate::rdna2::disassemble(&bytes);
    bounded(&code, 0, code.len() - 1, narrow)
}

#[test]
fn local_mask_saves_bound_a_restore_after_a_second_selection() {
    for (narrow, save, and, restore) in
        [(false, 0xbe96047e, 0x87fe6a7e, 0xbefe0416), (true, 0xbe96037e, 0x877e6a7e, 0xbefe0316)]
    {
        assert!(proof(&[save, 0x7d840e80, and, 0x7e100297, restore], narrow));
    }
}

#[test]
fn a_borrowed_mask_cannot_reactivate_a_skipped_quad() {
    assert!(!proof(&[0xbefe0414], false)); // exec = outside s[20:21]
    assert!(!proof(&[0xbefe0314], true));
    assert!(!proof(&[0xbe96047e, 0xbe9703c1, 0xbefe0416], false)); // clobbered high word
    assert!(!proof(&[0xbe96047e, 0x8f168116, 0xbefe0416], false)); // shifting moves lane bits
}

#[test]
fn both_forward_paths_must_bound_the_restored_mask() {
    // The conditional skips either a valid copy or an upper-word clobber.
    assert!(proof(&[0xbe96047e, 0xbf840001, 0xbe96047e, 0xbefe0416], false));
    assert!(!proof(&[0xbe96047e, 0xbf840001, 0xbe9703c1, 0xbefe0416], false));
    // An unconditional edge makes the invalid EXEC write unreachable.
    assert!(proof(&[0xbf820001, 0xbefe0414, 0xbe96047e], false));
    assert!(!proof(&[0xbf82ffff], false)); // back edge
    assert!(!proof(&[0xbf840004], false)); // escaping edge
}

#[test]
fn cmpx_does_not_create_a_new_bounded_vcc() {
    assert!(!proof(&[0x7daa0c80, 0xbefe046a], false));
    assert!(proof(&[0x7d840e80, 0xbefe046a], false));
}

#[test]
fn implicit_exec_writes_need_an_explicit_transfer_rule() {
    assert!(!proof(&[0xbe962514], false)); // s_or_saveexec_b64
    assert!(!proof(&[0xbe963a14], false)); // s_andn2_wrexec_b64
    assert!(!proof(&[0xbefc0380], false)); // arbitrary M0 changes still need an implicit-state model
}

#[test]
fn a_primitive_mask_reload_does_not_change_exec() {
    // Only EXEC bounds are proven here. Raster resource lowering must still
    // establish that s4 actually carries the launch primitive mask.
    assert!(proof(&[0xbefc0304], false));
    assert!(proof(&[0xbefc0304], true));
}

#[test]
fn whole_quad_mode_preserves_the_set_of_reachable_quads() {
    assert!(proof(&[0xbefe0a7e], false));
    assert!(proof(&[0xbefe097e], true));
    assert!(!proof(&[0xbefe0a14], false)); // expanding a mask from outside the region
}
