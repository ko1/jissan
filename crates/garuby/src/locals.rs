//! `GARUBY_CHECK_LOCALS=1`: does each variable keep its object?  (docs/design.md 6.6, 6)
//!
//! A table by frame, apart from the registers: `Op::Shadow` writes into it what a variable is assigned, where
//! `Func::assigns` says so.  Before each collection every object in it has to be in a register of its frame, or the
//! variable has lost it: a panic.  Nothing of the analysis (held.rs) is used, so an error in it does not hide here; and
//! the table is no root.  A value that gets its variable only later (`x = begin; f; ensure; g; end`) has a place in the
//! table from where it is made: lost by a collection, it is a panic when the variable gets it.  Without `--jit`: machine code does not write into the table.

use crate::insn::Insn;
use crate::value::Value;
use crate::vm::Vm;
use bassan::{Func, Inst, Term};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const NAME: &str = "GARUBY_CHECK_LOCALS";

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os(NAME).is_some_and(|v| v == "1"))
}

/// What to write in a function.
pub struct Plan {
    pub vars: u32,
    /// The first place that is a value's, not a variable's.
    pub first: u32,
    /// Before instruction `.1` of block `.0`: (variable, value; None: a literal, which is no object to keep).
    pub at: HashMap<(usize, usize), Vec<(u32, Option<bassan::Value>)>>,
}

pub fn plan(f: &Func<Insn>, live: &[bool]) -> Option<Plan> {
    if !on() || f.assigns.is_empty() {
        return None;
    }
    let mut lit = vec![false; f.num_values as usize];
    f.blocks.iter().flat_map(|b| &b.insts).for_each(|i| if let Insn::Lit(d, _) = i { lit[d.index()] = true });
    let mut p = Plan { vars: 0, first: 0, at: HashMap::new() };
    let mut late: Vec<(usize, usize, bassan::Value)> = Vec::new();
    let mut edges = Vec::new();
    for a in &f.assigns {
        let v = a.value.index();
        p.vars = p.vars.max(a.var + 1);
        // A parameter that is not written: the variable has what each way brings.  (Whether it still needs a register is
        // what the analysis decided, so that is not relied on.)
        let to = &f.blocks[a.block.index()].params;
        if a.at == 0 && !live[v] && let Some(i) = to.iter().position(|p| *p == a.value) {
            let mut known = true;
            for (bi, b) in f.blocks.iter().enumerate() {
                for e in b.term.edges().iter().filter(|e| e.block == a.block) {
                    match &b.term {
                        Term::Jump(_) => {
                            let x = e.args.get(&f.pool)[i + e.args.len as usize - to.len()];
                            edges.push(((bi, b.insts.len()), (a.var, (!lit[x.index()]).then_some(x))));
                        }
                        // (which way it goes is not known before)
                        _ => known = false,
                    }
                }
            }
            if !known {
                p.at.entry((a.block.index(), 0)).or_default().push((a.var, None));
            }
            continue;
        }
        if !lit[v] {
            late.push((a.block.index(), a.at as usize, a.value));
        }
        p.at.entry((a.block.index(), a.at as usize)).or_default().push((a.var, (!lit[v]).then_some(a.value)));
    }
    // Where each of the values is made: right after it.
    p.first = p.vars;
    let mut made: HashMap<bassan::Value, (usize, usize)> = HashMap::new();
    for (bi, b) in f.blocks.iter().enumerate() {
        b.params.iter().for_each(|&v| _ = made.insert(v, (bi, 0)));
        b.insts.iter().enumerate().filter_map(|(i, x)| x.def().map(|d| (d, i + 1))).for_each(|(d, i)| _ = made.insert(d, (bi, i)));
        if let Term::Try { inst, to } = &b.term {
            inst.def().inspect(|&d| _ = made.insert(d, (to[0].block.index(), 0)));
        }
    }
    let mut place: HashMap<bassan::Value, u32> = HashMap::new();
    for (bi, k, v) in late {
        let Some(&at) = made.get(&v).filter(|&&at| at != (bi, k)) else { continue };
        let n = *place.entry(v).or_insert_with(|| {
            p.vars += 1;
            p.at.entry(at).or_default().push((p.vars - 1, Some(v)));
            p.vars - 1
        });
        // (looked at first)
        p.at.get_mut(&(bi, k)).expect("the assignment").insert(0, (ASK | n, None));
    }
    edges.into_iter().for_each(|(at, x)| p.at.entry(at).or_default().push(x));
    Some(p)
}

