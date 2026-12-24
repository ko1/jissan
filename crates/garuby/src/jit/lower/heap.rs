//! Heap reads and writes in line (docs/jit.md 5.14): instance variables of `self`, `Array#[]`,
//! `[]=`, `<<`, `size`, and the variables of an environment.
//!
//! An object is the address in its value: a header (class and shape, each 32 bits, numbers
//! that no collection changes) and its slots (docs/heap2.md 4.1).  So the machine code holds
//! no address: it compares the header's numbers with immediates and loads at offsets from
//! the value, which is read from its register after every call (docs/jit.md 3.1).  An address
//! taken from an object (an Array's elements) is a `derived` value: jissan's verifier refuses
//! one that is live across a call.
//!
//! What a test here refuses goes to the path the op had before (`interp_plain`: its helper,
//! then `jit_op`), not to a side exit: the two paths join, and nothing is assumed after them.

use super::*;
use crate::jit::kassan::HeapOp;
use crate::heap::{BLOCK_HEAD_BACK, LARGE_CAP_BACK, ENV_PARENT, ENV_VARS, HEADER_WORDS, INDEXED_LEN, INDEXED_PTR, OFF_CLASS, OFF_KIND, OFF_SHAPE, OFF_SLOTS, OFF_WORDS, SHAPE_EXT, SHAPE_SIDE};
use crate::insn::BinaryOp;
use crate::shape::{FROZEN, NO_SHAPE};
use crate::value::ClassId;

/// An op that `heap_op` does in line, with its operands.
enum Plan {
    /// The slot (None: the shape has no such variable, nil) of `self` if it has the shape.
    GetIvar(Opnd, u32, Option<u32>),
    SetIvar(Opnd, u32, u32, Opnd),
    /// An Array literal of these elements; a String literal of these bytes.
    NewArray(Vec<Opnd>),
    NewString((Vec<u8>, crate::enc::Tag)),
    /// A set that adds the variable: `self`, the shape before and after, the slot, the value.
    AddIvar(Opnd, u32, u32, u32, Opnd),
    /// `a[i]`: an Array's element, or a Fixnum's bit.
    Aref(Opnd, Opnd),
    Aset(Opnd, Opnd, Opnd),
    /// `a << x`: an Array gets an element, or a Fixnum is shifted.
    Ltlt(Opnd, Opnd),
    /// The Array, and the entry of `size` or `length` in `Vm::redefined`.
    Size(Opnd, u32),
    /// `to_array` of an Array: itself.
    ToArray(Opnd),
    /// `array_element`: the element, or nil past the end.
    Element(Opnd, u32),
}

