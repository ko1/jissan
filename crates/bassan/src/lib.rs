//! BASSAN: Block-Argument Static Single Assignment Notation.
//!
//! A function is a list of basic blocks.  A block has parameters (the SSA phi functions),
//! instructions and one terminator.  Block 0 is the entry; its parameters are the function's
//! arguments.  The instruction set is supplied by the language as a type implementing [`Inst`];
//! control flow ([`Term`]) belongs to the framework.  It is Ruby's: `branch` tests Ruby's truth,
//! `branch_nil` tests for `nil` (user 2026-11-28).
//!
//! Exceptions are edges.  An instruction that may raise inside a protected region ends its block
//! as [`Term::Try`]: control continues at `to[0]`, or at the handler `to[1]` if it raises.  A
//! handler block's first parameter is the exception; the handler edges pass the rest.  The value
//! a `Try` instruction defines exists only in `to[0]`, which has no other predecessor.

#![forbid(unsafe_code)]

use std::fmt;

mod bitset;
pub mod builder;
pub mod cfg;
pub mod liveness;
mod print;
pub mod verify;

pub use bitset::BitSet;
pub use builder::{Builder, Var};
pub use cfg::Cfg;
pub use liveness::Liveness;
pub use verify::verify;

/// An SSA value.  Ids are dense per function: `0..Func::num_values`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Value(pub u32);

/// A basic block of a function.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Block(pub u32);

impl Value {
    #[inline]
    pub fn index(self) -> usize { self.0 as usize }
}
impl Block {
    #[inline]
    pub fn index(self) -> usize { self.0 as usize }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "v{}", self.0) }
}
impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "v{}", self.0) }
}
impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "b{}", self.0) }
}
impl fmt::Debug for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "b{}", self.0) }
}

/// A variable-length operand list: a range of [`Func::pool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ArgList {
    pub start: u32,
    pub len: u32,
}

impl ArgList {
    #[inline]
    pub fn get(self, pool: &[Value]) -> &[Value] {
        &pool[self.start as usize..(self.start + self.len) as usize]
    }
}

/// What the framework needs to know about a language's (non-terminator) instruction.
///
/// Fixed operands are stored in the instruction; a variable-length list (call arguments) is an
/// [`ArgList`].  An instruction defines at most one value.
pub trait Inst: Clone {
    fn def(&self) -> Option<Value>;
    fn def_mut(&mut self) -> Option<&mut Value>;
    /// The operands stored in the instruction itself (not the list).
    fn operands(&self, f: &mut dyn FnMut(Value));
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value));
    fn arg_list(&self) -> Option<ArgList> { None }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> { None }
    /// May it raise an exception?  Such an instruction needs a `Term::Try` to be rescued.
    fn can_raise(&self) -> bool;
    /// One line of disassembly, without indentation or newline.
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

/// A control-flow edge: the target and the values for its block parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub block: Block,
    pub args: ArgList,
}

#[derive(Clone, Debug)]
pub enum Term<I> {
    Jump(Edge),
    /// `to[0]` if `cond` is true in the language's sense, else `to[1]`.
    Branch { cond: Value, to: [Edge; 2] },
    /// `to[0]` if `cond` is `nil`, else `to[1]` (YARV's `branchnil`, without a method call).
    BranchNil { cond: Value, to: [Edge; 2] },
    Return(Value),
    /// Runs `inst`: on to `to[0]`, or to the handler `to[1]` if it raises.
    Try { inst: I, to: [Edge; 2] },
    /// Control never gets here (after an instruction that does not return).
    Unreachable,
}

impl<I> Term<I> {
    pub fn edges(&self) -> &[Edge] {
        match self {
            Term::Jump(e) => std::slice::from_ref(e),
            Term::Branch { to, .. } | Term::BranchNil { to, .. } | Term::Try { to, .. } => to,
            Term::Return(_) | Term::Unreachable => &[],
        }
    }
    /// The handler edge of a `Try`.
    pub fn handler(&self) -> Option<&Edge> {
        match self {
            Term::Try { to, .. } => Some(&to[1]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockData<I> {
    pub params: Vec<Value>,
    pub insts: Vec<I>,
    pub term: Term<I>,
    /// The source line of each instruction, then of the terminator; empty if not known.
    pub lines: Vec<u32>,
}

/// The variable `var` has `value` from before instruction `at` of the block on (`at == insts.len()`: its terminator).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assign {
    pub block: Block,
    pub at: u32,
    pub var: u32,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub struct Func<I> {
    pub name: String,
    pub blocks: Vec<BlockData<I>>,
    pub pool: Vec<Value>,
    pub num_values: u32,
    /// What the variables of the program are assigned, and what they are where a block with a parameter for them is
    /// entered (`Builder::name_var`), in the order of the blocks and of what each does.
    pub assigns: Vec<Assign>,
    /// Values that are written although nothing reads them: a variable of the program has them and nothing else does, or
    /// (a literal) it had something else before (`x = nil`).
    pub clears: Vec<Value>,
}

impl<I: Inst> Func<I> {
    /// Every value `inst` reads: its operands, then its list.
    pub fn inst_uses(&self, inst: &I, f: &mut dyn FnMut(Value)) {
        inst.operands(f);
        if let Some(l) = inst.arg_list() {
            l.get(&self.pool).iter().for_each(|&v| f(v));
        }
    }
    /// Every value `term` reads: its operand or its instruction's, then the edge arguments.
    pub fn term_uses(&self, term: &Term<I>, f: &mut dyn FnMut(Value)) {
        match term {
            Term::Branch { cond: v, .. } | Term::BranchNil { cond: v, .. } | Term::Return(v) => f(*v),
            Term::Try { inst, .. } => self.inst_uses(inst, f),
            Term::Jump(_) | Term::Unreachable => {}
        }
        for e in term.edges() {
            e.args.get(&self.pool).iter().for_each(|&v| f(v));
        }
    }
    /// The value a `Try` terminator defines (in its `to[0]`).
    pub fn term_def(term: &Term<I>) -> Option<Value> {
        match term {
            Term::Try { inst, .. } => inst.def(),
            _ => None,
        }
    }
    /// Is `b` a handler block (the target of a `Try`'s handler edge)?
    pub fn handler_blocks(&self) -> Vec<bool> {
        let mut h = vec![false; self.blocks.len()];
        for b in &self.blocks {
            if let Some(e) = b.term.handler() {
                h[e.block.index()] = true;
            }
        }
        h
    }
}

#[cfg(test)]
mod tests;
