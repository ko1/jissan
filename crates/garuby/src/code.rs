//! The executable form of a function: BASSAN laid out as one sequence of `Op`s.
//!
//! BASSAN stays the program's representation; this is derived from it once, for the interpreter.
//! * A register is an SSA value id (plus one scratch register, `nregs - 1`).
//! * Blocks follow each other in their order; edges become jumps (none to the next block).
//! * Block arguments become `move`s before the jump.  The copy is parallel, so the moves are
//!   ordered, and a cycle goes through the scratch register.  An edge of a `branch` or to a
//!   handler that passes arguments gets a stub: its moves and a jump, after the last block.
//! * A `Try` is its instruction and an entry of `handlers`: nothing is executed for it unless
//!   the instruction raises.

use crate::insn::{FuncId, Insn, Sym};
use crate::value::Value as V;
use bassan::{ArgList, Edge, Func, Term};
use std::fmt;

/// Operands are registers unless said otherwise; the first is the destination.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Lit(u32, V),
    Plus(u32, u32, u32),
    Minus(u32, u32, u32),
    Mult(u32, u32, u32),
    Lt(u32, u32, u32),
    Le(u32, u32, u32),
    Gt(u32, u32, u32),
    Ge(u32, u32, u32),
    Eq(u32, u32, u32),
    /// (destination, receiver, index into `Program::sites`)
    Send(u32, u32, u32),
    DefineMethod(Sym, FuncId),
    GetConstant(u32, Sym),
    Raise(u32),
    Move(u32, u32),
    /// The operand is a pc.
    Jump(u32),
    /// (condition, pc if true, pc if false)
    Branch(u32, u32, u32),
    Return(u32),
}

/// What a `send` needs besides its registers.  The arguments are a list in the function's pool.
#[derive(Clone, Copy, Debug)]
pub struct SendSite {
    pub mid: Sym,
    pub args: ArgList,
    pub vcall: bool,
}

/// If the op at `pc` raises, the exception goes to register `exc` and control to `target`.
#[derive(Clone, Copy, Debug)]
pub struct Handler {
    pub pc: u32,
    pub target: u32,
    pub exc: u32,
}

#[derive(Debug)]
pub struct Code {
    pub name: String,
    pub ops: Vec<Op>,
    /// Sorted by `pc`.
    pub handlers: Vec<Handler>,
    pub nregs: u32,
    /// Without `self`.
    pub nparams: u32,
}

impl Code {
    pub fn handler(&self, pc: usize) -> Option<&Handler> {
        self.handlers.binary_search_by_key(&(pc as u32), |h| h.pc).ok().map(|i| &self.handlers[i])
    }
}

/// A place that holds a pc to fill in once the layout is known.
enum Slot {
    Jump(usize),
    BranchTrue(usize),
    BranchFalse(usize),
    Handler(usize),
}

struct Lower<'a> {
    f: &'a Func<Insn>,
    ops: Vec<Op>,
    handlers: Vec<Handler>,
    /// (slot, the block whose pc goes there)
    fixes: Vec<(Slot, usize)>,
    /// Stubs to emit after the blocks: (slot that jumps to the stub, the edge, its `fixed`).
    stubs: Vec<(Slot, &'a Edge, usize)>,
}

/// `sites[i]` is filled for every send of `f` (`i` is the instruction's `cache`).
pub fn lower(f: &Func<Insn>, sites: &mut [Option<SendSite>]) -> Code {
    let mut l = Lower { f, ops: Vec::new(), handlers: Vec::new(), fixes: Vec::new(), stubs: Vec::new() };
    let mut block_pc = Vec::with_capacity(f.blocks.len());
    for (bi, b) in f.blocks.iter().enumerate() {
        block_pc.push(l.ops.len() as u32);
        for inst in &b.insts {
            l.ops.push(op_of(inst, sites));
        }
        match &b.term {
            Term::Return(v) => l.ops.push(Op::Return(v.0)),
            Term::Jump(e) => {
                l.moves(e, 0);
                l.jump(e.block.index(), bi);
            }
            Term::Branch { cond, to } => {
                let at = l.ops.len();
                l.ops.push(Op::Branch(cond.0, 0, 0));
                l.edge(Slot::BranchTrue(at), &to[0], 0);
                l.edge(Slot::BranchFalse(at), &to[1], 0);
            }
            Term::Try { inst, to } => {
                let pc = l.ops.len() as u32;
                l.ops.push(op_of(inst, sites));
                let exc = f.blocks[to[1].block.index()].params[0].0;
                l.handlers.push(Handler { pc, target: 0, exc });
                l.edge(Slot::Handler(l.handlers.len() - 1), &to[1], 1);
                assert!(to[0].args.len == 0, "the normal edge of a try passes arguments");
                l.jump(to[0].block.index(), bi);
            }
        }
    }
    for (slot, e, fixed) in std::mem::take(&mut l.stubs) {
        let pc = l.ops.len() as u32;
        l.set(slot, pc);
        l.moves(e, fixed);
        l.jump(e.block.index(), usize::MAX);
    }
    for (slot, block) in std::mem::take(&mut l.fixes) {
        l.set(slot, block_pc[block]);
    }
    Code { name: f.name.clone(), ops: l.ops, handlers: l.handlers, nregs: f.num_values + 1, nparams: f.blocks[0].params.len() as u32 - 1 }
}

