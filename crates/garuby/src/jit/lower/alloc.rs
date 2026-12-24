//! Allocation in line (docs/jit.md 5.15): `Class#new` of a class whose instances are plain
//! objects, an Array literal, a short String literal.
//!
//! The object is made by bumping the heap's `top` (read from the VM: the code holds no
//! address) if that stays within `limit`, which is the whole test for "no collection is due"
//! (docs/heap2.md 6.4.5; under GC stress `limit` is the space's base, so the test always
//! fails).  If it fails nothing was done, and the op is the interpreter's, which collects.
//! So the path in line has no GC point between the bump and the last store of the object's
//! header and words: no collection sees an object half made.  What is written is what the
//! heap's constructors write (`Heap::plain_header`, `literal_words`; heap/tests.rs
//! `words_in_line`).

use super::super::kassan::Alloc;
use super::*;
use crate::heap::{BLOCK_HEAD_BACK, Heap, INDEXED_BYTES, INDEXED_LEN, INDEXED_PTR, OFF_SLOTS};
use crate::value::ClassId;

/// An Array literal of more elements than this is not made in line.
pub(super) const MAX_LITERAL_ELEMS: usize = 8;

impl Lower<'_> {
    /// A store of a value into an object that this code just made and nothing else has
    /// seen: no write barrier would be needed for it (the object is the youngest), unlike
    /// `heap_store`'s.
    fn init_store(&mut self, at: Mem, x: Opnd) { self.f.effect(self.cur, Op::Store(at, x, Width::W64)); }

    /// A word of such an object that is no reference (an immediate; a header's word).
    fn init_word(&mut self, at: Mem, bits: u64) {
        if i32::try_from(bits as i64).is_ok() {
            return self.f.effect(self.cur, Op::Store(at, Opnd::Imm(bits as i64), Width::W64));
        }
        for (d, half) in [(0, bits as u32), (4, (bits >> 32) as u32)] {
            self.f.effect(self.cur, Op::Store(Mem::new(at.base, at.disp + d), Opnd::Imm(half as i32 as i64), Width::W32));
        }
    }

    /// `bytes` of the heap, by moving its `top` if that stays within `limit`; else `slow`,
    /// and nothing is done.  The address is no object until its header and every word of it
    /// are written, which the caller does before anything else.
    fn bump(&mut self, bytes: usize, slow: Block) -> Val {
        let hi = self.h.heap;
        let p = self.f.derived();
        self.f.ins_to(self.cur, p, Op::Load(Mem::new(Pin::Vm, hi.top), Width::W64));
        let end = self.f.derived();
        self.f.ins_to(self.cur, end, Op::Bin(BinOp::Add, p.into(), Opnd::Imm(bytes as i64)));
        self.must(Test::CmpMem(Cond::Ule, end.into(), Mem::new(Pin::Vm, hi.limit)), Fail::To(slow));
        self.f.effect(self.cur, Op::Store(Mem::new(Pin::Vm, hi.top), end.into(), Width::W64));
        p
    }

    /// An Array of `elems`, or (`string`) a String of the bytes with the tag, as `Heap::new_array` and
    /// `new_string` make one: the object and its block in one bump, or `slow`.
    pub(super) fn new_literal(&mut self, elems: &[Opnd], string: Option<(&[u8], crate::enc::Tag)>, slow: Block) -> Result<Val, String> {
        let bytes = string.map(|s| s.0);
        let n = bytes.map_or(elems.len(), |b| b.len());
        let (head, block, cap) = Heap::literal_words(string.map(|s| s.1), n).ok_or("a literal too large to make in line")?;
        let p = self.bump(Heap::array_bytes(cap), slow);
        self.init_word(Mem::new(p, 0), head[0]);
        self.init_word(Mem::new(p, 8), head[1]);
        let data = (INDEXED_BYTES + BLOCK_HEAD_BACK) as i32;
        let at = self.f.derived();
        self.f.ins_to(self.cur, at, Op::Bin(BinOp::Add, p.into(), Opnd::Imm(data as i64)));
        self.f.effect(self.cur, Op::Store(Mem::new(p, INDEXED_PTR as i32), at.into(), Width::W64));
        self.init_word(Mem::new(p, INDEXED_LEN as i32), (2 * n + 1) as u64);
        self.init_word(Mem::new(p, INDEXED_BYTES as i32), block);
        for (i, x) in elems.iter().enumerate() {
            self.init_store(Mem::new(p, data + 8 * i as i32), *x);
        }
        for (i, w) in bytes.unwrap_or(&[]).chunks(8).enumerate() {
            let mut word = [0u8; 8];
            word[..w.len()].copy_from_slice(w);
            self.init_word(Mem::new(p, data + 8 * i as i32), u64::from_le_bytes(word));
        }
        Ok(p)
    }

    /// `Call` of `Class#new` (`Callee::alloc`): the patch point (`new` and `initialize` are
    /// the methods they were, the class's objects have the size); the receiver is the class;
    /// then the object, and the native call of `initialize` with it as `self`.  Whatever
    /// fails, before anything is done, goes to the interpreter's send.
    pub(super) fn new_call(&mut self, dst: Value, c: &Callee, a: Alloc, inst: u32, uses: &[Value], state: Value) -> Result<(), String> {
        let (e, l) = (self.exit(state)?, self.h.layout);
        self.stress(self.cur, e);
        self.f.effect(self.cur, Op::PatchPoint(e));
        // (as `call`; before the object, for it may collect)
        self.words(uses)?;
        let want = V::class(ClassId(a.class)).raw() as i64;
        let head = Heap::plain_header(ClassId(a.class), a.cap as usize);
        let recv = self.opnd(uses[0])?;
        if matches!(recv, Opnd::Imm(b) if b != want) {
            return self.interp_plain(self.cur, Some(dst), inst, uses);
        }
        let used = self.uses[dst.index()] > 0;
        let (slow, join) = (self.f.block(), self.f.block());
        self.f.set_cold(slow);
        if self.stress {
            // exit stress: the interpreter's send at some of them
            let r = self.f.ins(self.cur, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.must(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), Fail::To(slow));
        }
        if let Opnd::Val(_) = recv {
            self.must(Test::Cmp(Cond::Eq, recv, Opnd::Imm(want)), Fail::To(slow));
        }
        if a.init {
            // (as `call`)
            self.must(Test::CmpMem(Cond::Ult, Pin::Frame.into(), Mem::new(Pin::Vm, l.vm_limit)), Fail::To(slow));
            if c.full {
                self.must(Test::CmpMem(Cond::Le, Opnd::Imm(0), Mem::new(Pin::Frame, l.f_cref)), Fail::To(slow));
            }
        }
        let p = self.bump(Heap::object_bytes(a.cap as usize), slow);
        self.init_word(Mem::new(p, 0), head[0]);
        self.init_word(Mem::new(p, 8), head[1]);
        for i in 0..a.cap as usize {
            self.init_word(Mem::new(p, (OFF_SLOTS + 8 * i) as i32), V::NIL.raw());
        }
        let b = self.cur;
        if a.init {
            let base = 8 * self.k.frame as i32;
            self.f.effect(b, Op::Store(Mem::new(Pin::Regs, base), p.into(), Width::W64));
            for i in 1..c.frame as usize {
                let o = match uses.get(i) {
                    Some(u) => self.opnd(*u)?,
                    None => Opnd::Imm(V::NIL.raw() as i64),
                };
                self.f.effect(b, Op::Store(Mem::new(Pin::Regs, base + 8 * i as i32), o, Width::W64));
            }
            self.frame_record(b, c, self.map.inst_pc[inst as usize]);
            // The send's value is in its register while `initialize` runs: a root, and read
            // from there after it (the arguments were read; a send in a `try` is no `Call`,
            // so nothing reads the register's old value if `initialize` raises).
            if used {
                self.f.effect(b, Op::StoreSlot(self.reg(dst), p.into()));
            }
            let r = self.native_call(b, Op::CallJitMem { cell: Mem::new(Pin::Vm, l.vm_cells + 8 * c.cell as i32), regs_adv: base, frame_adv: l.frame_size }, uses)?;
            let (exc, back) = (self.f.block(), self.f.block());
            self.f.term(exc, Term::Exit(self.exc));
            self.f.term(b, Term::Br(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(EXC as i64)), exc.into(), back.into()));
            if used {
                let t = self.f.homed(self.reg(dst));
                self.f.ins_to(back, t, Op::LoadSlot(self.reg(dst)));
                self.f.term(back, Term::Jmp(Edge::new(join, &[t.into()])));
            } else {
                self.f.term(back, Term::Jmp(join.into()));
            }
        } else {
            let out: &[Opnd] = if used { &[Opnd::Val(p)] } else { &[] };
            self.f.term(b, Term::Jmp(Edge::new(join, out)));
        }
        self.interp_call(slow, inst, uses, false)?;
        if used {
            let t = self.f.homed(self.reg(dst));
            self.f.ins_to(slow, t, Op::LoadSlot(self.reg(dst)));
            self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
            let d = self.new_val(dst, false)?;
            self.f.param(join, d);
        } else {
            self.f.term(slow, Term::Jmp(join.into()));
        }
        self.cur = join;
        Ok(())
    }
}
