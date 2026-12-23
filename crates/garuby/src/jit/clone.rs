//! Which sends are inlined, and the frames that leaving a clone makes (docs/jit-inline.md).
//!
//! A submodule of `vm`, as `jit/rt.rs`.

use super::jit_rt::Retired;
use super::*;
use crate::jit::build::{self, Sites};
use crate::jit::inline::{self, COUNTERS, MAX_ADDED, MAX_CALLEE, MAX_DEPTH, MIN_RUNS};
use crate::jit::kassan::{AttrSite, BlockUse, Callee, FrameKind, Kassan, Kfunc, Literal, RecvGuard, SnapFrame};
use crate::jit::{EXC, MAX_BODIES, SAW_OTHER};
use std::collections::HashMap;
use std::rc::Rc;

/// The frames that an exit in a clone pushes, outermost first, each with the registers (a bit
/// each) that the exit does not store: they get nil.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct Chain(pub Vec<(SnapFrame, u16)>);

/// A `Finish` of a body: its chain, the pc the innermost frame goes on at, its counter.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FinishInfo {
    pub chain: u32,
    pub pc: u32,
    pub entry: u32,
    pub counter: u32,
    /// How often it ran.
    pub count: u32,
}

/// The clones made for one body: by function, receiver's class and the block given
/// (`NO_FUNC`: none).
type Made = HashMap<(u32, u32, u32), std::result::Result<Rc<Kfunc>, &'static str>>;

/// The class of a block's `self`, which nothing is known of.
const NO_SELF: u32 = u32::MAX;

struct Inliner {
    made: Made,
    /// The functions around: a clone of one would be recursion.
    path: Vec<u32>,
    left: usize,
    /// `self` of the innermost of them is the running frame's.
    this: bool,
    /// The same of the function that calls it, whose `self` a block literal sees.
    outer_this: bool,
    /// `self` of the innermost of them may be a Float.
    float: bool,
    /// The calls of the function compiled that are to be inlined.
    chosen: Vec<u32>,
}