impl<'a> Lower<'a> {
    fn set(&mut self, slot: Slot, pc: u32) {
        match slot {
            Slot::Jump(i) => self.ops[i] = Op::Jump(pc),
            Slot::BranchTrue(i) => {
                let Op::Branch(c, _, f) = self.ops[i] else { unreachable!() };
                self.ops[i] = Op::Branch(c, pc, f);
            }
            Slot::BranchFalse(i) => {
                let Op::Branch(c, t, _) = self.ops[i] else { unreachable!() };
                self.ops[i] = Op::Branch(c, t, pc);
            }
            Slot::Handler(i) => self.handlers[i].target = pc,
        }
    }

    /// A jump to `block`, unless it is the block after `from`.
    fn jump(&mut self, block: usize, from: usize) {
        if block != from.wrapping_add(1) {
            self.fixes.push((Slot::Jump(self.ops.len()), block));
            self.ops.push(Op::Jump(0));
        }
    }

    /// Makes `slot` lead to the target of `e`: directly, or through a stub if `e` passes arguments.
    fn edge(&mut self, slot: Slot, e: &'a Edge, fixed: usize) {
        if e.args.len == 0 {
            self.fixes.push((slot, e.block.index()));
        } else {
            self.stubs.push((slot, e, fixed));
        }
    }

    /// The parallel copy of `e`'s arguments into its target's parameters (after the first `fixed`).
    fn moves(&mut self, e: &Edge, fixed: usize) {
        let params = &self.f.blocks[e.block.index()].params[fixed..];
        let args = e.args.get(&self.f.pool);
        let scratch = self.f.num_values;
        let mut pending: Vec<(u32, u32)> = params.iter().zip(args).map(|(p, a)| (p.0, a.0)).filter(|(d, s)| d != s).collect();
        while !pending.is_empty() {
            // A move whose destination no other pending move reads can go first.
            if let Some(i) = (0..pending.len()).find(|&i| pending.iter().all(|&(_, s)| s != pending[i].0)) {
                let (d, s) = pending.remove(i);
                self.ops.push(Op::Move(d, s));
            } else {
                // Only cycles are left: save one destination and read the copy instead.
                let d = pending[0].0;
                self.ops.push(Op::Move(scratch, d));
                for m in &mut pending {
                    if m.1 == d {
                        m.1 = scratch;
                    }
                }
            }
        }
    }
}

fn op_of(inst: &Insn, sites: &mut [Option<SendSite>]) -> Op {
    match *inst {
        Insn::Lit(d, v) => Op::Lit(d.0, v),
        Insn::Plus(d, a, b) => Op::Plus(d.0, a.0, b.0),
        Insn::Minus(d, a, b) => Op::Minus(d.0, a.0, b.0),
        Insn::Mult(d, a, b) => Op::Mult(d.0, a.0, b.0),
        Insn::Lt(d, a, b) => Op::Lt(d.0, a.0, b.0),
        Insn::Le(d, a, b) => Op::Le(d.0, a.0, b.0),
        Insn::Gt(d, a, b) => Op::Gt(d.0, a.0, b.0),
        Insn::Ge(d, a, b) => Op::Ge(d.0, a.0, b.0),
        Insn::Eq(d, a, b) => Op::Eq(d.0, a.0, b.0),
        Insn::Send { dst, recv, mid, args, cache, vcall } => {
            sites[cache as usize] = Some(SendSite { mid, args, vcall });
            Op::Send(dst.0, recv.0, cache)
        }
        Insn::DefineMethod { mid, func } => Op::DefineMethod(mid, func),
        Insn::GetConstant(d, name) => Op::GetConstant(d.0, name),
        Insn::Raise(v) => Op::Raise(v.0),
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "code {} ({} registers)", self.name, self.nregs)?;
        for (pc, op) in self.ops.iter().enumerate() {
            write!(f, "{pc:5}: ")?;
            match *op {
                Op::Lit(d, v) => write!(f, "v{d} = lit {}", v.literal_inspect())?,
                Op::Plus(d, a, b) => write!(f, "v{d} = plus v{a}, v{b}")?,
                Op::Minus(d, a, b) => write!(f, "v{d} = minus v{a}, v{b}")?,
                Op::Mult(d, a, b) => write!(f, "v{d} = mult v{a}, v{b}")?,
                Op::Lt(d, a, b) => write!(f, "v{d} = lt v{a}, v{b}")?,
                Op::Le(d, a, b) => write!(f, "v{d} = le v{a}, v{b}")?,
                Op::Gt(d, a, b) => write!(f, "v{d} = gt v{a}, v{b}")?,
                Op::Ge(d, a, b) => write!(f, "v{d} = ge v{a}, v{b}")?,
                Op::Eq(d, a, b) => write!(f, "v{d} = eq v{a}, v{b}")?,
                Op::Send(d, r, site) => write!(f, "v{d} = send v{r}, site{site}")?,
                Op::DefineMethod(mid, func) => write!(f, "define_method :{}, func{}", mid.name(), func.0)?,
                Op::GetConstant(d, name) => write!(f, "v{d} = get_constant :{}", name.name())?,
                Op::Raise(v) => write!(f, "raise v{v}")?,
                Op::Move(d, s) => write!(f, "v{d} = move v{s}")?,
                Op::Jump(t) => write!(f, "jump {t}")?,
                Op::Branch(c, t, e) => write!(f, "branch v{c}, {t}, {e}")?,
                Op::Return(v) => write!(f, "return v{v}")?,
            }
            if let Some(h) = self.handler(pc) {
                write!(f, "    ; rescue {} (v{})", h.target, h.exc)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_is_two_words() {
        assert_eq!(std::mem::size_of::<Op>(), 16);
    }
}
