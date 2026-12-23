//! A check of a body's exits against the interpreter's code (`GARUBY_JIT_CHECK=1`, and every
//! debug build; docs/jit.md 4.6): where the interpreter goes on with a frame, each register it
//! reads from there must be in the exit's snapshot; and an op the interpreter's code does must
//! have its operands, and what its handler reads, in their registers.  What is read is computed
//! from the ops alone, not from the SSA liveness that made the snapshots.

use super::kassan::{Kassan, Kfunc};
use crate::code::{Code, LowerMap, NO_PC, Op, SiteBlock};
use crate::vm::Vm;
use bassan::{ArgList, BitSet, Term, Value};

impl Vm<'_> {
    /// The register `op` writes, and those it reads (`self`'s only where it is an operand).
    fn op_regs(&self, code: &Code, op: Op, read: &mut dyn FnMut(u32)) -> Option<u32> {
        let list = |start: u32, len: u32, read: &mut dyn FnMut(u32)| ArgList { start, len }.get(&code.pool).iter().for_each(|v| read(v.0));
        let site = |site: u32, read: &mut dyn FnMut(u32)| {
            let s = &self.sites[site as usize];
            list(s.args.start, s.args.len, read);
            match s.block {
                SiteBlock::None => {}
                SiteBlock::Literal(_, r) | SiteBlock::Pass(r) | SiteBlock::Forward(r) => read(r),
            }
        };
        match op.unfused() {
            Op::Lit(d, _) | Op::GetConstant(d, ..) | Op::GetGlobal(d, _) | Op::OuterEnv(d) | Op::BlockProc(d) | Op::NewString(d, _) | Op::GetInstanceVariable(d, ..) | Op::GetClassVariable(d, _) => Some(d),
            Op::OptPlus(d, a, b, _) | Op::OptMinus(d, a, b, _) | Op::OptMult(d, a, b, _) | Op::OptDiv(d, a, b, _) | Op::OptMod(d, a, b, _) | Op::OptLt(d, a, b, _) | Op::OptLe(d, a, b, _) | Op::OptGt(d, a, b, _) | Op::OptGe(d, a, b, _) | Op::OptEq(d, a, b, _) | Op::OptNeq(d, a, b, _) | Op::OptAref(d, a, b, _) | Op::OptLtlt(d, a, b, _) | Op::OptAnd(d, a, b, _) | Op::OptGtgt(d, a, b, _) | Op::OptOr(d, a, b, _) | Op::CheckMatch(d, a, b, _) | Op::ConcatArray(d, a, b) | Op::NewRange(d, a, b) | Op::NewRangeExclusive(d, a, b) => {
                read(a);
                read(b);
                Some(d)
            }
            Op::OptPlusImm(d, a, ..) | Op::OptMinusImm(d, a, ..) | Op::OptLtImm(d, a, ..) | Op::OptLeImm(d, a, ..) | Op::OptGtImm(d, a, ..) | Op::OptGeImm(d, a, ..) | Op::OptEqImm(d, a, ..) | Op::OptNeqImm(d, a, ..) | Op::OptAndImm(d, a, ..) | Op::OptModImm(d, a, ..) | Op::OptOrImm(d, a, ..) | Op::OptNot(d, a, _) | Op::SingletonClass(d, a, _) | Op::GetConstantFrom(d, a, _) | Op::OptBlockGiven(d, a, _) | Op::Defined(d, _, a, _) | Op::GetLocal(d, a, _) | Op::NewEnv(d, a, _) | Op::NewLambda(d, a, _) | Op::ArgumentMissing(d, a) | Op::SplatArray(d, a, _) | Op::ToArray(d, a) | Op::ArrayElement(d, a, _) | Op::ArrayRest(d, a, _) | Op::ArrayPost(d, a, _) | Op::ToS(d, a) | Op::Intern(d, a) | Op::Move(d, a) | Op::OptSize(d, a, _) => {
                read(a);
                Some(d)
            }
            Op::OptAset(a, b, c, _) => {
                [a, b, c].into_iter().for_each(read);
                None
            }
            Op::Send(d, a, s) => {
                read(a);
                site(s, read);
                Some(d)
            }
            Op::Super(d, s) => {
                site(s, read);
                Some(d)
            }
            Op::DefineClass(d, a, def) => {
                read(a);
                self.class_defs[def as usize].under.into_iter().for_each(read);
                Some(d)
            }
            Op::InvokeBlock(d, start, len, ..) | Op::NewArray(d, start, len) | Op::NewHash(d, start, len) => {
                list(start, len, read);
                Some(d)
            }
            Op::ConcatStrings(d, start, len, _) => {
                list(start, len.get(), read);
                Some(d)
            }
            Op::SetLocal(a, _, b) | Op::SetConstantIn(a, _, b) => {
                read(a);
                read(b);
                None
            }
            Op::DefineSingletonMethod(a, ..) | Op::UndefMethod(a) | Op::SetConstant(_, a) | Op::SetGlobal(_, a) | Op::Raise(a) | Op::SetInstanceVariable(a, ..) | Op::SetClassVariable(_, a) | Op::Break(a) | Op::NonlocalReturn(a) | Op::Branch(a, ..) | Op::BranchNil(a, ..) | Op::Return(a) => {
                read(a);
                None
            }
            Op::DefineMethod(..) | Op::SetMethodAlias(..) | Op::Jump(_) | Op::Unreachable | Op::Enter(_) | Op::LoopHead(_) => None,
            op => unreachable!("{op:?} is fused"),
        }
    }

    /// By pc: the registers read from there on before they are written.
    fn live_regs(&self, code: &Code) -> Vec<BitSet> {
        let mut live = vec![BitSet::new(code.nregs as usize); code.ops.len()];
        let mut changed = true;
        while std::mem::take(&mut changed) {
            for (pc, op) in code.ops.iter().enumerate().rev() {
                let mut now = BitSet::new(code.nregs as usize);
                match op.get() {
                    Op::Jump(t) => _ = now.union_with(&live[t as usize]),
                    Op::Branch(_, t, e) | Op::BranchNil(_, t, e) => {
                        now.union_with(&live[t as usize]);
                        now.union_with(&live[e as usize]);
                    }
                    Op::Return(_) | Op::Unreachable | Op::Raise(_) | Op::Break(_) | Op::NonlocalReturn(_) => {}
                    _ => _ = now.union_with(&live[pc + 1]),
                }
                let mut read = Vec::new();
                if let Some(d) = self.op_regs(code, op.get(), &mut |r| read.push(r)) {
                    now.remove(d as usize);
                }
                if let Some(h) = code.handler(pc) {
                    let mut to = live[h.target as usize].clone();
                    to.remove(h.exc as usize);
                    now.union_with(&to);
                }
                read.into_iter().for_each(|r| now.insert(r as usize));
                changed |= live[pc].union_with(&now);
            }
        }
        live
    }

    /// The registers that nothing writes: as the frame was made, arguments or nil.
    fn fixed_regs(&self, code: &Code) -> BitSet {
        let mut fixed = BitSet::new(code.nregs as usize);
        (0..code.nregs as usize).for_each(|r| fixed.insert(r));
        for (pc, op) in code.ops.iter().enumerate() {
            let d = self.op_regs(code, op.get(), &mut |_| {});
            d.into_iter().chain(code.handler(pc).map(|h| h.exc)).for_each(|r| fixed.remove(r as usize));
        }
        fixed
    }

    /// The exits and ops of `k`, a body of `func` (of its loop at `head`), that leave a register
    /// out, and what a loop's body takes from a register that is dead there (empty: none).
    pub(crate) fn jit_check_frames(&self, k: &Kfunc, map: &LowerMap, func: u32, head: Option<u32>) -> Vec<String> {
        let mut errs = Vec::new();
        let top = self.codes[func as usize];
        let mut lives: std::collections::HashMap<u32, Vec<BitSet>> = Default::default();
        let fixed = self.fixed_regs(top);
        let nil = |func: u32, r: u32| {
            let c = self.codes[func as usize];
            r > c.nparams && self.fixed_regs(c).contains(r as usize)
        };
        // The registers read from `pc` of `func` on (`but`: it is written first) that `has` lacks.
        let mut lack = |func: u32, pc: u32, but: Option<u32>, has: &dyn Fn(u32) -> bool| -> Vec<usize> {
            let live = lives.entry(func).or_insert_with(|| self.live_regs(self.codes[func as usize]));
            live[pc as usize].iter().filter(|&r| Some(r as u32) != but && !has(r as u32)).collect()
        };
        if let Some(head) = head {
            let has: Vec<u32> = k.f.blocks[0].params.iter().map(|p| k.reg[p.index()]).collect();
            let live = self.live_regs(top);
            let dead: Vec<u32> = has.into_iter().filter(|&r| !fixed.contains(r as usize) && !live[head as usize].contains(r as usize)).collect();
            if !dead.is_empty() {
                errs.push(format!("the entry at pc {head}: registers {dead:?} hold nothing there"));
            }
        }
        let mut consts = std::collections::HashMap::new();
        for i in k.f.blocks.iter().flat_map(|b| &b.insts) {
            if let Kassan::Const(d, bits) = i {
                consts.insert(*d, *bits);
            }
        }
        for b in &k.f.blocks {
            let (try_inst, trying) = match &b.term {
                Term::Try { inst, .. } => (Some(inst), true),
                _ => (None, false),
            };
            for (n, i) in b.insts.iter().chain(try_inst).enumerate() {
                if let Kassan::Interp { inst, uses, .. } | Kassan::FloatOrInterp { inst, uses, .. } | Kassan::Call { inst, uses, .. } | Kassan::Attr { inst, uses, .. } = i {
                    let (code, pc) = (top, map.inst_pc[*inst as usize]);
                    assert!(pc != NO_PC, "an op of the interpreter's without a pc");
                    let has = |r: u32| fixed.contains(r as usize) || uses.get(&k.f.pool).iter().any(|v| k.reg[v.index()] == r);
                    let mut miss = Vec::new();
                    self.op_regs(code, code.ops[pc as usize].get(), &mut |r| if !has(r) { miss.push(r as usize) });
                    if trying && n == b.insts.len() && let Some(h) = code.handler(pc as usize) {
                        miss.extend(lack(func, h.target, Some(h.exc), &has));
                    }
                    let vals = uses.get(&k.f.pool);
                    let same = |a: &Value, b: &Value| a == b || consts.contains_key(a) && consts.get(a) == consts.get(b);
                    if vals.iter().enumerate().any(|(j, v)| vals[..j].iter().any(|w| k.reg[v.index()] == k.reg[w.index()] && !same(v, w))) {
                        errs.push(format!("the op at pc {pc}: two values for one register"));
                    }
                    if !miss.is_empty() {
                        errs.push(format!("the op at pc {pc}: registers {miss:?} are read and not stored"));
                    }
                }
                let (id, finish) = match i {
                    Kassan::Snapshot { id, .. } => (*id, false),
                    Kassan::Finish { id, .. } => (*id, true),
                    _ => continue,
                };
                let s = &k.snaps[id as usize];
                // (an exit gives nil to the registers of an inlined callee that it does not store)
                // (a `Finish` keeps frame 0 to itself: it goes on in machine code)
                for n in finish as usize..=s.frames.len() {
                    let f = if n == 0 { func } else { s.frames[n - 1].func };
                    let (pc, but) = match s.frames.get(n) {
                        Some(over) => (over.ret_pc, Some(over.dst - if n == 0 { 0 } else { s.frames[n - 1].base })),
                        None => (s.pc, None),
                    };
                    let miss = lack(f, pc, but, &|r| (if n == 0 { fixed.contains(r as usize) } else { nil(f, r) }) || s.entries.iter().any(|e| e.frame as usize == n && e.slot == r));
                    if !miss.is_empty() {
                        errs.push(format!("s{id}, frame {n} (func{f}) at pc {pc}: registers {miss:?} are read and not stored"));
                    }
                }
            }
        }
        errs
    }
}
