//! What the VM tells the compiler of allocations in line (docs/jit.md 5.15): the sends that
//! are `Class#new` of a known class, and the sets of an instance variable that add it.
//!
//! A submodule of `vm`, as `jit/rt.rs`.

use super::jit_rt::Retired;
use super::*;
use crate::insn::{INITIALIZE, NEW};
use crate::jit::kassan::{Alloc, Callee, RecvGuard};

/// More slots than this: the object is not made in line (a store each).
const MAX_INLINE_SLOTS: usize = 16;

impl Vm<'_> {
    /// No immediate is of `class` (the classes of immediates: of numbers, of nil, true, false
    /// and Symbols, and those of classes): a value of it is a heap object with the class's
    /// number in its header.
    pub(super) fn jit_heap_class(&self, class: ClassId) -> bool {
        !matches!(class, ClassId::INTEGER | ClassId::FLOAT | ClassId::NIL_CLASS | ClassId::TRUE_CLASS | ClassId::FALSE_CLASS | ClassId::SYMBOL | ClassId::CLASS | ClassId::MODULE) && self.classes[class.0 as usize].attached.is_none()
    }

    /// Is `m` the builtin `Class#new`?
    #[inline]
    pub(super) fn is_class_new(&self, m: Method) -> bool { matches!(m, Method::Builtin(_, _, ClassId::CLASS, NEW)) }

    /// The class the send of `new` at `pc` (receiver in register `recv`) is likely sent to:
    /// the one whose class the cache holds, or the value of the constant the receiver is
    /// read from.  A guess: the machine code compares the receiver.
    fn jit_new_class(&self, code: &Code, pc: usize, recv: u32, class: ClassId) -> Option<ClassId> {
        if let Some(c) = self.classes[class.0 as usize].attached {
            return Some(c);
        }
        let ic = code.ops[..pc].iter().rev().find_map(|op| match op.get() {
            Op::GetConstant(d, _, ic) if d == recv => Some(ic),
            _ => None,
        })?;
        match self.const_caches[ic as usize].value.kind() {
            Kind::Class(c) => Some(c),
            _ => None,
        }
    }

    /// The send at `pc` is `Class#new` (the site's cache says so) and can be done in line:
    /// its receiver is likely a class whose instances are plain objects, and `initialize` is
    /// BasicObject's or a method that a native call can enter with the site's arguments.
    pub(super) fn jit_new_site(&mut self, code: &Code, pc: usize, recv: u32, site: u32) -> Option<(Callee, Option<Vec<Option<u32>>>)> {
        // An alias of `new` shows `Class#new` in a backtrace (`is_opt_new`): it needs the frame.
        if self.sites[site as usize].mid != NEW {
            return None;
        }
        let c = self.caches[site as usize];
        let class = self.jit_new_class(code, pc, recv, c.class)?;
        let k = &self.classes[class.0 as usize];
        if class == ClassId::CLASS || class == ClassId::MODULE || k.is_singleton || k.is_module || self.class_of(Value::class(class)) != c.class {
            return None;
        }
        // (as `class_new` asks; kept by the class from then on)
        if crate::builtins::class_alloc_kind(self, class) != Some(HeapKind::Plain) {
            return None;
        }
        let cap = (self.classes[class.0 as usize].slots_hint as usize).max(crate::heap::MIN_SLOTS);
        if cap > MAX_INLINE_SLOTS {
            return None;
        }
        let alloc = |init| Some(Alloc { class: class.0, cap: cap as u32, init });
        let name = self.sites[site as usize].mid.0;
        match self.send_lookup(class, INITIALIZE)? {
            Method::Builtin(_, 0, ClassId::BASIC_OBJECT, INITIALIZE) if self.sites[site as usize].args.len == 0 => Some((Callee { func: 0, owner: 0, mid: 0, name, cref: 0, frame: 1, class: c.class.0, cell: 0, site, pc: pc as u32, dst: 0, desc: 0, full: false, guard: RecvGuard::Class, alloc: alloc(false), block: crate::jit::kassan::BlockUse::None }, None)),
            Method::Func(id, owner, mid, cref) => {
                if self.codes[id.0 as usize].is_deferred() {
                    let _ = self.compile_deferred(id);
                }
                let callee = &self.codes[id.0 as usize];
                let frame = callee.nregs + callee.nenv;
                if frame as usize > SMALL_FRAME {
                    return None;
                }
                let s = self.sites[site as usize];
                let args = s.args.get(&code.pool);
                let bound = if callee.simple && callee.nparams as usize == args.len() && !s.kw.any() {
                    None
                } else {
                    let at = self.bind_site(site, s, id, args)?;
                    Some(self.bound_args(at, args))
                };
                let cell = self.jit.cell(id.0, class.0)?;
                self.jit_one_scope(id.0, cref);
                // (as a native call's callee: `jit_sites`)
                if let Some(e) = self.jit.live.get(id.0 as usize).copied().flatten() && !self.jit.info[e as usize].native {
                    self.jit_retire(e as usize, Retired::Late);
                }
                let desc = self.jit.desc(crate::jit::Desc { func: id.0, owner: owner.0, mid: mid.0, cref, frame: code.frame, pc: pc as u32 + 1, block: false });
                let full = self.jit.full.get(id.0 as usize).is_some_and(|f| *f);
                Some((Callee { func: id.0, owner: owner.0, mid: mid.0, name, cref, frame, class: c.class.0, cell, site, pc: pc as u32, dst: 0, desc, full, guard: RecvGuard::Class, alloc: alloc(true), block: crate::jit::kassan::BlockUse::None }, bound))
            }
            _ => None,
        }
    }

    /// The hint of `class` grew: the bodies that make its objects in line make them too
    /// small (their variables would go out of line, and each asks for a collection).  They
    /// are retired as for a late send: the next body has the size.
    #[cold]
    #[inline(never)]
    pub(super) fn jit_slots_grew(&mut self, class: ClassId) {
        let mut hit: Vec<u32> = self.jit.alloc_deps.iter().filter(|d| d.1 == class.0).map(|d| d.0).collect();
        hit.dedup();
        hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::Late));
    }

    /// What `code`'s heap ops in line need to know (`Sites::heap`).
    pub(super) fn jit_heap_sites(&mut self, code: &Code) -> crate::jit::build::HeapSites {
        let mut strings = std::collections::HashMap::new();
        for (pc, at) in code.ops.iter().enumerate() {
            if let Op::NewString(_, i) = at.get() && i & crate::insn::FROZEN_STRING == 0 && self.strings[i as usize].0.len() <= crate::jit::build::MAX_LITERAL_BYTES {
                let (b, tag) = self.strings[i as usize];
                strings.insert(pc as u32, (b.to_vec(), tag));
            }
        }
        crate::jit::build::HeapSites { ivar_adds: self.jit_ivar_adds(code), strings }
    }

    /// The sets of `code` that add their variable (`HeapSites::ivar_adds`): by the op's cache of
    /// the transition (`Vm::ivcs`), or, for an op that has not run, as its first run would
    /// fill it if the sets ran in the order of their ops from `self`'s shape in the frame on
    /// top.  A guess, as the caches are: the machine code compares the shape.
    fn jit_ivar_adds(&mut self, code: &Code) -> std::collections::HashMap<u32, (u32, u32, u32)> {
        let mut adds = std::collections::HashMap::new();
        let this = self.ec.regs[self.cur().base as usize];
        let place = crate::heap::SHAPE_EXT | crate::heap::SHAPE_SIDE;
        let mut now = (this.is_object() && self.heap.shape(this) & (place | crate::shape::FROZEN) == 0).then(|| self.heap.shape(this));
        for (pc, at) in code.ops.iter().enumerate() {
            let Op::SetInstanceVariable(..) = at.get() else { continue };
            let (name, ic) = code.ivar_name(pc);
            let c = self.ivcs[ic as usize];
            let add = if c.shape != crate::shape::NO_SHAPE {
                (c.shape != c.next).then_some((c.shape, c.next & !place, c.index))
            } else {
                match now {
                    Some(s) if self.shapes.index(s, name).is_none() => Some((s, self.shapes.next(s, name), self.shapes.len(s) as u32)),
                    _ => None,
                }
            };
            if let Some((shape, next, index)) = add {
                now = Some(next);
                if shape & (place | crate::shape::FROZEN) == 0 && (index as usize) < crate::heap::MAX_SLOTS {
                    adds.insert(pc as u32, (shape, next, index));
                }
            }
        }
        adds
    }
}