/// `Op::Shadow` with this bit: is what the place had still there?
pub const ASK: u32 = 1 << 31;
/// `Op::Shadow`: the first place of a value.
pub const FIRST: u32 = u32::MAX - 1;

/// The table of a frame.
pub struct Shadow {
    func: u32,
    base: u32,
    first: usize,
    vars: Vec<Value>,
}

/// Where a variable's object was found: (fiber, or None for the running context, frame, variable, register).
pub type Place = (Option<usize>, usize, usize, usize);

impl Vm<'_> {
    /// `Op::Shadow`.
    #[cold]
    pub(crate) fn shadow(&mut self, var: u32, reg: u32) {
        let (i, func, base) = self.frame_now();
        let t = &mut self.ec.shadows;
        if var == u32::MAX {
            t.truncate(i);
            t.resize_with(i, || Shadow { func: u32::MAX, base: 0, first: 0, vars: Vec::new() });
            t.push(Shadow { func, base, first: usize::MAX, vars: vec![Value::NIL; reg as usize] });
            return;
        }
        if var == FIRST {
            t[i].first = reg as usize;
            return;
        }
        if var & ASK != 0 {
            let lost = t.get(i).filter(|s| (s.func, s.base) == (func, base)).is_some_and(|s| s.vars[(var & !ASK) as usize] == Value::UNDEF);
            assert!(!lost, "{NAME}: a variable of {} gets a value that has lost its object: it was in no register at a collection", self.func_name(func));
            return;
        }
        let v = if reg == u32::MAX { Value::NIL } else { self.ec.regs[(base + reg) as usize] };
        // (that is a parameter that was not given)
        let v = if v == Value::UNDEF { Value::NIL } else { v };
        if let Some(s) = self.ec.shadows.get_mut(i).filter(|s| (s.func, s.base) == (func, base)) {
            s.vars[var as usize] = v;
        }
    }

    /// Before a collection.
    pub(crate) fn check_locals(&mut self) -> Vec<Place> {
        let mut found = Vec::new();
        let mut lost: Vec<(Option<usize>, usize, usize)> = Vec::new();
        let ctxs = std::iter::once((None, &self.ec)).chain(self.fibers.numbered().map(|(i, c)| (Some(i), c)));
        for (fiber, ec) in ctxs {
            for (i, s) in ec.shadows.iter().enumerate() {
                let Some((func, base, size)) = self.frame_of(ec, i).filter(|f| (f.0, f.1) == (s.func, s.base)) else { continue };
                let regs = &ec.regs[base as usize..(base as usize + size).min(ec.regs.len())];
                for (var, v) in s.vars.iter().enumerate().filter(|(_, v)| v.is_object()) {
                    match regs.iter().position(|r| r == v) {
                        Some(r) => found.push((fiber, i, var, base as usize + r)),
                        None if var >= s.first => lost.push((fiber, i, var)),
                        None => panic!("{NAME}: variable {var} of {} has lost its object {:#x}: no register of the frame has it", self.func_name(func), v.raw()),
                    }
                }
            }
        }
        for (fiber, i, var) in lost {
            let ec = match fiber {
                None => &mut self.ec,
                Some(n) => self.fibers.numbered_mut(n).expect("it was there above"),
            };
            ec.shadows[i].vars[var] = Value::UNDEF;
        }
        found
    }

    /// After it: the objects have moved.
    pub(crate) fn settle_locals(&mut self, places: Vec<Place>) {
        for (fiber, i, var, reg) in places {
            let ec = match fiber {
                None => &mut self.ec,
                Some(n) => match self.fibers.numbered_mut(n) {
                    Some(ec) => ec,
                    None => continue,
                },
            };
            let v = ec.regs[reg];
            ec.shadows[i].vars[var] = v;
        }
        // (a frame that is gone keeps nothing)
        let n = self.ec.shadows.len().min(self.frames_len());
        self.ec.shadows.truncate(n);
    }
}
