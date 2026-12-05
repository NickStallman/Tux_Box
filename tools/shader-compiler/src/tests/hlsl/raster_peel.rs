use super::*;

#[test]
fn peeled_entry_keeps_the_test_and_zero_trip_exit() {
    let original_words = [
        0xbe8e047e, 0xbf820002, 0x87fe0e00, 0x801e811e, 0x7d84121e, 0xbe80246a, 0x8a8e7e0e, 0xbf85fffa, 0xbefe0428,
        0xbf810000,
    ];
    let trace = |code: &[Insn], flags: u32| {
        let (mut at, mut decision) = (0, 0);
        let mut result = Vec::new();
        for _ in 0..100 {
            let ins = &code[at];
            if ins.mnemonic == "s_endpgm" {
                return result;
            }
            let take = if ins.mnemonic.starts_with("s_cbranch_scc") {
                let set = flags & (1 << decision) != 0;
                decision += 1;
                set == (ins.op == 5)
            } else {
                ins.mnemonic == "s_branch"
            };
            if take {
                at = target(code, ins).unwrap();
            } else {
                if !branch(ins) && ins.mnemonic != "s_nop" {
                    result.extend_from_slice(&ins.raw);
                }
                at += 1;
            }
        }
        panic!("finite flag stream must terminate")
    };
    for padded in [false, true] {
        let mut words = original_words.to_vec();
        if padded {
            words[1] = 0xbf820003;
            words.insert(2, 0xbf800000);
        }
        let original = crate::rdna2::disassemble(&words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
        let (peeled, origins) = peel(&original).expect("rotated test");
        for flags in 0..16 {
            assert_eq!(trace(&original, flags), trace(&peeled, flags));
        }
        assert_eq!(origins.values().filter(|&&offset| offset == original[4 + usize::from(padded)].offset).count(), 2);
        assert!(peel(&peeled).is_none());
    }
}

#[test]
fn rotated_copies_follow_both_polarities_with_optional_alignment() {
    for op in [6, 7] {
        for padded in [false, true] {
            for copy in [0x7e10030a, 0xbe8a0387, 0x7e140509] {
                let mut words = vec![0xbf820001 + u32::from(padded)];
                if padded {
                    words.push(0xbf800000);
                }
                words.extend([copy, 0x7d861281, 0xbf80fffd | op << 16, 0xbf810000]);
                let code = crate::rdna2::disassemble(&words.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>());
                let (rotated, sites) = peel(&code).expect("rotate a register-copy prefix");
                assert_eq!(rotated.len(), code.len());
                assert_eq!(sites.len(), code.len());
                // Each trip computes a fresh predicate in the body. Both
                // tests around the copies must observe that same predicate.
                let run = |program: &[Insn], trips: u32| {
                    let (mut at, mut count, mut copies) = (0usize, 0u32, Vec::new());
                    for _ in 0..100 {
                        let ins = &program[at];
                        if ins.mnemonic == "s_endpgm" {
                            return copies;
                        }
                        if ins.mnemonic.starts_with("v_cmp_") {
                            count += 1;
                        } else if ins.raw[0] == copy {
                            copies.push(count);
                        }
                        let nz = (count < trips) == (op == 7);
                        if ins.mnemonic == "s_branch"
                            || ins.mnemonic.starts_with("s_cbranch_vcc") && nz == (ins.op == 7)
                        {
                            at = target(program, ins).unwrap();
                        } else {
                            at += 1;
                        }
                    }
                    panic!("bounded copy loop must terminate");
                };
                for trips in 1..=4 {
                    assert_eq!(run(&code, trips), run(&rotated, trips));
                }
            }
        }
    }
}
