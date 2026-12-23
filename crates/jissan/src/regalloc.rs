//! Linear-scan register allocation (docs/jit.md 2.3).
//!
//! Positions: the blocks are laid out in reverse postorder and each block head, instruction and
//! terminator gets a number `p`.  An instruction reads at `2p` and writes at `2p + 1`; the
//! values its side exit stores are read at `2p + 1`, so that they do not share a register with
//! the destination.
//!
//! A value's life is one range from its definition to its last use (to the end of every block
//! it leaves alive).  Every register is caller-saved, so the range is cut at each call the value
//! is live across, and each piece that has a use is a **segment** that gets a register or none.
//! Where a live value has no register it is in memory: its home slot, or a slot of the native
//! frame.  A value that is ever in memory is stored once, where it is defined (it is SSA: the
//! copy stays good), so going from a register to memory costs nothing and the other direction
//! is a load: after the call for a later segment, on an edge otherwise.

use crate::tossan::*;
use crate::live::Liveness;
use std::collections::HashMap;

/// What the allocator knows of the machine.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub int_regs: u8,
    pub float_regs: u8,
    /// The allocatable integer register a call returns in.
    pub ret_reg: u8,
    /// The integer registers a division writes: its quotient, its remainder.  A value live
    /// across one is in neither.
    pub div_regs: [u8; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seg {
    pub start: u32,
    pub end: u32,
    pub reg: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemLoc {
    /// A VM register of the frame (the value's home).
    Slot(u32),
    /// A word of the native frame.
    Stack(u32),
}

pub struct Alloc {
    pub live: Liveness,
    /// By block number: the position of the block head (unreachable blocks: `u32::MAX`).
    pub block_pos: Vec<u32>,
    /// By value: its segments, in order.
    pub segs: Vec<Vec<Seg>>,
    /// By value: where its copy in memory is (`None`: it has none and always has a register).
    pub mem: Vec<Option<MemLoc>>,
    /// By value: the definition is a load of the home slot, so there is nothing to store.
    pub in_sync: Vec<bool>,
    pub stack_slots: u32,
    /// By call position: the values to load into their registers after the call.
    pub reloads: HashMap<u32, Vec<Val>>,
}

impl Alloc {
    pub fn inst_pos(&self, b: Block, i: usize) -> u32 {
        self.block_pos[b.0 as usize] + 1 + i as u32
    }

    /// The register of `v` at the doubled position `at`, if it is in one.
    pub fn reg_at(&self, v: Val, at: u32) -> Option<u8> {
        self.segs[v.0 as usize].iter().find(|s| s.start <= at && at <= s.end).and_then(|s| s.reg)
    }
}

#[derive(Clone, Copy)]
enum Hint {
    Val(Val),
    Reg(u8),
}

pub fn allocate(f: &Func, target: &Target) -> Alloc {
    let live = Liveness::new(f);
    let nv = f.vals.len();
    let mut block_pos = vec![u32::MAX; f.blocks.len()];
    let mut p = 0u32;
    for &b in &live.order {
        block_pos[b.0 as usize] = p;
        p += f.bd(b).insts.len() as u32 + 2;
    }

    const NONE: u32 = u32::MAX;
    let mut def = vec![NONE; nv];
    let mut end = vec![0u32; nv];
    let mut uses: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut crossed: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut hint: Vec<Option<Hint>> = vec![None; nv];
    let mut in_sync = vec![false; nv];
    // by value: the integer registers it may not have
    let mut forbid = vec![0u32; nv];
    let div_mask = 1u32 << target.div_regs[0] | 1 << target.div_regs[1];

    for &b in &live.order {
        let bd = f.bd(b);
        let s = block_pos[b.0 as usize];
        for prm in &bd.params {
            def[prm.0 as usize] = 2 * s + 1;
        }
        for (i, inst) in bd.insts.iter().enumerate() {
            let p = s + 1 + i as u32;
            inst.op.uses(&mut |o| {
                if let Opnd::Val(v) = o {
                    uses[v.0 as usize].push(2 * p)
                }
            });
            if let Some(e) = inst.op.exit() {
                f.exit_uses(e, &mut |v| uses[v.0 as usize].push(2 * p + 1));
            }
            let Some(d) = inst.dst else { continue };
            def[d.0 as usize] = 2 * p + 1;
            hint[d.0 as usize] = match inst.op {
                Op::Bin(BinOp::Div, ..) => Some(Hint::Reg(target.div_regs[0])),
                Op::Bin(BinOp::Rem, ..) => Some(Hint::Reg(target.div_regs[1])),
                Op::Mov(Opnd::Val(a)) | Op::Bin(_, Opnd::Val(a), _) | Op::BinOvf(_, Opnd::Val(a), _, _) => {
                    Some(Hint::Val(a))
                }
                Op::Un(_, Opnd::Val(a)) | Op::FBin(_, a, _) => Some(Hint::Val(a)),
                Op::CallRt { .. } | Op::CallJit { .. } | Op::CallJitMem { .. } => Some(Hint::Reg(target.ret_reg)),
                _ => None,
            };
            in_sync[d.0 as usize] = matches!(inst.op, Op::LoadSlot(h) if f.info(d).home == Some(h));
        }
        let t = s + 1 + bd.insts.len() as u32;
        let term = bd.term.as_ref().expect("verified");
        term.uses(&mut |o| {
            if let Opnd::Val(v) = o {
                uses[v.0 as usize].push(2 * t)
            }
        });
        if let Some(e) = term.exit() {
            f.exit_uses(e, &mut |v| uses[v.0 as usize].push(2 * t));
        }
        for w in live.live_out[b.0 as usize].iter() {
            end[w as usize] = end[w as usize].max(2 * t);
        }
        live.walk(f, b, &mut |i, after| {
            if bd.insts[i].op.is_call() {
                for w in after.iter() {
                    crossed[w as usize].push(s + 1 + i as u32);
                }
            } else if let Op::Bin(BinOp::Div | BinOp::Rem, ..) = bd.insts[i].op {
                for w in after.iter() {
                    forbid[w as usize] |= div_mask;
                }
            }
        });
    }
    // a parameter and the values passed for it would like one register
    for &b in &live.order {
        for e in f.bd(b).term.as_ref().expect("verified").edges() {
            for (prm, a) in f.bd(e.to).params.iter().zip(&e.args) {
                if let Opnd::Val(a) = *a {
                    hint[prm.0 as usize].get_or_insert(Hint::Val(a));
                    hint[a.0 as usize].get_or_insert(Hint::Val(*prm));
                }
            }
        }
    }

    // segments
    let mut segs: Vec<Vec<Seg>> = vec![Vec::new(); nv];
    let mut work: Vec<(u32, u32, usize)> = Vec::new(); // (start, value, segment)
    for v in 0..nv {
        if def[v] == NONE {
            continue;
        }
        let last = uses[v].iter().copied().max().unwrap_or(0).max(end[v]).max(def[v]);
        crossed[v].sort_unstable();
        let mut start = def[v];
        let cuts = crossed[v].iter().map(|c| (2 * c, 2 * c + 1)).chain([(last, NONE)]);
        for (stop, next) in cuts {
            let first = start == def[v];
            if first || uses[v].iter().any(|&u| start <= u && u <= stop) {
                work.push((start, v as u32, segs[v].len()));
                segs[v].push(Seg { start, end: stop, reg: None });
            }
            start = next;
        }
    }
    work.sort_unstable();

    // the scan
    let class_of = |v: u32| f.vals[v as usize].class;
    let mut free = [vec![true; target.int_regs as usize], vec![true; target.float_regs as usize]];
    let mut active: [Vec<(u32, usize)>; 2] = [Vec::new(), Vec::new()];
    for &(start, v, k) in &work {
        let c = (class_of(v) == Class::F64) as usize;
        active[c].retain(|&(w, wk)| {
            let s = segs[w as usize][wk];
            if s.end < start {
                free[c][s.reg.expect("active") as usize] = true;
                false
            } else {
                true
            }
        });
        let wanted = match hint[v as usize] {
            // after a call: the register it had, so that a path without the call agrees
            _ if k > 0 => segs[v as usize][..k].iter().rev().find_map(|s| s.reg),
            Some(Hint::Reg(r)) => Some(r),
            Some(Hint::Val(u)) => segs[u.0 as usize].iter().rev().find(|s| s.start <= start).and_then(|s| s.reg),
            None => None,
        };
        let ok = |r: u8| c == 1 || forbid[v as usize] & 1 << r == 0;
        let reg = match wanted.filter(|&r| free[c][r as usize] && ok(r)) {
            Some(r) => Some(r),
            None => (0..free[c].len() as u8).find(|&r| free[c][r as usize] && ok(r)),
        };
        let reg = match reg {
            Some(r) => Some(r),
            None => {
                // no register is free: the segment that ends last does without
                let last = active[c]
                    .iter()
                    .enumerate()
                    .filter(|&(_, &(w, wk))| ok(segs[w as usize][wk].reg.expect("active")))
                    .max_by_key(|&(_, &(w, wk))| segs[w as usize][wk].end)
                    .map(|(i, &(w, wk))| (i, w, wk));
                match last {
                    Some((i, w, wk)) if segs[w as usize][wk].end > segs[v as usize][k].end => {
                        active[c].swap_remove(i);
                        segs[w as usize][wk].reg.take()
                    }
                    _ => None,
                }
            }
        };
        if let Some(r) = reg {
            free[c][r as usize] = false;
            segs[v as usize][k].reg = Some(r);
            active[c].push((v, k));
        }
    }

    // memory
    let mut mem = vec![None; nv];
    let mut stack_slots = 0;
    let mut reloads: HashMap<u32, Vec<Val>> = HashMap::new();
    for v in 0..nv {
        if def[v] == NONE {
            continue;
        }
        // (a value loaded from its own home has its copy there for nothing)
        if in_sync[v] || !crossed[v].is_empty() || segs[v].iter().any(|s| s.reg.is_none()) {
            mem[v] = Some(match f.vals[v].home {
                Some(h) => MemLoc::Slot(h),
                None => {
                    stack_slots += 1;
                    MemLoc::Stack(stack_slots - 1)
                }
            });
        }
        for s in segs[v].iter().skip(1).filter(|s| s.reg.is_some()) {
            reloads.entry(s.start / 2).or_default().push(Val(v as u32));
        }
    }
    Alloc { live, block_pos, segs, mem, in_sync, stack_slots, reloads }
}
