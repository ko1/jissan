//! The x86-64 assembler: only the encodings the emitter uses, as bytes in a `Vec<u8>`.
//!
//! Every encoding is compared with GNU `as` in tests/encode.rs.  Where there are several
//! encodings the shortest is taken, as `as` does (imm8 forms, the `rax` forms of the
//! arithmetic group, `D1` for a shift by one).

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Gpr(pub u8);
pub const RAX: Gpr = Gpr(0);
pub const RCX: Gpr = Gpr(1);
pub const RDX: Gpr = Gpr(2);
pub const RBX: Gpr = Gpr(3);
pub const RSP: Gpr = Gpr(4);
pub const RBP: Gpr = Gpr(5);
pub const RSI: Gpr = Gpr(6);
pub const RDI: Gpr = Gpr(7);
pub const R8: Gpr = Gpr(8);
pub const R9: Gpr = Gpr(9);
pub const R10: Gpr = Gpr(10);
pub const R11: Gpr = Gpr(11);
pub const R12: Gpr = Gpr(12);
pub const R13: Gpr = Gpr(13);
pub const R14: Gpr = Gpr(14);
pub const R15: Gpr = Gpr(15);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Xmm(pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Label(u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Addr {
    /// `[base + disp]`
    Base(Gpr, i32),
    /// `[rip + label]`; only in instructions without an immediate.
    Rip(Label),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum CC {
    O = 0,
    NO = 1,
    B = 2,
    AE = 3,
    E = 4,
    NE = 5,
    BE = 6,
    A = 7,
    S = 8,
    NS = 9,
    P = 10,
    NP = 11,
    L = 12,
    GE = 13,
    LE = 14,
    G = 15,
}

impl CC {
    pub fn not(self) -> CC {
        const ALL: [CC; 16] = [
            CC::O,
            CC::NO,
            CC::B,
            CC::AE,
            CC::E,
            CC::NE,
            CC::BE,
            CC::A,
            CC::S,
            CC::NS,
            CC::P,
            CC::NP,
            CC::L,
            CC::GE,
            CC::LE,
            CC::G,
        ];
        ALL[(self as u8 ^ 1) as usize]
    }
}

/// The arithmetic group; the value is the `/n` of the immediate forms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Alu {
    Add = 0,
    Or = 1,
    And = 4,
    Sub = 5,
    Xor = 6,
    Cmp = 7,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Shift {
    Rol = 0,
    Ror = 1,
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

/// Scalar double operations; the value is the opcode after `F2 0F`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Sse {
    Sqrt = 0x51,
    Add = 0x58,
    Mul = 0x59,
    Sub = 0x5C,
    Div = 0x5E,
}

const BYTE_RM: u8 = 1;
const BYTE_REG: u8 = 2;

enum Rm {
    R(u8),
    M(Addr),
}

#[derive(Default)]
pub struct Asm {
    pub buf: Vec<u8>,
    labels: Vec<Option<usize>>,
    /// (offset of a rel32 field that is the last thing of its instruction, label)
    fixups: Vec<(usize, Label)>,
    /// The labels whose jumps are all rel32 ([`Asm::far`]).
    far: Vec<Label>,
}

fn fits8(i: i32) -> bool {
    i as i8 as i32 == i
}

impl Asm {
    pub fn new() -> Asm {
        Asm::default()
    }

    pub fn here(&self) -> usize {
        self.buf.len()
    }

    pub fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    pub fn bind(&mut self, l: Label) {
        assert!(self.labels[l.0 as usize].is_none(), "label bound twice");
        self.labels[l.0 as usize] = Some(self.buf.len());
    }

    /// Every jump to `l` from now on has a rel32 (one before `l` is bound has it anyway).
    pub fn far(&mut self, l: Label) {
        self.far.push(l);
    }

    /// The offsets of the rel32 fields that name `l`.
    pub fn jumps_to(&self, l: Label) -> impl Iterator<Item = usize> + '_ {
        self.fixups.iter().filter(move |f| f.1 == l).map(|f| f.0)
    }

    pub fn offset(&self, l: Label) -> Option<usize> {
        self.labels[l.0 as usize]
    }

    /// Resolves the label references.
    pub fn finish(mut self) -> Result<Vec<u8>, String> {
        for &(at, l) in &self.fixups {
            let to = self.labels[l.0 as usize].ok_or("a label was never bound")?;
            let rel = i32::try_from(to as i64 - (at as i64 + 4)).map_err(|_| "a jump out of rel32 range")?;
            self.buf[at..at + 4].copy_from_slice(&rel.to_le_bytes());
        }
        Ok(self.buf)
    }

    fn b(&mut self, x: u8) {
        self.buf.push(x);
    }
    fn i32(&mut self, x: i32) {
        self.buf.extend_from_slice(&x.to_le_bytes());
    }

    /// [prefix] [REX] opcode ModRM [SIB] [disp].  `byte`: which operand is an 8-bit register
    /// (`BYTE_RM`, `BYTE_REG`); `spl bpl sil dil` need a REX prefix.
    fn op(&mut self, pfx: u8, w: bool, opc: &[u8], reg: u8, rm: Rm, byte: u8) {
        if pfx != 0 {
            self.b(pfx);
        }
        let (base, byte_rm) = match rm {
            Rm::R(r) => (r, byte == BYTE_RM && (4..8).contains(&r)),
            Rm::M(Addr::Base(b, _)) => (b.0, false),
            Rm::M(Addr::Rip(_)) => (0, false),
        };
        let rex = 0x40 | (w as u8) << 3 | (reg >> 3) << 2 | base >> 3;
        if rex != 0x40 || byte_rm || (byte == BYTE_REG && (4..8).contains(&reg)) {
            self.b(rex);
        }
        self.buf.extend_from_slice(opc);
        let reg = (reg & 7) << 3;
        match rm {
            Rm::R(r) => self.b(0xC0 | reg | r & 7),
            Rm::M(Addr::Rip(l)) => {
                self.b(reg | 5);
                self.fixups.push((self.buf.len(), l));
                self.i32(0);
            }
            Rm::M(Addr::Base(b, disp)) => {
                let b = b.0 & 7;
                let md = if disp == 0 && b != 5 {
                    0
                } else if fits8(disp) {
                    0x40
                } else {
                    0x80
                };
                self.b(md | reg | b);
                if b == 4 {
                    self.b(0x24);
                }
                match md {
                    0 => {}
                    0x40 => self.b(disp as u8),
                    _ => self.i32(disp),
                }
            }
        }
    }

    fn no_rip(m: Addr) -> Addr {
        assert!(matches!(m, Addr::Base(..)), "rip-relative operand with an immediate");
        m
    }

    // ---- mov ----

    pub fn mov_rr(&mut self, d: Gpr, s: Gpr) {
        self.op(0, true, &[0x89], s.0, Rm::R(d.0), 0);
    }
    pub fn mov_rm(&mut self, d: Gpr, m: Addr) {
        self.op(0, true, &[0x8B], d.0, Rm::M(m), 0);
    }
    pub fn mov_mr(&mut self, m: Addr, s: Gpr) {
        self.op(0, true, &[0x89], s.0, Rm::M(m), 0);
    }
    /// `mov r32, imm32`: zero-extends.
    pub fn mov_r32_i32(&mut self, d: Gpr, imm: u32) {
        if d.0 >= 8 {
            self.b(0x41);
        }
        self.b(0xB8 | d.0 & 7);
        self.i32(imm as i32);
    }
    /// `mov r64, imm32`: sign-extends.
    pub fn mov_r_i32(&mut self, d: Gpr, imm: i32) {
        self.op(0, true, &[0xC7], 0, Rm::R(d.0), 0);
        self.i32(imm);
    }
    pub fn movabs(&mut self, d: Gpr, imm: i64) {
        self.b(0x48 | d.0 >> 3);
        self.b(0xB8 | d.0 & 7);
        self.buf.extend_from_slice(&imm.to_le_bytes());
    }
    /// The shortest of the three; changes no flags.
    pub fn mov_ri(&mut self, d: Gpr, imm: i64) {
        if let Ok(u) = u32::try_from(imm) {
            self.mov_r32_i32(d, u)
        } else if let Ok(i) = i32::try_from(imm) {
            self.mov_r_i32(d, i)
        } else {
            self.movabs(d, imm)
        }
    }
    /// `mov qword [m], imm32` (sign-extended).
    pub fn mov_mi(&mut self, m: Addr, imm: i32) {
        self.op(0, true, &[0xC7], 0, Rm::M(Self::no_rip(m)), 0);
        self.i32(imm);
    }
    pub fn mov32_rm(&mut self, d: Gpr, m: Addr) {
        self.op(0, false, &[0x8B], d.0, Rm::M(m), 0);
    }
    pub fn mov32_mr(&mut self, m: Addr, s: Gpr) {
        self.op(0, false, &[0x89], s.0, Rm::M(m), 0);
    }
    pub fn mov32_mi(&mut self, m: Addr, imm: i32) {
        self.op(0, false, &[0xC7], 0, Rm::M(Self::no_rip(m)), 0);
        self.i32(imm);
    }
    /// `movzx r32, byte [m]`
    pub fn movzx8_rm(&mut self, d: Gpr, m: Addr) {
        self.op(0, false, &[0x0F, 0xB6], d.0, Rm::M(m), 0);
    }
    /// `movzx r32, r8`
    pub fn movzx8_rr(&mut self, d: Gpr, s: Gpr) {
        self.op(0, false, &[0x0F, 0xB6], d.0, Rm::R(s.0), BYTE_RM);
    }
    pub fn mov8_mr(&mut self, m: Addr, s: Gpr) {
        self.op(0, false, &[0x88], s.0, Rm::M(m), BYTE_REG);
    }
    pub fn mov8_mi(&mut self, m: Addr, imm: u8) {
        self.op(0, false, &[0xC6], 0, Rm::M(Self::no_rip(m)), 0);
        self.b(imm);
    }
    pub fn lea(&mut self, d: Gpr, m: Addr) {
        self.op(0, true, &[0x8D], d.0, Rm::M(m), 0);
    }

    // ---- integer arithmetic ----

    pub fn alu_rr(&mut self, op: Alu, d: Gpr, s: Gpr) {
        self.op(0, true, &[(op as u8) << 3 | 1], s.0, Rm::R(d.0), 0);
    }
    pub fn alu_rm(&mut self, op: Alu, d: Gpr, m: Addr) {
        self.op(0, true, &[(op as u8) << 3 | 3], d.0, Rm::M(m), 0);
    }
    pub fn alu_mr(&mut self, op: Alu, m: Addr, s: Gpr) {
        self.op(0, true, &[(op as u8) << 3 | 1], s.0, Rm::M(m), 0);
    }
    pub fn alu_ri(&mut self, op: Alu, d: Gpr, imm: i32) {
        if fits8(imm) {
            self.op(0, true, &[0x83], op as u8, Rm::R(d.0), 0);
            self.b(imm as u8);
        } else if d == RAX {
            self.b(0x48);
            self.b((op as u8) << 3 | 5);
            self.i32(imm);
        } else {
            self.op(0, true, &[0x81], op as u8, Rm::R(d.0), 0);
            self.i32(imm);
        }
    }
    pub fn alu_mi(&mut self, op: Alu, m: Addr, imm: i32) {
        let m = Self::no_rip(m);
        if fits8(imm) {
            self.op(0, true, &[0x83], op as u8, Rm::M(m), 0);
            self.b(imm as u8);
        } else {
            self.op(0, true, &[0x81], op as u8, Rm::M(m), 0);
            self.i32(imm);
        }
    }
    pub fn test_rr(&mut self, a: Gpr, b: Gpr) {
        self.op(0, true, &[0x85], b.0, Rm::R(a.0), 0);
    }
    pub fn test_mr(&mut self, m: Addr, b: Gpr) {
        self.op(0, true, &[0x85], b.0, Rm::M(m), 0);
    }
    pub fn test_ri(&mut self, a: Gpr, imm: i32) {
        if a == RAX {
            self.b(0x48);
            self.b(0xA9);
        } else {
            self.op(0, true, &[0xF7], 0, Rm::R(a.0), 0);
        }
        self.i32(imm);
    }
    pub fn test_mi(&mut self, m: Addr, imm: i32) {
        self.op(0, true, &[0xF7], 0, Rm::M(Self::no_rip(m)), 0);
        self.i32(imm);
    }
    pub fn imul_rr(&mut self, d: Gpr, s: Gpr) {
        self.op(0, true, &[0x0F, 0xAF], d.0, Rm::R(s.0), 0);
    }
    pub fn imul_rm(&mut self, d: Gpr, m: Addr) {
        self.op(0, true, &[0x0F, 0xAF], d.0, Rm::M(m), 0);
    }
    fn imul_i(&mut self, d: Gpr, rm: Rm, imm: i32) {
        if fits8(imm) {
            self.op(0, true, &[0x6B], d.0, rm, 0);
            self.b(imm as u8);
        } else {
            self.op(0, true, &[0x69], d.0, rm, 0);
            self.i32(imm);
        }
    }
    /// `d = s * imm`
    pub fn imul_rri(&mut self, d: Gpr, s: Gpr, imm: i32) {
        self.imul_i(d, Rm::R(s.0), imm);
    }
    pub fn imul_rmi(&mut self, d: Gpr, m: Addr, imm: i32) {
        self.imul_i(d, Rm::M(Self::no_rip(m)), imm);
    }
    /// `rdx:rax` = the sign extension of `rax`.
    pub fn cqo(&mut self) {
        self.b(0x48);
        self.b(0x99);
    }
    /// `rax`, `rdx` = quotient, remainder of `rdx:rax` by `r` (signed, truncating).
    pub fn idiv_r(&mut self, r: Gpr) {
        self.op(0, true, &[0xF7], 7, Rm::R(r.0), 0);
    }
    pub fn idiv_m(&mut self, m: Addr) {
        self.op(0, true, &[0xF7], 7, Rm::M(m), 0);
    }
    pub fn neg(&mut self, r: Gpr) {
        self.op(0, true, &[0xF7], 3, Rm::R(r.0), 0);
    }
    pub fn not(&mut self, r: Gpr) {
        self.op(0, true, &[0xF7], 2, Rm::R(r.0), 0);
    }
    pub fn shift_ri(&mut self, op: Shift, r: Gpr, n: u8) {
        if n == 1 {
            self.op(0, true, &[0xD1], op as u8, Rm::R(r.0), 0);
        } else {
            self.op(0, true, &[0xC1], op as u8, Rm::R(r.0), 0);
            self.b(n);
        }
    }
    pub fn shift_cl(&mut self, op: Shift, r: Gpr) {
        self.op(0, true, &[0xD3], op as u8, Rm::R(r.0), 0);
    }
    pub fn setcc(&mut self, cc: CC, r: Gpr) {
        self.op(0, false, &[0x0F, 0x90 | cc as u8], 0, Rm::R(r.0), BYTE_RM);
    }

    // ---- control ----

    pub fn push(&mut self, r: Gpr) {
        if r.0 >= 8 {
            self.b(0x41);
        }
        self.b(0x50 | r.0 & 7);
    }
    pub fn pop(&mut self, r: Gpr) {
        if r.0 >= 8 {
            self.b(0x41);
        }
        self.b(0x58 | r.0 & 7);
    }
    pub fn ret(&mut self) {
        self.b(0xC3);
    }
    pub fn call_r(&mut self, r: Gpr) {
        self.op(0, false, &[0xFF], 2, Rm::R(r.0), 0);
    }
    pub fn call_m(&mut self, m: Addr) {
        self.op(0, false, &[0xFF], 2, Rm::M(m), 0);
    }
    pub fn jmp_r(&mut self, r: Gpr) {
        self.op(0, false, &[0xFF], 4, Rm::R(r.0), 0);
    }
    /// The 5-byte no-op that a patch point is.
    pub fn nop5(&mut self) {
        self.buf.extend_from_slice(&[0x0F, 0x1F, 0x44, 0x00, 0x00]);
    }
    pub fn ud2(&mut self) {
        self.buf.extend_from_slice(&[0x0F, 0x0B]);
    }
    pub fn int3(&mut self) {
        self.b(0xCC);
    }
    pub fn jmp_rel8(&mut self, rel: i8) {
        self.b(0xEB);
        self.b(rel as u8);
    }
    pub fn jmp_rel32(&mut self, rel: i32) {
        self.b(0xE9);
        self.i32(rel);
    }
    pub fn jcc_rel8(&mut self, cc: CC, rel: i8) {
        self.b(0x70 | cc as u8);
        self.b(rel as u8);
    }
    pub fn jcc_rel32(&mut self, cc: CC, rel: i32) {
        self.b(0x0F);
        self.b(0x80 | cc as u8);
        self.i32(rel);
    }
    /// rel8 to a label already bound and near, else rel32.
    pub fn jmp(&mut self, l: Label) {
        if let Some(to) = self.labels[l.0 as usize].filter(|_| !self.far.contains(&l)) {
            let rel = to as i64 - (self.buf.len() as i64 + 2);
            if let Ok(r) = i8::try_from(rel) {
                return self.jmp_rel8(r);
            }
        }
        self.jmp_rel32(0);
        self.fixups.push((self.buf.len() - 4, l));
    }
    pub fn jcc(&mut self, cc: CC, l: Label) {
        if let Some(to) = self.labels[l.0 as usize].filter(|_| !self.far.contains(&l)) {
            let rel = to as i64 - (self.buf.len() as i64 + 2);
            if let Ok(r) = i8::try_from(rel) {
                return self.jcc_rel8(cc, r);
            }
        }
        self.jcc_rel32(cc, 0);
        self.fixups.push((self.buf.len() - 4, l));
    }

    // ---- scalar doubles ----

    pub fn movaps_rr(&mut self, d: Xmm, s: Xmm) {
        self.op(0, false, &[0x0F, 0x28], d.0, Rm::R(s.0), 0);
    }
    pub fn movsd_rm(&mut self, d: Xmm, m: Addr) {
        self.op(0xF2, false, &[0x0F, 0x10], d.0, Rm::M(m), 0);
    }
    pub fn movsd_mr(&mut self, m: Addr, s: Xmm) {
        self.op(0xF2, false, &[0x0F, 0x11], s.0, Rm::M(m), 0);
    }
    pub fn sse_rr(&mut self, op: Sse, d: Xmm, s: Xmm) {
        self.op(0xF2, false, &[0x0F, op as u8], d.0, Rm::R(s.0), 0);
    }
    pub fn sse_rm(&mut self, op: Sse, d: Xmm, m: Addr) {
        self.op(0xF2, false, &[0x0F, op as u8], d.0, Rm::M(m), 0);
    }
    pub fn ucomisd_rr(&mut self, a: Xmm, b: Xmm) {
        self.op(0x66, false, &[0x0F, 0x2E], a.0, Rm::R(b.0), 0);
    }
    pub fn ucomisd_rm(&mut self, a: Xmm, m: Addr) {
        self.op(0x66, false, &[0x0F, 0x2E], a.0, Rm::M(m), 0);
    }
    pub fn cvtsi2sd_rr(&mut self, d: Xmm, s: Gpr) {
        self.op(0xF2, true, &[0x0F, 0x2A], d.0, Rm::R(s.0), 0);
    }
    pub fn cvtsi2sd_rm(&mut self, d: Xmm, m: Addr) {
        self.op(0xF2, true, &[0x0F, 0x2A], d.0, Rm::M(m), 0);
    }
    pub fn cvttsd2si_rr(&mut self, d: Gpr, s: Xmm) {
        self.op(0xF2, true, &[0x0F, 0x2C], d.0, Rm::R(s.0), 0);
    }
    pub fn cvttsd2si_rm(&mut self, d: Gpr, m: Addr) {
        self.op(0xF2, true, &[0x0F, 0x2C], d.0, Rm::M(m), 0);
    }
    /// `movq xmm, r64`
    pub fn movq_xr(&mut self, d: Xmm, s: Gpr) {
        self.op(0x66, true, &[0x0F, 0x6E], d.0, Rm::R(s.0), 0);
    }
    /// `movq r64, xmm`
    pub fn movq_rx(&mut self, d: Gpr, s: Xmm) {
        self.op(0x66, true, &[0x0F, 0x7E], s.0, Rm::R(d.0), 0);
    }

    // ---- data ----

    pub fn dq(&mut self, x: u64) {
        self.buf.extend_from_slice(&x.to_le_bytes());
    }
    /// Pads with `int3` to a multiple of `n`.
    pub fn align(&mut self, n: usize) {
        while self.buf.len() % n != 0 {
            self.b(0xCC);
        }
    }
}