impl Vm<'_> {
    /// Splices the callees of `k`, the KASSAN of `func`, that are worth it.
    pub(crate) fn jit_inline(&mut self, k: &mut Kfunc, func: u32) {
        let mut s = Inliner { made: HashMap::new(), path: vec![func], left: MAX_ADDED, this: true, outer_this: false, float: false, chosen: Vec::new() };
        // A clone saves about the same whatever its size: the small ones first.
        let mut sizes: Vec<(usize, u32)> = Vec::new();
        for i in k.f.blocks.iter().flat_map(|b| &b.insts) {
            if let Kassan::Call { call, .. } = i {
                let c = k.calls[*call as usize];
                match self.jit_clone(&c, &mut s) {
                    Ok(ck) => sizes.push((self.jit_clone_size(&c, &ck), *call)),
                    Err(why) => *self.jit.not_inlined.entry((why, c.func)).or_default() += 1,
                }
            }
        }
        sizes.sort_unstable();
        for (size, call) in sizes {
            if size <= s.left {
                s.left -= size;
                s.chosen.push(call);
            } else {
                *self.jit.not_inlined.entry(("the body's limit", k.calls[call as usize].func)).or_default() += 1;
            }
        }
        if !s.chosen.is_empty() {
            let _ = self.jit_inline_in(k, &mut s, true);
        }
        inline::drop_block_calls(k);
    }

    /// Err (in a clone): a call is left, and why.
    fn jit_inline_in(&mut self, k: &mut Kfunc, s: &mut Inliner, root: bool) -> std::result::Result<(), &'static str> {
        let mut bi = 0;
        while bi < k.f.blocks.len() {
            let mut from = 0;
            while let Some(at) = k.f.blocks[bi].insts[from..].iter().position(|i| matches!(i, Kassan::Call { .. })).map(|i| i + from) {
                let Kassan::Call { call, .. } = k.f.blocks[bi].insts[at] else { unreachable!("a call") };
                let c = k.calls[call as usize];
                if root && !s.chosen.contains(&call) {
                    from = at + 1;
                    continue;
                }
                let r = self.jit_clone(&c, s).and_then(|ck| {
                    let counter = if root { Some(self.jit_counter(c.func).ok_or("no counter")?) } else { None };
                    inline::splice(k, bi, at, &c, &ck, counter)
                });
                match r {
                    Ok(()) => {
                        if root {
                            self.jit.inlined.0 += 1;
                        }
                        self.jit.inlined_sites.insert(c.site);
                    }
                    Err(why) if root => {
                        *self.jit.not_inlined.entry((why, c.func)).or_default() += 1;
                        from = at + 1;
                    }
                    Err(why) => return Err(why),
                }
            }
            bi += 1;
        }
        Ok(())
    }

    /// The BASSAN instructions of the callee `c` and of the clones in its clone `ck`.
    fn jit_clone_size(&self, c: &Callee, ck: &Kfunc) -> usize {
        std::iter::once(c.func).chain(ck.clones.iter().map(|x| x.1)).map(|f| self.jit_input(FuncId(f)).map_or(0, |(_, m)| m.inst_pc.len())).sum()
    }

    /// The counter of the clones of `func` (`Jit::clone_runs`).
    fn jit_counter(&mut self, func: u32) -> Option<u32> {
        let n = self.jit.clone_counter.len() as u32;
        let c = *self.jit.clone_counter.entry(func).or_insert(n);
        if c as usize >= COUNTERS {
            return None;
        }
        if self.jit.clone_finished.len() <= c as usize {
            self.jit.clone_finished.resize(c as usize + 1, 0);
        }
        Some(c)
    }

    /// The clone of the callee `c`, with its own callees spliced.  Err: why there is none.
    fn jit_clone(&mut self, c: &Callee, s: &mut Inliner) -> std::result::Result<Rc<Kfunc>, &'static str> {
        if c.alloc.is_some() {
            return Err("Class#new");
        }
        if s.path.contains(&c.func) {
            return Err("recursion");
        }
        if s.path.len() > MAX_DEPTH {
            return Err("too deep");
        }
        if self.jit.no_clone.contains(&c.func) {
            return Err("its clones left too often");
        }
        if self.jit.profile.get(c.site as usize).is_some_and(|p| p & SAW_OTHER != 0) {
            return Err("the send left too often");
        }
        if self.jit.recv.get(c.site as usize).is_some_and(|r| r.n > 1 || r.more) {
            return Err("receivers of several classes");
        }
        let given = match c.block {
            BlockUse::Given(b) => b.func,
            _ => NO_FUNC.0,
        };
        if let Some(r) = s.made.get(&(c.func, c.class, given)) {
            let r = r.clone();
            // (made under other callers)
            if r.as_ref().is_ok_and(|k| k.clones.iter().any(|x| s.path.contains(&x.1)) || s.path.len() + k.depth as usize > MAX_DEPTH) {
                return Err("recursion");
            }
            return r;
        }
        let r = self.jit_clone_new(c, s).map(Rc::new);
        if !matches!(r, Err("recursion" | "too deep")) {
            s.made.insert((c.func, c.class, given), r.clone());
        }
        r
    }

    fn jit_clone_new(&mut self, c: &Callee, s: &mut Inliner) -> std::result::Result<Kfunc, &'static str> {
        let code = self.codes[c.func as usize];
        let Some((f, map)) = self.jit_input(FuncId(c.func)) else { return Err("no BASSAN") };
        if map.inst_pc.len() > MAX_CALLEE {
            return Err("its size");
        }
        let takes = match c.block {
            BlockUse::Yield(b) => b.lo as usize,
            _ => code.nparams as usize,
        };
        if !code.simple || f.blocks[0].params.len() != takes + 1 || code.frame as usize > SMALL_FRAME {
            return Err("parameters");
        }
        if !code.handlers.is_empty() || f.blocks.iter().any(|b| matches!(b.term, bassan::Term::Try { .. })) {
            return Err("a handler");
        }
        // (a loop costs far more than its call, unless the block is called in it)
        if !map.loop_heads.is_empty() && !matches!(c.block, BlockUse::Given(_)) {
            return Err("a loop");
        }
        // The block's `self` is read from the caller's register when an exit makes its frame,
        // where a Float that machine code keeps as a double is not yet.
        if matches!(c.block, BlockUse::Given(_)) && s.float {
            return Err("a block of a Float's");
        }
        let made = self.jit.bodies.get(c.func as usize).copied().unwrap_or(0);
        if made >= MAX_BODIES && self.jit.live.get(c.func as usize).is_none_or(|l| l.is_none()) {
            return Err("it is the interpreter's");
        }
        // (as the compiler does for the function itself: the variables of the frame's `self`)
        let block = matches!(c.block, BlockUse::Yield(_));
        let this = if block { s.outer_this } else { s.this && c.guard == RecvGuard::SelfClass };
        if this && self.jit.opts.heap {
            self.jit_ivar_caches(code);
        }
        let given = if let BlockUse::Given(b) = c.block { Some(b) } else { None };
        let sites = self.jit_clone_sites(code, (!block).then_some(ClassId(c.class)), given);
        let Ok((mut k, _)) = build::build(f, map, code, &self.jit.profile, &sites, made > 1, true, false, None) else { return Err("not built") };
        if !inline::cut(&mut k) || k.f.blocks[0].insts.iter().any(|i| matches!(i, Kassan::Bail { .. })) {
            return Err("an op with no form in line");
        }
        // What a method given a block needs to know of the block's `self`: its caller's.
        if given.is_some() {
            for _ in 0..2 {
                let v = bassan::Value(k.f.num_values);
                k.f.num_values += 1;
                k.f.blocks[0].params.push(v);
                k.reg.push(crate::code::NO_REG);
                k.repr.push(crate::jit::kassan::Repr::Word);
            }
        } else if block {
            let v = bassan::Value(k.f.num_values);
            k.f.num_values += 1;
            k.f.blocks[0].params.push(v);
            k.reg.push(crate::code::NO_REG);
            k.repr.push(crate::jit::kassan::Repr::Word);
        }
        s.path.push(c.func);
        let float = if block { s.float } else { ClassId(c.class) == ClassId::FLOAT };
        let outer = (std::mem::replace(&mut s.this, this), std::mem::replace(&mut s.float, float), s.outer_this);
        s.outer_this = outer.0;
        let r = self.jit_inline_in(&mut k, s, false);
        (s.this, s.float, s.outer_this) = outer;
        s.path.pop();
        r.map(|()| k)
    }

    /// What the sends of a method of `class` may be in a clone of it, by the inline caches as
    /// they are now: `jit_sites` without what is for the frame that runs (its `self`, its
    /// block) and without cells: a call left in a clone is no clone.
    /// `class`: of `self` (None: a block's clone).  `given`: the block that the method is given.
    fn jit_clone_sites(&mut self, code: &Code, class: Option<ClassId>, given: Option<Literal>) -> Sites {
        let mut st = Sites { self_class: class.map(|c| c.0), self_heap: class.is_some_and(|c| self.jit_heap_class(c)), block: class.is_none(), clone: Some(Self::jit_heap(self.jit.opts.heap)), ..Default::default() };
        st.not = [ClassId::NIL_CLASS, ClassId::FALSE_CLASS, ClassId::TRUE_CLASS].iter().all(|&c| matches!(self.lookup_entry(c, NOT), Some((Method::Builtin(_, _, ClassId::BASIC_OBJECT, NOT), _, _))));
        if let Some(class) = class && matches!(self.lookup_entry(class, crate::insn::BLOCK_GIVEN), Some((Method::Builtin(_, _, ClassId::KERNEL, crate::insn::BLOCK_GIVEN), _, _))) {
            st.block_given = Some((given.is_some(), class.0));
        }
        for (pc, op) in code.ops.iter().enumerate() {
            if let (Op::InvokeBlock(dst, _, len, false, false), Some(b)) = (op.get(), given) && len >= b.lo && len - b.lo <= b.span {
                st.yield_calls.insert(pc as u32, Callee { func: b.func, owner: 0, mid: 0, name: 0, cref: 0, frame: b.frame, class: NO_SELF, cell: 0, site: u32::MAX, pc: pc as u32, dst, desc: 0, full: false, guard: RecvGuard::Class, alloc: None, block: BlockUse::Yield(b) });
            }
            let Op::Send(dst, _, site) = op.get() else { continue };
            let c = self.caches[site as usize];
            if c.serial != self.serial {
                continue;
            }
            if let Some(callee) = self.jit_block_callee(&c, site, pc as u32, dst) {
                st.callees.insert(site, callee);
                continue;
            }
            match c.method {
                Method::Func(id, owner, mid, cref) if c.fast != 0 && c.fast as usize <= SMALL_FRAME => {
                    let guard = self.jit_recv_guard(c.class);
                    let name = self.sites[site as usize].mid.0;
                    st.callees.insert(site, Callee { func: id.0, owner: owner.0, mid: mid.0, name, cref, frame: c.fast as u32, class: c.class.0, cell: 0, site, pc: pc as u32, dst, desc: 0, full: false, guard, alloc: None, block: BlockUse::None });
                }
                Method::Builtin(..) if c.fast != 0 => {
                    if let Some(k) = self.jit_known(site, &c, code) {
                        st.known.insert(site, k);
                    }
                }
                Method::AttrReader(_) | Method::AttrWriter(_) => {
                    if let Some((_, _, Some(a))) = self.jit_attr_site(site, &c, code) {
                        st.attr_sites.insert(site, a);
                    }
                }
                _ => {}
            }
        }
        st
    }

    /// How a send to a receiver of `class` is guarded.
    fn jit_recv_guard(&self, class: ClassId) -> RecvGuard {
        if class == ClassId::INTEGER {
            RecvGuard::Fixnum
        } else if self.jit.opts.heap && self.jit_heap_class(class) {
            RecvGuard::Heap
        } else {
            RecvGuard::Class
        }
    }

    /// The callee of the send at `site` (its cache `c` is current) of a method of required
    /// parameters given a block literal, for inlining only (docs/jit-inline.md 8).
    pub(super) fn jit_block_callee(&self, c: &Cache, site: u32, pc: u32, dst: u32) -> Option<Callee> {
        let st = self.sites[site as usize];
        let (SiteBlock::Literal(func, env), Method::Func(id, owner, mid, cref)) = (st.block, c.method) else { return None };
        let o = &self.jit.opts;
        let callee = self.codes[id.0 as usize];
        if !(o.opt && o.inline && o.heap) || st.splat || st.kw || !callee.simple || callee.nparams != st.args.len || callee.frame as usize > SMALL_FRAME {
            return None;
        }
        let block = BlockUse::Given(self.jit_literal(func, env)?);
        Some(Callee { func: id.0, owner: owner.0, mid: mid.0, name: st.mid.0, cref, frame: callee.frame, class: c.class.0, cell: 0, site, pc, dst, desc: 0, full: false, guard: self.jit_recv_guard(c.class), alloc: None, block })
    }

    /// The block literal of a send, if it is one that `enter_block_fast` takes in a small frame.
    fn jit_literal(&self, func: FuncId, env: u32) -> Option<Literal> {
        let code = self.codes[func.0 as usize];
        (code.fast_block && code.frame as usize <= SMALL_FRAME).then_some(Literal { func: func.0, frame: code.frame, lo: code.fast_lo, span: code.fast_span, env, own_env: code.nregs })
    }

    /// The plain send at `site`, whose cache holds an `attr_*` method: whether it is a writer,
    /// the register of its argument, and its variable in line.
    pub(super) fn jit_attr_site(&self, site: u32, c: &Cache, code: &Code) -> Option<(bool, u32, Option<AttrSite>)> {
        let st = self.sites[site as usize];
        if !matches!(st.block, SiteBlock::None) || st.splat || st.kw {
            return None;
        }
        let (writer, arg) = match (c.method, st.args.get(&code.pool)) {
            (Method::AttrReader(_), []) => (false, 0),
            (Method::AttrWriter(_), [a]) => (true, a.index() as u32),
            _ => return None,
        };
        // The variable in line (`Kassan::Attr`): the cache's shape and slot (16 bits:
        // all ones, none; the top bit, out of line until the next collection).
        let (shape, slot) = (c.args & !crate::heap::SHAPE_EXT, (c.nargs != u16::MAX).then_some((c.nargs & 0x7fff) as u32));
        let ok = self.jit.opts.heap && c.args != crate::shape::NO_SHAPE && shape & crate::heap::SHAPE_SIDE == 0 && !(writer && (slot.is_none() || crate::shape::is_frozen(shape)));
        Some((writer, arg, ok.then_some(AttrSite { class: c.class.0, name: st.mid.0, shape, slot, writer })))
    }

    /// Pushes the frames of `chain` over the frame on top, whose registers are from `base`.
    /// What their registers hold (and the register of the environment of a block that is made
    /// here) was written by who calls this, but for those nothing is known of, which get nil
    /// here, and those that get a double's Float later.  No allocation.
    pub(super) fn jit_push_chain(&mut self, chain: u32, base: usize) {
        for i in 0..self.jit.chains[chain as usize].0.len() {
            let (f, nil) = self.jit.chains[chain as usize].0[i];
            self.ec.frames.last_mut().expect("no frame").pc = f.ret_pc;
            let at = base + f.base as usize;
            for r in (0..f.size as usize).filter(|r| nil >> r & 1 != 0) {
                self.ec.regs[at + r] = Value::NIL;
            }
            self.frame_serial += 1;
            debug_assert!(self.ec.frames.len() < MAX_FRAMES, "no room for a clone's frame");
            let mut frame = Frame { func: FuncId(f.func), base: at as u32, pc: 0, dst: base as u32 + f.dst, blk: NO_BLOCK, own: NO_BLOCK, cref: f.cref, flags: IS_HOME, method: (ClassId(f.owner), Sym(f.mid)), home: self.frame_serial };
            match f.kind {
                FrameKind::Method => {}
                FrameKind::Given { func, env } => {
                    // as `call_site`
                    let fr = *self.cur();
                    let brk = self.ec.blocks.len() as Blk;
                    self.ec.push_block(BlockRef { func: FuncId(func), self_v: self.ec.regs[fr.base as usize], env: self.ec.regs[base + env as usize], outer: fr.blk, home: fr.home, method: fr.method(), cref: fr.cref, lambda: false, sym: None, brk });
                    (frame.blk, frame.flags) = (brk, IS_HOME | PUSHED);
                }
                FrameKind::Block { env } => {
                    // as `enter_block_fast`
                    let h = self.cur().blk;
                    let br = self.ec.blocks[h as usize];
                    debug_assert!(br.func.0 == f.func, "another block than the clone's");
                    self.ec.regs[at] = br.self_v;
                    self.ec.regs[base + env as usize] = br.env;
                    frame = Frame { func: br.func, blk: br.outer, own: h, cref: br.cref, flags: 0, method: br.method.unwrap_or((NO_CLASS, Sym(0))), home: br.home, ..frame };
                }
            }
            self.ec.frames.push(frame);
        }
    }

    /// `Finish`: the callee of an inlined send goes on in the interpreter at an op that has no
    /// form in line.  Machine code stored the registers of its frames; they are made here, over
    /// the frame whose record is at `frame`, and run to the end.  The callee's value, or `EXC`.
    pub(crate) fn jit_finish_clone(&mut self, id: usize, frame: usize) -> u64 {
        let e = self.jit.finishes[id];
        let depth = self.jit_sync(frame);
        self.jit_sp(depth - 1);
        let base = self.ec.frames[depth - 1].base as usize;
        let blocks = self.ec.blocks.len();
        self.jit_push_chain(e.chain, base);
        // `run` returns when the outermost of them does.
        self.ec.frames[depth].flags |= ENTRY;
        self.ec.frames.last_mut().expect("no frame").pc = e.pc;
        self.jit.finishes[id].count += 1;
        self.jit_count_finish(&e);
        match self.run() {
            Ok(v) => v.raw(),
            Err(x) => {
                // (`run` that finds the native stack at its end pops one frame only)
                self.ec.frames.truncate(depth);
                self.ec.blocks.truncate(blocks);
                self.jit_err = Some(x);
                EXC
            }
        }
    }

    /// Too many of a function's clones are finished here for how often they are entered (by
    /// what was counted since the program started: a program has phases): calls of it are
    /// calls again.
    fn jit_count_finish(&mut self, e: &FinishInfo) {
        let c = e.counter as usize;
        self.jit.clone_finished[c] += 1;
        let (finished, limit) = (self.jit.clone_finished[c], self.jit.opts.exit_limit as u64);
        if limit == 0 || finished < limit {
            return;
        }
        // The function of the op, which may be in a clone of its own in the one counted.
        let func = self.jit.chains[e.chain as usize].0.last().expect("a frame").0.func;
        if self.jit.no_clone.contains(&func) {
            // another body with a clone of it
            self.jit_retire(e.entry as usize, Retired::Late);
        } else if self.jit.clone_runs.0[c] < MIN_RUNS * finished {
            self.jit.no_clone.insert(func);
            (self.jit.clone_runs.0[c], self.jit.clone_finished[c]) = (0, 0);
            self.jit_retire(e.entry as usize, Retired::Late);
        }
    }

    /// The body `entry` left often in a clone of `func`, or (`learned`) the profile saw a new
    /// type at an op where it left: it is made again.  After two of the first or four of the
    /// second, without clones of the function.  Not counted against the body's function.
    pub(super) fn jit_clone_left(&mut self, entry: usize, func: u32, learned: bool) {
        let n = self.jit.clone_left.entry(func).or_default();
        *n += if learned { 1 } else { 2 };
        if *n >= 4 {
            self.jit.no_clone.insert(func);
        }
        self.jit_retire(entry, Retired::Late);
    }
}