impl Lower<'_> {
    /// **The one place that stores a value into a heap object** (a write barrier would go
    /// here: docs/heap2.md 4.6).
    pub(super) fn heap_store(&mut self, at: Mem, x: Opnd) { self.f.effect(self.cur, Op::Store(at, x, Width::W64)); }

    fn load(&mut self, at: Mem, w: Width) -> Val { self.f.ins(self.cur, Op::Load(at, w)) }

    /// An address inside the heap, or a reference without a register: dead before any call.
    fn load_derived(&mut self, at: Mem) -> Val {
        let t = self.f.derived();
        self.f.ins_to(self.cur, t, Op::Load(at, Width::W64));
        t
    }

    /// `x` is a reference (`Value::is_object`), or `slow`.
    pub(super) fn must_object(&mut self, x: Opnd, slow: Block) {
        self.must(Test::Bits(false, x, Opnd::Imm(7)), Fail::To(slow));
        self.must(Test::Cmp(Cond::Ne, x, Opnd::Imm(0)), Fail::To(slow));
    }

    /// `a` is an Array whose method (entry `bop` of `Vm::redefined`) is the builtin, or `slow`.
    /// Only an Array has the class (`Heap::elems`): a subclass's and a singleton class's
    /// objects have another number.
    fn must_array(&mut self, a: Opnd, bop: u32, slow: Block) {
        let t = self.load(Mem::new(Pin::Vm, (self.h.redefined.0 + 2 * bop as usize) as i32), Width::W8);
        self.must(Test::Bits(false, t.into(), Opnd::Imm(self.h.heap.array_flag)), Fail::To(slow));
        self.must_object(a, slow);
        let k = self.load(Mem::new(a, OFF_CLASS as i32), Width::W32);
        self.must(Test::Cmp(Cond::Eq, k.into(), Opnd::Imm(ClassId::ARRAY.0 as i64)), Fail::To(slow));
    }

    /// `x` is a heap object whose header has the class number `class` (a class that no
    /// immediate has: `RecvGuard::Heap`), or `slow`.
    pub(super) fn must_class(&mut self, x: Opnd, class: u32, slow: Block) {
        self.must_object(x, slow);
        let k = self.load(Mem::new(x, OFF_CLASS as i32), Width::W32);
        self.must(Test::Cmp(Cond::Eq, k.into(), Opnd::Imm(class as i64)), Fail::To(slow));
    }

    /// Integer's method (entry `bop` of `Vm::redefined`) is the builtin, or `slow`.
    fn must_integer(&mut self, bop: u32, slow: Block) {
        let t = self.load(Mem::new(Pin::Vm, (self.h.redefined.0 + 2 * bop as usize) as i32), Width::W8);
        self.must(Test::Bits(false, t.into(), Opnd::Imm(self.h.redefined.1)), Fail::To(slow));
    }

    /// `a` is an Array or of a subclass (its kind: `Heap::array`), or `slow`.
    fn must_kind_array(&mut self, a: Opnd, slow: Block) {
        self.must_object(a, slow);
        let k = self.load(Mem::new(a, OFF_KIND as i32), Width::W8);
        self.must(Test::Cmp(Cond::Eq, k.into(), Opnd::Imm(crate::heap::Kind::Array as i64)), Fail::To(slow));
    }

    /// The object `a` is not frozen (the top bit of its shape word), or `slow`.
    fn must_not_frozen(&mut self, a: Opnd, slow: Block) {
        const _: () = assert!(FROZEN == 1 << 31);
        let t = self.load(Mem::new(a, OFF_SHAPE as i32 + 3), Width::W8);
        self.must(Test::Bits(false, t.into(), Opnd::Imm(0x80)), Fail::To(slow));
    }

    /// `i` is a Fixnum that is an index into the Array `a` as it is (not negative, below the
    /// length), or `slow`.  Then the place of element `i`.
    fn element(&mut self, a: Opnd, i: Opnd, slow: Block) -> Mem {
        if !matches!(i, Opnd::Imm(_)) {
            self.must(Test::Bits(true, i, FIXNUM), Fail::To(slow));
        }
        // both tagged, unsigned: a negative index is above every length
        self.must(Test::CmpMem(Cond::Ult, i, Mem::new(a, INDEXED_LEN as i32)), Fail::To(slow));
        let p = self.load_derived(Mem::new(a, INDEXED_PTR as i32));
        match i {
            Opnd::Imm(bits) => Mem::new(p, (bits >> 1) as i32 * 8),
            _ => {
                // 8 n is 4 (2 n + 1) - 4
                let s = self.f.ins(self.cur, Op::Bin(BinOp::Shl, i, Opnd::Imm(2)));
                let at = self.f.derived();
                self.f.ins_to(self.cur, at, Op::Bin(BinOp::Add, p.into(), s.into()));
                Mem::new(at, -4)
            }
        }
    }

    /// The Array `a` gets the element `x`, if there is room for it, or `slow`.
    fn push(&mut self, a: Opnd, x: Opnd, slow: Block) {
        // Room in the block: its words (the header's one too; 0 for a large block)
        // are more than the length and 1, compared doubled as the length is tagged.
        let len = self.load(Mem::new(a, INDEXED_LEN as i32), Width::W64);
        let p = self.load_derived(Mem::new(a, INDEXED_PTR as i32));
        let head = self.load(Mem::new(p, -(BLOCK_HEAD_BACK as i32)), Width::W32);
        let words = self.f.ins(self.cur, Op::Bin(BinOp::And, head.into(), Opnd::Imm(0xffff)));
        let room = self.f.ins(self.cur, Op::Bin(BinOp::Shl, words.into(), Opnd::Imm(1)));
        let need = self.f.ins(self.cur, Op::Bin(BinOp::Add, len.into(), Opnd::Imm(1)));
        let (push, large) = (self.f.block(), self.f.block());
        self.f.term(self.cur, Term::Br(Test::Cmp(Cond::Ult, need.into(), room.into()), push.into(), large.into()));
        // A large block says its room in the word before.
        self.cur = large;
        self.must(Test::Cmp(Cond::Eq, words.into(), Opnd::Imm(0)), Fail::To(slow));
        let cap = self.load(Mem::new(p, -(LARGE_CAP_BACK as i32)), Width::W64);
        let room = self.f.ins(self.cur, Op::Bin(BinOp::Shl, cap.into(), Opnd::Imm(1)));
        self.must(Test::Cmp(Cond::Ult, len.into(), room.into()), Fail::To(slow));
        self.f.term(self.cur, Term::Jmp(push.into()));
        self.cur = push;
        let s = self.f.ins(self.cur, Op::Bin(BinOp::Shl, len.into(), Opnd::Imm(2)));
        let at = self.f.derived();
        self.f.ins_to(self.cur, at, Op::Bin(BinOp::Add, p.into(), s.into()));
        self.heap_store(Mem::new(at, -4), x);
        let n = self.f.ins(self.cur, Op::Bin(BinOp::Add, len.into(), Opnd::Imm(2)));
        self.f.effect(self.cur, Op::Store(Mem::new(a, INDEXED_LEN as i32), n.into(), Width::W64));
    }

    /// `IterElem`: the index is below the length.
    pub(super) fn iter_elem(&mut self, dst: Value, recv: Value, i: Value) -> Result<(), String> {
        let (a, i) = (self.opnd(recv)?, self.opnd(i)?);
        let p = self.load_derived(Mem::new(a, INDEXED_PTR as i32));
        let s = self.f.ins(self.cur, Op::Bin(BinOp::Shl, i, Opnd::Imm(2)));
        let at = self.f.derived();
        self.f.ins_to(self.cur, at, Op::Bin(BinOp::Add, p.into(), s.into()));
        let t = self.new_val(dst, false)?;
        self.f.ins_to(self.cur, t, Op::Load(Mem::new(at, -4), Width::W64));
        Ok(())
    }

    /// `IterPush`: in line, or the helper that makes room (it does not collect).
    pub(super) fn iter_push(&mut self, arr: Value, v: Value) -> Result<(), String> {
        let (a, x) = (self.opnd(arr)?, self.opnd(v)?);
        let (slow, join) = (self.f.block(), self.f.block());
        self.f.set_cold(slow);
        self.push(a, x, slow);
        self.f.term(self.cur, Term::Jmp(join.into()));
        self.f.ins(slow, Op::CallRt { helper: self.h.iter_push, args: vec![Pin::Vm.into(), a, x] });
        self.f.term(slow, Term::Jmp(join.into()));
        self.cur = join;
        Ok(())
    }

    /// The environment `hops` around `e`.
    fn env(&mut self, e: Opnd, hops: u32) -> Opnd {
        (0..hops).fold(e, |e, _| self.load_derived(Mem::new(e, ENV_PARENT as i32)).into())
    }

    /// An `Interp` whose op reads or writes the heap, with its usual case in line.  False:
    /// not such an op (or not one whose case is known), nothing is made.
    pub(super) fn heap_op(&mut self, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<bool, String> {
        use crate::code::Op as C;
        let hi = self.h.heap;
        if !hi.on {
            return Ok(false);
        }
        let pc = self.map.inst_pc[inst as usize];
        let op = self.code.ops[pc as usize].get().unfused();
        // a value in a register (a constant is no object)
        let val = |s: &Self, r: u32| uses.iter().find(|u| s.reg(**u) == r).and_then(|u| s.opnd[u.index()]).filter(|o| matches!(o, Opnd::Val(_)));
        let any = |s: &Self, r: u32| uses.iter().find(|u| s.reg(**u) == r).and_then(|u| s.opnd[u.index()]);
        // an index: a value, or a Fixnum that is not negative and small
        let index = |s: &Self, r: u32| any(s, r).filter(|o| !matches!(o, Opnd::Imm(b) if b & 1 == 0 || *b < 0 || *b > 1 << 24));
        let used = dst.filter(|d| self.uses[d.index()] > 0);
        // The slot a cache names, where it is once the slots are in line (`Vm::ivar_slot`;
        // None: it has none, or it is the 16-bit form of a send's cache).
        let in_line = |slot: u32| (slot != hi.no_slot).then_some(slot & !hi.slow_slot).filter(|i| (*i as usize) < crate::heap::MAX_SLOTS);
        let plan = match op {
            // The compiler laid the environments out: nothing to test, no other path.
            C::GetLocal(_, e, p) => {
                let Some(e) = val(self, e) else { return Ok(false) };
                if let Some(d) = used {
                    let e = self.env(e, p >> 24);
                    let t = self.new_val(d, false)?;
                    self.f.ins_to(self.cur, t, Op::Load(Mem::new(e, (ENV_VARS + 8 * (p & 0xff_ffff) as usize) as i32), Width::W64));
                }
                return Ok(true);
            }
            C::SetLocal(e, p, v) => {
                let (Some(e), Some(v)) = (val(self, e), any(self, v)) else { return Ok(false) };
                let e = self.env(e, p >> 24);
                self.heap_store(Mem::new(e, (ENV_VARS + 8 * (p & 0xff_ffff) as usize) as i32), v);
                return Ok(true);
            }
            // (the cache as it is now: another shape goes to the helper, which reads the op again)
            // Slots out of line (`SHAPE_EXT`: the first objects of a class) are put in line by
            // the next collection, which only clears that bit: the code is made for then.
            C::GetInstanceVariable(_, shape, slot) if shape != NO_SHAPE && shape & SHAPE_SIDE == 0 && used.is_some() => match (self.this, in_line(slot)) {
                (Some(s), _) if slot == hi.no_slot => Plan::GetIvar(s, shape & !SHAPE_EXT, None),
                (Some(s), Some(i)) => Plan::GetIvar(s, shape & !SHAPE_EXT, Some(i)),
                _ => return Ok(false),
            },
            C::SetInstanceVariable(v, shape, slot) if shape != NO_SHAPE && shape & (FROZEN | SHAPE_SIDE) == 0 && used.is_none() => match (self.this, in_line(slot), any(self, v)) {
                (Some(s), Some(i), Some(v)) => Plan::SetIvar(s, shape & !SHAPE_EXT, i, v),
                _ => return Ok(false),
            },
            // The op has no cache of its own, or one for objects that have the variable: the
            // set that adds it is tried (the transition of `Vm::ivcs`, `Sites::ivar_adds`).
            C::SetInstanceVariable(v, ..) if used.is_none() && self.hs.ivar_adds.contains_key(&pc) => match (self.this, any(self, v)) {
                (Some(s), Some(v)) => {
                    let (shape, next, slot) = self.hs.ivar_adds[&pc];
                    Plan::AddIvar(s, shape, next, slot, v)
                }
                _ => return Ok(false),
            },
            C::NewArray(_, start, len) if used.is_some() && len as usize <= super::alloc::MAX_LITERAL_ELEMS => {
                let regs = &self.code.pool[start as usize..(start + len) as usize];
                match regs.iter().map(|r| any(self, r.index() as u32)).collect::<Option<Vec<_>>>() {
                    Some(elems) => Plan::NewArray(elems),
                    None => return Ok(false),
                }
            }
            C::NewString(..) if used.is_some() && self.hs.strings.contains_key(&pc) => Plan::NewString(self.hs.strings[&pc].clone()),
            C::OptAref(_, a, i, _) if used.is_some() => match (val(self, a), index(self, i)) {
                (Some(a), Some(i)) => Plan::Aref(a, i),
                _ => return Ok(false),
            },
            C::OptAset(a, i, v, _) if used.is_none() => match (val(self, a), index(self, i), any(self, v)) {
                (Some(a), Some(i), Some(v)) => Plan::Aset(a, i, v),
                _ => return Ok(false),
            },
            C::OptLtlt(_, a, x, _) => match (any(self, a), any(self, x)) {
                (Some(a), Some(x)) if !matches!(a, Opnd::Imm(b) if b & 1 == 0) => Plan::Ltlt(a, x),
                _ => return Ok(false),
            },
            C::ToArray(_, v) | C::SplatArray(_, v, 1) if used.is_some() => match val(self, v) {
                Some(v) => Plan::ToArray(v),
                None => return Ok(false),
            },
            C::ArrayElement(_, v, i) if used.is_some() && i < 1 << 20 => match val(self, v) {
                Some(v) => Plan::Element(v, i),
                None => return Ok(false),
            },
            C::OptSize(_, a, site) if used.is_some() => match val(self, a) {
                Some(a) => Plan::Size(a, if site & crate::code::OPT_LENGTH != 0 { self.h.bops.1 } else { self.h.bops.0 }),
                None => return Ok(false),
            },
            _ => return Ok(false),
        };
        let slow = self.f.block();
        self.f.set_cold(slow);
        if self.stress {
            // exit stress: the other path at some of them
            let r = self.f.ins(self.cur, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.must(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), Fail::To(slow));
        }
        let ends = self.plan(plan, slow, self.k.self_heap)?;
        self.join(ends, slow, dst, inst, uses)?;
        Ok(true)
    }

    /// `Heap`: the op's usual case, or out by `state`.
    pub(super) fn heap_in_clone(&mut self, op: HeapOp, dst: Option<Value>, uses: &[Value], state: Value) -> Result<(), String> {
        let e = self.exit(state)?;
        self.stress(self.cur, e);
        let slow = self.leaving(e);
        let u: Vec<Opnd> = uses.iter().map(|v| self.opnd(*v)).collect::<Result<_, _>>()?;
        let a = u[0];
        let used = dst.filter(|d| self.uses[d.index()] > 0);
        let word = |class: u32, shape: u32| Opnd::Imm(((shape as u64) << 32 | class as u64) as i64);
        let nil = Opnd::Imm(V::NIL.raw() as i64);
        let ends = match op {
            _ if op.checked() => vec![(self.cur, self.checked(op, a, &u))],
            HeapOp::GetIvar { shape, slot, known, .. } => self.plan(Plan::GetIvar(a, shape, slot), slow, known)?,
            HeapOp::SetIvar { shape, slot, known, .. } => self.plan(Plan::SetIvar(a, shape, slot, u[1]), slow, known)?,
            HeapOp::AttrGet { class, shape, slot, .. } => {
                self.must_object(a, slow);
                let w = self.load(Mem::new(a, 0), Width::W64);
                self.must(Test::Cmp(Cond::Eq, w.into(), word(class, shape)), Fail::To(slow));
                let v = match slot {
                    Some(i) => self.load(Mem::new(a, (OFF_SLOTS + 8 * i as usize) as i32), Width::W64).into(),
                    None => nil,
                };
                vec![(self.cur, Some(v))]
            }
            HeapOp::AttrSet { class, shape, slot, .. } => {
                self.must_object(a, slow);
                let w = self.load(Mem::new(a, 0), Width::W64);
                self.must(Test::Cmp(Cond::Eq, w.into(), word(class, shape)), Fail::To(slow));
                self.heap_store(Mem::new(a, (OFF_SLOTS + 8 * slot as usize) as i32), u[1]);
                vec![(self.cur, Some(u[1]))]
            }
            HeapOp::Aref { any } => {
                let (slow, more) = self.or_ask(any, self.h.aref, vec![Pin::Vm.into(), a, u[1]], slow);
                let mut ends = self.plan(Plan::Aref(a, u[1]), slow, false)?;
                ends.extend(more);
                ends
            }
            HeapOp::Aset => self.plan(Plan::Aset(a, u[1], u[2]), slow, false)?,
            HeapOp::Ltlt => self.plan(Plan::Ltlt(a, u[1]), slow, false)?,
            HeapOp::Size { length, any } => {
                let bop = if length { self.h.bops.1 } else { self.h.bops.0 };
                let (slow, more) = self.or_ask(any, self.h.size, vec![Pin::Vm.into(), a, Opnd::Imm(bop as i64)], slow);
                let mut ends = self.plan(Plan::Size(a, bop), slow, false)?;
                ends.extend(more);
                ends
            }
            HeapOp::ToArray => self.plan(Plan::ToArray(a), slow, false)?,
            HeapOp::Element(i) => self.plan(Plan::Element(a, i), slow, false)?,
            HeapOp::GetLocal(p) => {
                let v = match used {
                    Some(_) => {
                        let e = self.env(a, p >> 24);
                        self.load(Mem::new(e, (ENV_VARS + 8 * (p & 0xff_ffff) as usize) as i32), Width::W64).into()
                    }
                    None => nil,
                };
                vec![(self.cur, Some(v))]
            }
            HeapOp::SetLocal(p) => {
                let e = self.env(a, p >> 24);
                self.heap_store(Mem::new(e, (ENV_VARS + 8 * (p & 0xff_ffff) as usize) as i32), u[1]);
                vec![(self.cur, None)]
            }
            HeapOp::Not => {
                // (nil is 4, false 0, true 0x14: `GuardMethod` is for their `!`)
                let (no, yes) = (self.f.block(), self.f.block());
                self.f.term(self.cur, Term::Br(Test::Bits(false, a, Opnd::Imm(!(V::NIL.raw() as i64))), yes.into(), no.into()));
                self.cur = no;
                self.must(Test::Cmp(Cond::Eq, a, Opnd::Imm(V::TRUE.raw() as i64)), Fail::To(slow));
                vec![(yes, Some(Opnd::Imm(V::TRUE.raw() as i64))), (self.cur, Some(Opnd::Imm(V::FALSE.raw() as i64)))]
            }
        };
        let join = self.f.block();
        for (b, x) in ends {
            let args = if used.is_some() { vec![x.ok_or("a heap op with a value and none made")?] } else { Vec::new() };
            self.f.term(b, Term::Jmp(Edge::new(join, &args)));
        }
        if let Some(d) = used {
            let t = self.new_val(d, false)?;
            self.f.param(join, t);
        }
        self.cur = join;
        Ok(())
    }

    /// An instance variable of an object that was tested before.
    fn checked(&mut self, op: HeapOp, a: Opnd, u: &[Opnd]) -> Option<Opnd> {
        if self.h.check_shape != 0 && let Some((shape, class)) = op.shape() {
            let args = vec![Pin::Vm.into(), a, Opnd::Imm(shape as i64), Opnd::Imm(class.unwrap_or(u32::MAX) as i64)];
            self.f.ins(self.cur, Op::CallRt { helper: self.h.check_shape, args });
        }
        let at = |i: u32| Mem::new(a, (OFF_SLOTS + 8 * i as usize) as i32);
        match op {
            HeapOp::GetIvar { slot, .. } | HeapOp::AttrGet { slot, .. } => Some(match slot {
                Some(i) => self.load(at(i), Width::W64).into(),
                None => Opnd::Imm(V::NIL.raw() as i64),
            }),
            HeapOp::SetIvar { slot, .. } => {
                self.heap_store(at(slot), u[1]);
                None
            }
            HeapOp::AttrSet { slot, .. } => {
                self.heap_store(at(slot), u[1]);
                Some(u[1])
            }
            _ => unreachable!("an op that tests no shape"),
        }
    }

    /// If `any`: a block that asks the helper of the op, which only reads (no collection, no
    /// frame), and where that ends with the value; `slow` if it does not know either.
    fn or_ask(&mut self, any: bool, helper: usize, args: Vec<Opnd>, slow: Block) -> (Block, Option<(Block, Option<Opnd>)>) {
        if !any {
            return (slow, None);
        }
        let (ask, there) = (self.f.block(), self.f.block());
        let r = self.f.ins(ask, Op::CallRt { helper, args });
        self.f.term(ask, Term::Br(Test::Cmp(Cond::Ne, r.into(), Opnd::Imm(MISS as i64)), there.into(), slow.into()));
        (ask, Some((there, Some(r.into()))))
    }

    /// The case of `plan` in line; what it refuses goes to `slow`.  Where each path ends, with
    /// the op's value.  `known`: the object of an instance variable is a heap object for sure.
    fn plan(&mut self, plan: Plan, slow: Block, known: bool) -> Result<Vec<(Block, Option<Opnd>)>, String> {
        let hi = self.h.heap;
        let mut ends: Vec<(Block, Option<Opnd>)> = Vec::new();
        let nil = Opnd::Imm(V::NIL.raw() as i64);
        match plan {
            Plan::GetIvar(s, shape, slot) => {
                self.must_shape(s, shape, slow, known);
                let v = match slot {
                    Some(i) => self.load(Mem::new(s, (OFF_SLOTS + 8 * i as usize) as i32), Width::W64).into(),
                    None => nil,
                };
                ends.push((self.cur, Some(v)));
            }
            Plan::SetIvar(s, shape, slot, v) => {
                self.must_shape(s, shape, slow, known);
                self.heap_store(Mem::new(s, (OFF_SLOTS + 8 * slot as usize) as i32), v);
                ends.push((self.cur, None));
            }
            Plan::NewArray(elems) => {
                let p = self.new_literal(&elems, None, slow)?;
                ends.push((self.cur, Some(p.into())));
            }
            Plan::NewString((bytes, tag)) => {
                let p = self.new_literal(&[], Some((&bytes, tag)), slow)?;
                ends.push((self.cur, Some(p.into())));
            }
            Plan::AddIvar(s, shape, next, slot, v) => {
                self.must_shape(s, shape, slow, known);
                // Room in line: the object's words (the high half of the 32 bits at `OFF_KIND`)
                // are the header's and more than `slot`.
                const _: () = assert!(OFF_WORDS == OFF_KIND + 2 && cfg!(target_endian = "little"));
                let w = self.load(Mem::new(s, OFF_KIND as i32), Width::W32);
                self.must(Test::Cmp(Cond::Uge, w.into(), Opnd::Imm(((HEADER_WORDS as i64) + slot as i64 + 1) << 16)), Fail::To(slow));
                self.heap_store(Mem::new(s, (OFF_SLOTS + 8 * slot as usize) as i32), v);
                // (not a reference: the shape's number)
                self.f.effect(self.cur, Op::Store(Mem::new(s, OFF_SHAPE as i32), Opnd::Imm(next as i64), Width::W32));
                ends.push((self.cur, None));
            }
            Plan::Aref(a, i) => {
                let (bit, array) = (self.f.block(), self.f.block());
                self.f.term(self.cur, Term::Br(Test::Bits(true, a, FIXNUM), bit.into(), array.into()));
                // Bit k of a Fixnum is bit k + 1 of its word (k up to 62; more: the helper).
                self.cur = bit;
                self.must_integer(BinaryOp::Aref as u32, slow);
                let count: Opnd = match i {
                    Opnd::Imm(k) => Opnd::Imm(((k >> 1) + 1).min(63)),
                    _ => {
                        self.must(Test::Bits(true, i, FIXNUM), Fail::To(slow));
                        self.must(Test::Cmp(Cond::Ult, i, Opnd::Imm(127)), Fail::To(slow));
                        let c = self.f.ins(self.cur, Op::Bin(BinOp::Add, i, Opnd::Imm(1)));
                        self.f.ins(self.cur, Op::Bin(BinOp::Shr, c.into(), Opnd::Imm(1))).into()
                    }
                };
                let t = self.f.ins(self.cur, Op::Bin(BinOp::Sar, a, count));
                let t = self.f.ins(self.cur, Op::Bin(BinOp::And, t.into(), Opnd::Imm(1)));
                let t = self.f.ins(self.cur, Op::Bin(BinOp::Shl, t.into(), Opnd::Imm(1)));
                let v = self.f.ins(self.cur, Op::Bin(BinOp::Add, t.into(), Opnd::Imm(1)));
                ends.push((self.cur, Some(v.into())));
                self.cur = array;
                self.must_array(a, BinaryOp::Aref as u32, slow);
                let at = self.element(a, i, slow);
                let v = self.load(at, Width::W64);
                ends.push((self.cur, Some(v.into())));
            }
            Plan::Aset(a, i, v) => {
                self.must_array(a, hi.aset, slow);
                self.must_not_frozen(a, slow);
                let at = self.element(a, i, slow);
                self.heap_store(at, v);
                ends.push((self.cur, None));
            }
            Plan::Ltlt(a, x) => {
                if let Opnd::Val(_) = a {
                    let (shift, array) = (self.f.block(), self.f.block());
                    self.f.term(self.cur, Term::Br(Test::Bits(true, a, FIXNUM), shift.into(), array.into()));
                    self.cur = array;
                    self.must_array(a, BinaryOp::Ltlt as u32, slow);
                    self.must_not_frozen(a, slow);
                    self.push(a, x, slow);
                    ends.push((self.cur, Some(a)));
                    self.cur = shift;
                }
                // A Fixnum shifted by 0 to 62: 2 n shifted and back is the same if nothing
                // was lost, and then n << k is a Fixnum.
                self.must_integer(BinaryOp::Ltlt as u32, slow);
                let count: Option<Opnd> = match x {
                    Opnd::Imm(k) => (k & 1 == 1 && (1..=125).contains(&k)).then_some(Opnd::Imm(k >> 1)),
                    _ => {
                        self.must(Test::Bits(true, x, FIXNUM), Fail::To(slow));
                        self.must(Test::Cmp(Cond::Ult, x, Opnd::Imm(127)), Fail::To(slow));
                        Some(self.f.ins(self.cur, Op::Bin(BinOp::Shr, x, Opnd::Imm(1))).into())
                    }
                };
                match count {
                    None => self.f.term(self.cur, Term::Jmp(slow.into())),
                    Some(count) => {
                        let n2: Opnd = match a {
                            Opnd::Imm(b) => Opnd::Imm(b - 1),
                            _ => self.f.ins(self.cur, Op::Bin(BinOp::Sub, a, Opnd::Imm(1))).into(),
                        };
                        let s = self.f.ins(self.cur, Op::Bin(BinOp::Shl, n2, count));
                        let back = self.f.ins(self.cur, Op::Bin(BinOp::Sar, s.into(), count));
                        self.must(Test::Cmp(Cond::Eq, back.into(), n2), Fail::To(slow));
                        let v = self.f.ins(self.cur, Op::Bin(BinOp::Add, s.into(), Opnd::Imm(1)));
                        ends.push((self.cur, Some(v.into())));
                    }
                }
            }
            Plan::Size(a, bop) => {
                self.must_array(a, bop, slow);
                // the length is kept as a Fixnum
                let v = self.load(Mem::new(a, INDEXED_LEN as i32), Width::W64);
                ends.push((self.cur, Some(v.into())));
            }
            Plan::ToArray(a) => {
                self.must_kind_array(a, slow);
                ends.push((self.cur, Some(a)));
            }
            Plan::Element(a, i) => {
                self.must_kind_array(a, slow);
                let (there, past) = (self.f.block(), self.f.block());
                self.f.term(self.cur, Term::Br(Test::CmpMem(Cond::Ult, Opnd::Imm((2 * i + 1) as i64), Mem::new(a, INDEXED_LEN as i32)), there.into(), past.into()));
                ends.push((past, Some(nil)));
                self.cur = there;
                let p = self.load_derived(Mem::new(a, INDEXED_PTR as i32));
                let v = self.load(Mem::new(p, i as i32 * 8), Width::W64);
                ends.push((self.cur, Some(v.into())));
            }
        }
        Ok(ends)
    }

    /// The paths in line (`ends`: where each ends, with the op's value) and the op's other
    /// path, made here in `slow`, join.
    fn join(&mut self, ends: Vec<(Block, Option<Opnd>)>, slow: Block, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<(), String> {
        let used = dst.filter(|d| self.uses[d.index()] > 0);
        self.cur = slow;
        self.interp_plain(slow, dst, inst, uses)?;
        let (slow, join) = (self.cur, self.f.block());
        match used {
            Some(d) => {
                let y = self.opnd(d)?;
                for (b, x) in ends {
                    let x = x.ok_or("an op in line with a value and none made")?;
                    self.f.term(b, Term::Jmp(Edge::new(join, &[x])));
                }
                self.f.term(slow, Term::Jmp(Edge::new(join, &[y])));
                let t = self.new_val(d, false)?;
                self.f.param(join, t);
            }
            None => {
                ends.iter().for_each(|(b, _)| self.f.term(*b, Term::Jmp(join.into())));
                self.f.term(slow, Term::Jmp(join.into()));
            }
        }
        self.cur = join;
        Ok(())
    }

    /// `Attr`: the patch point; then, if the receiver's first word is the class and the shape
    /// the site's cache had, the load or the store.  Else the send as `Interp` does it.
    pub(super) fn attr(&mut self, dst: Value, recv: Value, arg: Value, site: u32, inst: u32, uses: &[Value], state: Value) -> Result<(), String> {
        const _: () = assert!(OFF_CLASS == 0 && OFF_SHAPE == 4);
        let a = self.k.attr_sites[site as usize];
        let e = self.exit(state)?;
        self.stress(self.cur, e);
        self.f.effect(self.cur, Op::PatchPoint(e));
        // (after the way out, as in `call`; `recv` and `arg` are among `uses`)
        self.words(uses)?;
        let (r, x) = (self.opnd(recv)?, self.opnd(arg)?);
        if !matches!(r, Opnd::Val(_)) {
            return self.interp_plain(self.cur, Some(dst), inst, uses);
        }
        let slow = self.f.block();
        self.f.set_cold(slow);
        if self.stress {
            let r = self.f.ins(self.cur, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.must(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), Fail::To(slow));
        }
        if !(self.k.self_heap && self.this == Some(r)) {
            self.must_object(r, slow);
        }
        let w = self.load(Mem::new(r, 0), Width::W64);
        let word = ((a.shape as u64) << 32 | a.class as u64) as i64;
        self.must(Test::Cmp(Cond::Eq, w.into(), Opnd::Imm(word)), Fail::To(slow));
        let v = match (a.writer, a.slot) {
            (false, None) => Opnd::Imm(V::NIL.raw() as i64),
            (false, Some(i)) => self.load(Mem::new(r, (OFF_SLOTS + 8 * i as usize) as i32), Width::W64).into(),
            (true, Some(i)) => {
                self.heap_store(Mem::new(r, (OFF_SLOTS + 8 * i as usize) as i32), x);
                x
            }
            (true, None) => return Err("an attr_writer without a slot".to_string()),
        };
        self.join(vec![(self.cur, Some(v))], slow, Some(dst), inst, uses)
    }

    /// `self` (`s`) has the shape word `shape`, or `slow`.  A body that assumes `self`'s
    /// class knows it for a reference (`known`: `Kfunc::self_heap`).
    fn must_shape(&mut self, s: Opnd, shape: u32, slow: Block, known: bool) {
        if !known {
            self.must_object(s, slow);
        }
        let now = self.load(Mem::new(s, OFF_SHAPE as i32), Width::W32);
        self.must(Test::Cmp(Cond::Eq, now.into(), Opnd::Imm(shape as i64)), Fail::To(slow));
    }
}
