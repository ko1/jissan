//! Every encoding of the assembler against GNU `as`.
//!
//! `cases()` pairs an instruction in Intel syntax with the bytes our assembler makes for it.
//! tests/as_expected.txt holds what `as` makes of the same text, one `hex<TAB>text` per case in
//! the same order; the test needs no `as`.  To make it again after changing `cases()`:
//!
//! ```text
//! ruby crates/jissan/tests/gen_as.rb
//! ```

use jissan::x64::asm::*;

const R64: [&str; 16] =
    ["rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
const R32: [&str; 16] = [
    "eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "r8d", "r9d", "r10d", "r11d", "r12d", "r13d", "r14d",
    "r15d",
];
const R8L: [&str; 16] = [
    "al", "cl", "dl", "bl", "spl", "bpl", "sil", "dil", "r8b", "r9b", "r10b", "r11b", "r12b", "r13b", "r14b", "r15b",
];
const CCS: [(CC, &str); 16] = [
    (CC::O, "o"),
    (CC::NO, "no"),
    (CC::B, "b"),
    (CC::AE, "ae"),
    (CC::E, "e"),
    (CC::NE, "ne"),
    (CC::BE, "be"),
    (CC::A, "a"),
    (CC::S, "s"),
    (CC::NS, "ns"),
    (CC::P, "p"),
    (CC::NP, "np"),
    (CC::L, "l"),
    (CC::GE, "ge"),
    (CC::LE, "le"),
    (CC::G, "g"),
];
const ALUS: [(Alu, &str); 6] =
    [(Alu::Add, "add"), (Alu::Or, "or"), (Alu::And, "and"), (Alu::Sub, "sub"), (Alu::Xor, "xor"), (Alu::Cmp, "cmp")];
const SHIFTS: [(Shift, &str); 5] = [(Shift::Shl, "shl"), (Shift::Shr, "shr"), (Shift::Sar, "sar"), (Shift::Rol, "rol"), (Shift::Ror, "ror")];
const SSES: [(Sse, &str); 5] =
    [(Sse::Sqrt, "sqrtsd"), (Sse::Add, "addsd"), (Sse::Mul, "mulsd"), (Sse::Sub, "subsd"), (Sse::Div, "divsd")];

/// The registers used where every pair is tried: each encoding class (low, `rsp`/`rbp` and
/// their REX twins `r12`/`r13`, high).
const SOME: [u8; 9] = [0, 1, 3, 4, 5, 7, 8, 12, 13];
const XMMS: [u8; 5] = [0, 1, 7, 8, 15];
const IMMS: [i32; 7] = [1, -1, 0x7f, -0x80, 0x80, 0x12345678, i32::MIN];

fn hex(i: i64) -> String {
    if i < 0 { format!("-{:#x}", i.unsigned_abs()) } else { format!("{i:#x}") }
}

fn mem_text(base: u8, disp: i32) -> String {
    match disp {
        0 => format!("[{}]", R64[base as usize]),
        d if d < 0 => format!("[{}-{:#x}]", R64[base as usize], d.unsigned_abs()),
        d => format!("[{}+{:#x}]", R64[base as usize], d),
    }
}

struct Cases(Vec<(String, Vec<u8>)>);

impl Cases {
    fn add(&mut self, text: String, f: impl FnOnce(&mut Asm)) {
        let mut a = Asm::new();
        f(&mut a);
        self.0.push((text, a.finish().unwrap()));
    }
}

fn cases() -> Vec<(String, Vec<u8>)> {
    let mut c = Cases(Vec::new());
    let x = |i: u8| format!("xmm{i}");
    // every base register with every size of displacement
    let all_mems: Vec<(u8, i32)> = (0..16u8)
        .flat_map(|b| [0, 8, -8, 0x7f, 0x80, -0x80, -0x81, 0x12345678].map(|d| (b, d)))
        .collect();
    let mems: Vec<(u8, i32)> = [0u8, 3, 4, 5, 9, 12, 13].iter().flat_map(|&b| [0, 0x10, 0x1000].map(|d| (b, d))).collect();
    let regs3 = [0u8, 7, 10];

    for d in 0..16u8 {
        for s in 0..16u8 {
            c.add(format!("mov {}, {}", R64[d as usize], R64[s as usize]), |a| a.mov_rr(Gpr(d), Gpr(s)));
        }
    }
    for &(b, disp) in &all_mems {
        for r in [0u8, 9] {
            let m = mem_text(b, disp);
            c.add(format!("mov {}, QWORD PTR {m}", R64[r as usize]), |a| a.mov_rm(Gpr(r), Addr::Base(Gpr(b), disp)));
            c.add(format!("mov QWORD PTR {m}, {}", R64[r as usize]), |a| a.mov_mr(Addr::Base(Gpr(b), disp), Gpr(r)));
        }
    }
    for d in 0..16u8 {
        for imm in [0u32, 1, 0x7fffffff, 0xffffffff] {
            c.add(format!("mov {}, {imm:#x}", R32[d as usize]), |a| a.mov_r32_i32(Gpr(d), imm));
        }
        for imm in [0i32, -1, 0x7fffffff, i32::MIN] {
            c.add(format!("mov {}, {}", R64[d as usize], hex(imm as i64)), |a| a.mov_r_i32(Gpr(d), imm));
        }
        for imm in [0x123456789abcdef0u64, 0xffffffff00000000, 0x100000000] {
            c.add(format!("movabs {}, {imm:#x}", R64[d as usize]), |a| a.movabs(Gpr(d), imm as i64));
        }
        c.add(format!("neg {}", R64[d as usize]), |a| a.neg(Gpr(d)));
        c.add(format!("not {}", R64[d as usize]), |a| a.not(Gpr(d)));
        c.add(format!("idiv {}", R64[d as usize]), |a| a.idiv_r(Gpr(d)));
        c.add(format!("push {}", R64[d as usize]), |a| a.push(Gpr(d)));
        c.add(format!("pop {}", R64[d as usize]), |a| a.pop(Gpr(d)));
        c.add(format!("call {}", R64[d as usize]), |a| a.call_r(Gpr(d)));
        c.add(format!("jmp {}", R64[d as usize]), |a| a.jmp_r(Gpr(d)));
        for (op, name) in SHIFTS {
            for n in [1u8, 2, 63] {
                c.add(format!("{name} {}, {n}", R64[d as usize]), |a| a.shift_ri(op, Gpr(d), n));
            }
            c.add(format!("{name} {}, cl", R64[d as usize]), |a| a.shift_cl(op, Gpr(d)));
        }
        for (cc, name) in CCS {
            c.add(format!("set{name} {}", R8L[d as usize]), |a| a.setcc(cc, Gpr(d)));
        }
        for (op, name) in ALUS {
            for imm in IMMS {
                c.add(format!("{name} {}, {}", R64[d as usize], hex(imm as i64)), |a| a.alu_ri(op, Gpr(d), imm));
            }
        }
        for imm in [1, 0x7fffffff, i32::MIN] {
            c.add(format!("test {}, {}", R64[d as usize], hex(imm as i64)), |a| a.test_ri(Gpr(d), imm));
        }
        for s in 0..16u8 {
            c.add(format!("movzx {}, {}", R32[d as usize], R8L[s as usize]), |a| a.movzx8_rr(Gpr(d), Gpr(s)));
        }
    }
    for d in SOME {
        for s in SOME {
            let (dn, sn) = (R64[d as usize], R64[s as usize]);
            for (op, name) in ALUS {
                c.add(format!("{name} {dn}, {sn}"), |a| a.alu_rr(op, Gpr(d), Gpr(s)));
            }
            c.add(format!("test {dn}, {sn}"), |a| a.test_rr(Gpr(d), Gpr(s)));
            c.add(format!("imul {dn}, {sn}"), |a| a.imul_rr(Gpr(d), Gpr(s)));
            for imm in [3, -0x80, 0x80, 0x12345678] {
                c.add(format!("imul {dn}, {sn}, {}", hex(imm as i64)), |a| a.imul_rri(Gpr(d), Gpr(s), imm));
            }
        }
    }
    for &(b, disp) in &mems {
        let m = mem_text(b, disp);
        let ad = Addr::Base(Gpr(b), disp);
        for r in regs3 {
            let (r64, r32, r8) = (R64[r as usize], R32[r as usize], R8L[r as usize]);
            for (op, name) in ALUS {
                c.add(format!("{name} {r64}, QWORD PTR {m}"), |a| a.alu_rm(op, Gpr(r), ad));
                c.add(format!("{name} QWORD PTR {m}, {r64}"), |a| a.alu_mr(op, ad, Gpr(r)));
            }
            c.add(format!("test QWORD PTR {m}, {r64}"), |a| a.test_mr(ad, Gpr(r)));
            c.add(format!("imul {r64}, QWORD PTR {m}"), |a| a.imul_rm(Gpr(r), ad));
            c.add(format!("imul {r64}, QWORD PTR {m}, 0x7"), |a| a.imul_rmi(Gpr(r), ad, 7));
            c.add(format!("imul {r64}, QWORD PTR {m}, 0x1234"), |a| a.imul_rmi(Gpr(r), ad, 0x1234));
            c.add(format!("mov {r32}, DWORD PTR {m}"), |a| a.mov32_rm(Gpr(r), ad));
            c.add(format!("mov DWORD PTR {m}, {r32}"), |a| a.mov32_mr(ad, Gpr(r)));
            c.add(format!("movzx {r32}, BYTE PTR {m}"), |a| a.movzx8_rm(Gpr(r), ad));
            c.add(format!("mov BYTE PTR {m}, {r8}"), |a| a.mov8_mr(ad, Gpr(r)));
            c.add(format!("lea {r64}, {m}"), |a| a.lea(Gpr(r), ad));
            c.add(format!("cvttsd2si {r64}, QWORD PTR {m}"), |a| a.cvttsd2si_rm(Gpr(r), ad));
        }
        for imm in [0, -1, 0x12345678] {
            c.add(format!("mov QWORD PTR {m}, {}", hex(imm as i64)), |a| a.mov_mi(ad, imm));
            c.add(format!("mov DWORD PTR {m}, {}", hex(imm as i64)), |a| a.mov32_mi(ad, imm));
            c.add(format!("test QWORD PTR {m}, {}", hex(imm as i64)), |a| a.test_mi(ad, imm));
        }
        c.add(format!("mov BYTE PTR {m}, 0x7f"), |a| a.mov8_mi(ad, 0x7f));
        c.add(format!("mov BYTE PTR {m}, 0xff"), |a| a.mov8_mi(ad, 0xff));
        for (op, name) in ALUS {
            for imm in [1, -0x80, 0x80, i32::MIN] {
                c.add(format!("{name} QWORD PTR {m}, {}", hex(imm as i64)), |a| a.alu_mi(op, ad, imm));
            }
        }
        c.add(format!("call QWORD PTR {m}"), |a| a.call_m(ad));
        c.add(format!("idiv QWORD PTR {m}"), |a| a.idiv_m(ad));
        for xr in [0u8, 9, 15] {
            c.add(format!("movsd {}, QWORD PTR {m}", x(xr)), |a| a.movsd_rm(Xmm(xr), ad));
            c.add(format!("movsd QWORD PTR {m}, {}", x(xr)), |a| a.movsd_mr(ad, Xmm(xr)));
            for (op, name) in SSES {
                c.add(format!("{name} {}, QWORD PTR {m}", x(xr)), |a| a.sse_rm(op, Xmm(xr), ad));
            }
            c.add(format!("ucomisd {}, QWORD PTR {m}", x(xr)), |a| a.ucomisd_rm(Xmm(xr), ad));
            c.add(format!("cvtsi2sd {}, QWORD PTR {m}", x(xr)), |a| a.cvtsi2sd_rm(Xmm(xr), ad));
        }
    }
    // mov8 with the registers that need a REX prefix to be byte registers
    for s in 0..16u8 {
        c.add(format!("mov BYTE PTR [rax], {}", R8L[s as usize]), |a| a.mov8_mr(Addr::Base(RAX, 0), Gpr(s)));
        c.add(format!("mov BYTE PTR [r9+0x1], {}", R8L[s as usize]), |a| a.mov8_mr(Addr::Base(R9, 1), Gpr(s)));
    }
    for d in XMMS {
        for s in XMMS {
            c.add(format!("movaps {}, {}", x(d), x(s)), |a| a.movaps_rr(Xmm(d), Xmm(s)));
            for (op, name) in SSES {
                c.add(format!("{name} {}, {}", x(d), x(s)), |a| a.sse_rr(op, Xmm(d), Xmm(s)));
            }
            c.add(format!("ucomisd {}, {}", x(d), x(s)), |a| a.ucomisd_rr(Xmm(d), Xmm(s)));
        }
        for r in SOME {
            let rn = R64[r as usize];
            c.add(format!("cvtsi2sd {}, {rn}", x(d)), |a| a.cvtsi2sd_rr(Xmm(d), Gpr(r)));
            c.add(format!("cvttsd2si {rn}, {}", x(d)), |a| a.cvttsd2si_rr(Gpr(r), Xmm(d)));
            c.add(format!("movq {}, {rn}", x(d)), |a| a.movq_xr(Xmm(d), Gpr(r)));
            c.add(format!("movq {rn}, {}", x(d)), |a| a.movq_rx(Gpr(r), Xmm(d)));
        }
    }
    c.add("ret".into(), |a| a.ret());
    c.add("cqo".into(), |a| a.cqo());
    c.add("{disp8} nop DWORD PTR [rax+rax*1+0x0]".into(), |a| a.nop5());
    c.add("ud2".into(), |a| a.ud2());
    c.add("int3".into(), |a| a.int3());
    // `.` is the address of the instruction: rel = distance - length
    c.add("jmp .+0x12".into(), |a| a.jmp_rel8(0x10));
    c.add("jmp .-0x10".into(), |a| a.jmp_rel8(-0x12));
    c.add("jmp .+0x1005".into(), |a| a.jmp_rel32(0x1000));
    c.add("jmp .-0x1000".into(), |a| a.jmp_rel32(-0x1005));
    for (cc, name) in CCS {
        c.add(format!("j{name} .+0x12"), |a| a.jcc_rel8(cc, 0x10));
        c.add(format!("j{name} .-0x10"), |a| a.jcc_rel8(cc, -0x12));
        c.add(format!("j{name} .+0x1006"), |a| a.jcc_rel32(cc, 0x1000));
        c.add(format!("j{name} .-0x1000"), |a| a.jcc_rel32(cc, -0x1006));
    }
    // rip-relative: the label is 0x10 bytes after the instruction
    for (text, f) in [
        ("call QWORD PTR [rip+0x10]", (|a: &mut Asm, l| a.call_m(Addr::Rip(l))) as fn(&mut Asm, Label)),
        ("mov rax, QWORD PTR [rip+0x10]", |a, l| a.mov_rm(RAX, Addr::Rip(l))),
        ("mov r9, QWORD PTR [rip+0x10]", |a, l| a.mov_rm(R9, Addr::Rip(l))),
        ("lea r11, [rip+0x10]", |a, l| a.lea(R11, Addr::Rip(l))),
    ] {
        let mut a = Asm::new();
        let l = a.label();
        f(&mut a, l);
        let len = a.here();
        for _ in 0..0x10 {
            a.int3();
        }
        a.bind(l);
        let mut bytes = a.finish().unwrap();
        bytes.truncate(len);
        c.0.push((text.to_string(), bytes));
    }
    c.0
}

#[test]
fn encodings_match_gnu_as() {
    let cases = cases();
    let expected: Vec<(&str, &str)> =
        include_str!("as_expected.txt").lines().map(|l| l.split_once('\t').expect("hex<TAB>text")).collect();
    assert_eq!(cases.len(), expected.len(), "tests/as_expected.txt is stale: run tests/gen_as.rb");
    let mut bad = Vec::new();
    for ((text, bytes), (want, want_text)) in cases.iter().zip(&expected) {
        assert_eq!(text, want_text, "tests/as_expected.txt is stale: run tests/gen_as.rb");
        let got: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        if got != *want {
            bad.push(format!("{text}: ours {got}, as {want}"));
        }
    }
    assert!(bad.is_empty(), "{} of {} encodings differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
}

/// Writes the instruction texts for tests/gen_as.rb.
#[test]
#[ignore]
fn dump_cases() {
    let path = std::env::var("JISSAN_AS_CASES").expect("JISSAN_AS_CASES=<file>");
    let text: String = cases().iter().map(|(t, _)| format!("{t}\n")).collect();
    std::fs::write(path, text).unwrap();
}

#[test]
fn labels() {
    // backward: rel8 when near, rel32 when far; forward: rel32
    let mut a = Asm::new();
    let top = a.label();
    let end = a.label();
    a.bind(top);
    a.jcc(CC::E, end); // 0: 0f 84 rel32 -> end
    a.jmp(top); // 6: eb f8
    for _ in 0..200 {
        a.int3();
    }
    a.jmp(top); // 208: e9 rel32
    a.jcc(CC::NE, top); // 213: 0f 85 rel32
    a.bind(end); // 219
    let b = a.finish().unwrap();
    assert_eq!(b[0..6], [0x0f, 0x84, 213, 0, 0, 0]);
    assert_eq!(b[6..8], [0xeb, 0xf8]);
    assert_eq!(b[208..213], [0xe9, 0x2b, 0xff, 0xff, 0xff]); // -213
    assert_eq!(b[213..219], [0x0f, 0x85, 0x25, 0xff, 0xff, 0xff]); // -219
    let mut a = Asm::new();
    let l = a.label();
    a.jmp(l);
    assert!(a.finish().is_err(), "an unbound label");
}
