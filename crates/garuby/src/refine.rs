//! Refinements: `refine`, `using`, `import_methods` (docs/refinements.md).
//!
//! The refinements in force are a property of the lexical scope (`Vm::crefs`), kept here by its
//! number: a program that names neither `refine` nor `using` has no table (`Vm::refine` is None).
//! A function that calls `using` runs in a scope of its own (a cell), whose set `using` changes:
//! its blocks and Bindings, which have the same scope, see that; a `def` or a class body takes a
//! copy (`snapshot`).  Only the functions the compiler rewrote (`compile::refine_func`) look
//! methods up with them.

use super::{Args, BUILTIN, Blk, BlockRef, Builtin, Cref, EVAL_SCOPE, HELD, Holder, Method, Missing, NO_BLOCK, Result, Visibility, Vm, err};
use crate::code::SendSite;
use crate::heap::{MethodData, ProcData};
use crate::insn::{FuncId, FxMap, Sym, TO_S, intern};
use crate::value::{ClassId, Kind, Value};
use std::collections::HashMap;

/// A set of refinements in force: an index into `Refine::sets`; 0 is the empty one.
type SetId = u32;

/// A part of a set, the one looked at first first.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Layer {
    /// By `using`: the refinement (the second) of the class or module (the first).
    Used(ClassId, ClassId),
    /// In a `refine` block of the module: all its refinements, those to come too.
    Of(ClassId),
}

#[derive(Clone, Copy)]
struct Scope {
    /// What the scope itself has (CRuby's `CREF_REFINEMENTS`), and with those of the scopes around.
    own: SetId,
    set: SetId,
    /// A function that calls `using` runs in it (no other call of one does): `using` changes it.
    cell: bool,
    /// The top level's: not a class body in `Module.nesting`.
    top: bool,
    /// Of the body of a `Proc#refined`, or in it: no `using` there.
    in_proc: bool,
    /// The scope around.
    outer: Cref,
    /// Of an `eval` scope (`Vm::eval_scopes`): the scope its block was made in.
    lexical: Option<Cref>,
}

/// The entry of a refined call's cache.
#[derive(Clone, Copy)]
struct Found {
    serial: u64,
    set: SetId,
    class: ClassId,
    name: Sym,
    entry: Option<(Method, Visibility, ClassId)>,
}

/// The entries of `Refine::cache` (a power of two).
const CACHE: usize = 256;

pub(crate) struct Refine {
    /// The functions compiled for a scope with refinements; true: with a `using` of its own.
    funcs: FxMap<u32, bool>,
    sets: Vec<Vec<Layer>>,
    set_index: HashMap<Vec<Layer>, SetId>,
    /// The scopes that are not plain ones.
    scopes: FxMap<Cref, Scope>,
    /// The copy of a scope with the own set and the whole set given.
    copies: FxMap<(Cref, SetId, SetId, bool), Cref>,
    /// The refinements of each module, in the order made.
    of_module: FxMap<ClassId, Vec<ClassId>>,
    /// Of each refinement: the class or module refined, and the module it was made in.
    info: FxMap<ClassId, (ClassId, ClassId)>,
    cache: Vec<Found>,
    /// The copies made by `refined_func`.
    func_copies: FxMap<u32, FuncId>,
    /// The functions of the `Proc#refined`s made, each in its scope; the scope without it.
    procs: FxMap<(u32, Cref), Cref>,
    /// The names `asks_caller` looks at.
    asking: [Sym; 6],
}

impl Refine {
    fn new() -> Self {
        let empty = Found { serial: 0, set: 0, class: ClassId::OBJECT, name: Sym(0), entry: None };
        Refine {
            funcs: FxMap::default(),
            sets: vec![Vec::new()],
            set_index: HashMap::new(),
            scopes: FxMap::default(),
            copies: FxMap::default(),
            of_module: FxMap::default(),
            info: FxMap::default(),
            cache: vec![empty; CACHE],
            func_copies: FxMap::default(),
            procs: FxMap::default(),
            asking: ["public_send", "respond_to?", "method", "instance_method", "inject", "reduce"].map(intern),
        }
    }

    fn set_id(&mut self, layers: Vec<Layer>) -> SetId {
        if layers.is_empty() {
            return 0;
        }
        if let Some(&i) = self.set_index.get(&layers) {
            return i;
        }
        let i = self.sets.len() as SetId;
        self.sets.push(layers.clone());
        self.set_index.insert(layers, i);
        i
    }

    /// `own` before what `around` has besides.
    fn join(&mut self, own: SetId, around: SetId) -> SetId {
        let mut l = self.sets[own as usize].clone();
        l.extend(self.sets[around as usize].iter().filter(|x| !self.sets[own as usize].contains(x)));
        self.set_id(l)
    }

    /// The refinements of `k` itself in `set`, the one looked at first first.
    fn of(&self, set: SetId, k: ClassId) -> impl Iterator<Item = ClassId> {
        self.sets[set as usize].iter().filter_map(move |l| match l {
            Layer::Used(c, r) => (*c == k).then_some(*r),
            Layer::Of(m) => self.of_module.get(m)?.iter().copied().find(|r| self.info[r].0 == k),
        })
    }
}

/// The classes a method is looked up in, in order; false: the refinements of the class.  Each with its
/// place (`Vm::mro`).
type Steps = Vec<(ClassId, bool, Holder)>;

impl<'p> Vm<'p> {
    fn refine_mut(&mut self) -> &mut Refine { self.refine.get_or_insert_with(|| Box::new(Refine::new())) }

    /// A unit's functions for scopes with refinements (`Vm::add_unit`).
    #[cold]
    #[inline(never)]
    pub(super) fn add_refined_funcs(&mut self, fs: &[(FuncId, bool)]) {
        self.refine_mut().funcs.extend(fs.iter().map(|f| (f.0.0, f.1)));
    }

    // --- scopes

    fn scope(&self, cref: Cref) -> Option<&Scope> { self.refine.as_ref()?.scopes.get(&cref) }

    /// The refinements in force in `cref`.
    fn refine_set(&self, cref: Cref) -> SetId { self.scope(cref).map_or(0, |s| s.set) }

    /// `cref` is a top level's scope (0, or a cell of one or its copy).
    #[inline]
    pub(super) fn is_top_scope(&self, cref: Cref) -> bool { cref == 0 || self.refine.is_some() && self.scope(cref).is_some_and(|s| s.top) }

    /// The scope around the block that runs in the `eval` scope `cref`, if this table knows it.
    pub(super) fn eval_scope_lexical(&self, cref: Cref) -> Option<Cref> { self.scope(cref)?.lexical }

    fn has_using(&self, func: FuncId) -> bool { self.refine.as_ref().is_some_and(|r| r.funcs.get(&func.0) == Some(&true)) }

    /// A new number for the scope `cref`: the same class and scopes around, as its copy.
    fn dup_scope(&mut self, cref: Cref, s: Scope) -> Cref {
        self.crefs.push(self.crefs[cref as usize]);
        let new = self.crefs.len() as Cref - 1;
        self.add_scope(cref, new, s)
    }

    /// The table's entries of the scope `new`, a copy of `cref`.
    fn add_scope(&mut self, cref: Cref, new: Cref, mut s: Scope) -> Cref {
        if let Some(&c) = self.eval_scopes.get(&cref) {
            self.eval_scopes.insert(new, c);
            if s.lexical.is_none() {
                s.lexical = self.eval_index.iter().find(|&(_, &e)| e == cref).map(|(&(_, l), _)| l);
            }
        }
        if let Some(&x) = self.string_scopes.get(&cref) {
            self.string_scopes.insert(new, x);
        }
        self.refine_mut().scopes.insert(new, s);
        new
    }

    fn scope_or_plain(&self, cref: Cref) -> Scope {
        self.scope(cref).copied().unwrap_or_else(|| Scope { own: 0, set: 0, cell: false, top: cref == 0, in_proc: false, outer: self.crefs[cref as usize].1, lexical: None })
    }

    /// The scope a `def` in `cref` gives its method: a `using` after it does not change it.
    pub(super) fn snapshot(&mut self, cref: Cref) -> Cref {
        match self.scope(cref) {
            Some(&s) if s.cell => self.with_sets(cref, s.own, s.set, s.in_proc),
            _ => cref,
        }
    }

    /// The copy of `cref` that has the sets given, and stays so.
    fn with_sets(&mut self, cref: Cref, own: SetId, set: SetId, in_proc: bool) -> Cref {
        let s = Scope { own, set, cell: false, in_proc, ..self.scope_or_plain(cref) };
        if s.top && set == 0 && !in_proc {
            return 0;
        }
        if let Some(&c) = self.refine_mut().copies.get(&(cref, own, set, in_proc)) {
            return c;
        }
        let c = self.dup_scope(cref, s);
        self.refine_mut().copies.insert((cref, own, set, in_proc), c);
        c
    }

    /// The scope of the top level `main`.
    pub(super) fn toplevel_scope(&mut self, main: FuncId) -> Cref {
        if !self.has_using(main) {
            return 0;
        }
        self.dup_scope(0, Scope { cell: true, ..self.scope_or_plain(0) })
    }

    /// The scope of the body `body` of the class or module `c`, opened in `cref`.
    pub(super) fn body_scope(&mut self, c: ClassId, cref: Cref, body: FuncId) -> Cref {
        if self.refine.is_none() {
            return self.cref_in(c, cref);
        }
        let outer = self.snapshot(cref);
        let r = self.cref_in(c, outer);
        self.new_scope(r, outer, None, body)
    }

    /// The `eval` scope of `c` for the block `func` made in `cref` (`Vm::eval_scope`).
    #[cold]
    #[inline(never)]
    pub(super) fn eval_scope_refined(&mut self, c: ClassId, cref: Cref, func: FuncId) -> Cref {
        let lexical = self.snapshot(cref);
        let r = self.eval_scope(c, lexical);
        self.new_scope(r, lexical, Some(lexical), func)
    }

    /// The scope of a String `module_eval` / `instance_eval` (`Vm::string_eval_scope`) just made
    /// in `lexical`, a snapshot, has its refinements.
    pub(super) fn string_scope_refined(&mut self, r: Cref, lexical: Cref) {
        if self.scope(lexical).is_some() {
            self.new_scope(r, lexical, None, super::NO_FUNC);
        }
    }

    /// The interned scope `r` pushed on `outer` has its refinements; a cell copy of it if
    /// `func`, which runs in it, calls `using`.
    fn new_scope(&mut self, r: Cref, outer: Cref, lexical: Option<Cref>, func: FuncId) -> Cref {
        let o = self.scope_or_plain(outer);
        if (o.set != 0 || o.in_proc) && self.scope(r).is_none() {
            // The walks outward (constants, class variables) end at 0.
            if lexical.is_none() && o.top {
                self.crefs[r as usize].1 = 0;
            }
            self.refine_mut().scopes.insert(r, Scope { own: o.own, set: o.set, cell: false, top: false, in_proc: o.in_proc, outer, lexical });
        }
        if !self.has_using(func) {
            return r;
        }
        let s = Scope { cell: true, outer, lexical, ..self.scope_or_plain(r) };
        let s = Scope { top: false, ..s };
        self.dup_scope(r, s)
    }

    /// Before the code of an `eval` whose top level is `func` runs in the scope `cref` of a
    /// Binding (`binding`: one that is kept): with a `using` in it, a scope of the eval's own, or
    /// the Binding's from now on.
    pub(crate) fn eval_unit_scope(&mut self, cref: Cref, func: FuncId, binding: Option<Value>) -> Cref {
        if !self.has_using(func) || binding.is_some() && self.scope(cref).is_some_and(|s| s.cell) {
            return cref;
        }
        let s = self.scope_or_plain(cref);
        let new = self.dup_scope(cref, Scope { cell: true, ..s });
        if let Some(b) = binding.and_then(|b| self.heap.binding_mut(b)) {
            b.cref = new;
        }
        new
    }

    /// Code compiled in the scope `cref` later looks methods up with refinements.
    pub(crate) fn scope_refined(&self, cref: Cref) -> bool { self.refine.is_some() && self.scope(cref).is_some_and(|s| s.set != 0 || s.cell) }

    // --- the lookup

    fn steps(&self, c: ClassId) -> Steps {
        // A module mixed in with its own prepends: its refinements come before those.
        let mixins = |out: &mut Steps, list: &[ClassId], at: Holder| {
            for (i, &m) in list.iter().enumerate() {
                for (n, &h) in list[i..].iter().enumerate() {
                    let p = &self.classes[h.0 as usize].prepends;
                    if p.len() == n && list[i..i + n] == p[..] {
                        out.push((h, false, at));
                    }
                }
                out.push((m, true, at));
            }
        };
        let mut out = Vec::new();
        let mut class = Some(c);
        while let Some(c) = class {
            let k = &self.classes[c.0 as usize];
            out.push((c, false, Holder::NONE));
            mixins(&mut out, &k.prepends, Holder::new(c, true));
            out.push((c, true, Holder::NONE));
            mixins(&mut out, &k.includes, Holder::new(c, false));
            class = k.superclass;
        }
        out
    }

    /// The method `mid` found in `steps` with the refinements `set`, its visibility, whose entry gave that, and the step of the method.
    fn lookup_steps(&self, steps: &[(ClassId, bool, Holder)], mid: Sym, set: SetId) -> Option<(Method, Visibility, ClassId, usize)> {
        let table = self.refine.as_ref();
        let mut vis = None;
        let mut look = |k: ClassId| match self.entry_at(k, mid) {
            None => None,
            Some(Method::Undef) => Some(None),
            Some(m) => {
                let v = *vis.get_or_insert_with(|| (self.entry_visibility(k, mid, m), k));
                (!matches!(m, Method::ZSuper)).then_some(Some((m, v.0, v.1)))
            }
        };
        for (i, &(k, itself, _)) in steps.iter().enumerate() {
            let hit = if itself {
                look(k)
            } else if set == 0 {
                None
            } else {
                table?.of(set, k).find_map(&mut look)
            };
            if let Some(e) = hit {
                return e.map(|(m, v, o)| (m, v, o, i));
            }
        }
        None
    }

    /// `Vm::lookup_entry` with the refinements `set`.
    fn lookup_refined(&mut self, class: ClassId, mid: Sym, set: SetId) -> Option<(Method, Visibility, ClassId)> {
        if set == 0 {
            return self.lookup_entry(class, mid);
        }
        let i = (class.0.wrapping_mul(0x9e37_79b9) ^ mid.0 ^ set.wrapping_mul(0x85eb_ca6b)) as usize & (CACHE - 1);
        let e = self.refine.as_ref()?.cache[i];
        if e.serial == self.serial && e.set == set && e.class == class && e.name == mid {
            return e.entry;
        }
        let entry = self.lookup_steps(&self.steps(class), mid, set).map(|(m, v, o, _)| (m, v, o));
        let serial = self.serial;
        self.refine_mut().cache[i] = Found { serial, set, class, name: mid, entry };
        entry
    }

    /// The refinements in force in the Ruby frame nearest below the builtin running.
    fn caller_set(&self) -> SetId { self.refine_set(self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref)) }

    /// `Vm::lookup_entry` with the refinements of the Ruby frame running (or that called the
    /// builtin running).
    #[inline]
    pub(super) fn lookup_here(&mut self, class: ClassId, mid: Sym) -> Option<(Method, Visibility, ClassId)> {
        if self.refine.is_none() {
            return self.lookup_entry(class, mid);
        }
        // (as for `send`: only a call finds nothing where a refinement undefined the method)
        self.lookup_refined(class, mid, self.caller_set()).or_else(|| self.lookup_entry(class, mid))
    }

    /// The scope of `Proc#binding`: that of the block as it was written.
    pub(crate) fn proc_binding_scope(&self, p: &ProcData) -> Cref { self.refine.as_ref().and_then(|t| t.procs.get(&(p.func.0, p.cref))).copied().unwrap_or(p.cref) }

    /// A constant or class variable set in a `refine` block goes to the class or module around.
    #[cold]
    #[inline(never)]
    pub(super) fn warn_not_at_refinement(&mut self, self_v: Value, top: usize) -> Result<()> {
        match self_v.kind() {
            Kind::Class(c) if self.refined_class(c).is_some() => {
                self.rb_warn("not defined at the refinement, but at the outer class/module", top)
            }
            _ => Ok(()),
        }
    }

    /// CRuby's rb_warn: not with `$VERBOSE` nil.
    pub(crate) fn rb_warn(&mut self, msg: &str, top: usize) -> Result<()> {
        if self.global(intern("$VERBOSE")) == Value::NIL {
            return Ok(());
        }
        let place = self.user_place(0).map_or(String::new(), |p| format!("{p}: "));
        self.warning_warn(format!("{place}warning: {msg}\n"), top)
    }

    /// The Proc is a `Proc#refined`.
    pub(crate) fn is_refined_proc(&self, p: &ProcData) -> bool { self.refine.as_ref().is_some_and(|t| t.procs.contains_key(&(p.func.0, p.cref))) }

    pub(crate) fn has_refinements(&self) -> bool { self.refine.is_some() }

    /// `Method#call` goes by `call_method_at`: the method of a module, in a place known.
    pub(crate) fn calls_at(&self, d: &MethodData) -> bool { d.at & !HELD != 0 && d.at & HELD != 0 && matches!(d.entry, Method::Func(..) | Method::Proc(..)) }

    /// `MethodData::at` of the method of `owner` found in the ancestors of `c`: its first place.
    pub(crate) fn first_place(&self, c: ClassId, owner: ClassId) -> u32 {
        let k = self.refined_class(owner).unwrap_or(owner);
        if !self.classes[k.0 as usize].is_module {
            return HELD;
        }
        self.mro(c).iter().find(|e| e.0 == k).map_or(self.mixin_time, |e| HELD | e.1.0)
    }

    /// The class or module a refinement refines.
    pub(crate) fn refined_class(&self, r: ClassId) -> Option<ClassId> { self.refine.as_ref()?.info.get(&r).map(|i| i.0) }

    /// Where `alias`, `private :m`, ... in `c` look for a method `c` has none of: the class a
    /// refinement refines, Object for a module.
    pub(crate) fn lookup_from(&self, c: ClassId, mid: Sym) -> Option<(Method, Visibility, ClassId)> {
        let k = self.refined_class(c);
        if k.is_some() && matches!(self.methods.get(&(c, mid)), Some(Method::Undef)) {
            return None;
        }
        let found = self.lookup_entry(c, mid).or_else(|| self.lookup_entry(k?, mid));
        found.or_else(|| if self.classes[k.unwrap_or(c).0 as usize].is_module { self.lookup_entry(ClassId::OBJECT, mid) } else { None })
    }

    /// `Vm::send_miss` of a site compiled for a scope with refinements: by those the scope of
    /// the frame running has now, so never cached.
    #[cold]
    #[inline(never)]
    pub(super) fn send_miss_refined(&mut self, class: ClassId, s: SendSite, base: usize) -> Method {
        let set = self.refine_set(self.cur().cref);
        let Some((m, vis, owner)) = self.lookup_refined(class, s.mid, set) else { return Method::Missing(s.mid, if s.form.vcall() { Missing::Vcall } else { Missing::NoEntry }) };
        match vis {
            Visibility::Private if !s.fcall && !self.kernel_function(class, owner, s.mid) => return Method::Missing(s.mid, Missing::Private),
            Visibility::Protected if !s.fcall => {
                let owner = self.refined_class(owner).unwrap_or(owner);
                if !self.subclass_of(self.class_of(self.ec.regs[base]), owner) {
                    return Method::Missing(s.mid, Missing::Protected);
                }
            }
            _ => {}
        }
        if set == 0 { m } else { asks_caller(self, m) }
    }

    /// What a call of `send` names: with the refinements of the frame running.
    #[inline]
    pub(super) fn send_target(&mut self, class: ClassId, name: Sym) -> Option<Method> {
        if self.refine.is_none() { self.send_lookup(class, name) } else { self.send_target_refined(class, name) }
    }

    #[cold]
    #[inline(never)]
    fn send_target_refined(&mut self, class: ClassId, name: Sym) -> Option<Method> {
        match self.refine_set(self.cur().cref) {
            0 => self.send_lookup(class, name),
            // (one that a refinement undefined is the plain one here, unlike in a call)
            set => self.lookup_refined(class, name, set).map(|e| asks_caller(self, e.0)).or_else(|| self.send_lookup(class, name)),
        }
    }

    /// `Vm::find_super` in a scope with refinements, or from a refined method: with them, but not
    /// the method running itself.
    pub(super) fn find_super_refined(&self, recv: Value, owner: ClassId, mid: Sym, place: u32) -> Option<Result<(Method, Holder)>> {
        let cref = self.cur().cref;
        let set = self.refine_set(cref);
        let refined = self.refined_class(owner);
        if set == 0 && refined.is_none() {
            return None;
        }
        // From the refined class (its refinements first), else after the owner: at the occurrence
        // of it that the method runs as.
        let k = refined.unwrap_or(owner);
        let block_class = if self.any_rebound { self.rebound_class() } else { None };
        let mut steps = self.steps(block_class.unwrap_or(self.class_of(recv)));
        if block_class.is_some() && refined.is_none() && !self.classes[owner.0 as usize].is_module && let Err(e) = self.check_super_self(recv, owner) {
            return Some(Err(e));
        }
        // (a module's method bound to an object without the module: as if it had it)
        if self.classes[k.0 as usize].is_module && !steps.iter().any(|s| s.0 == k) {
            steps.splice(0..0, [(k, false, Holder::NONE), (k, true, Holder::NONE)]);
        }
        let after = self.after_step(&steps, k, refined.is_some(), place).unwrap_or(steps.len());
        Some(match self.super_step(&steps[after..], mid, set, refined.map(|_| (owner, cref))) {
            Some((m, _, _, i)) => {
                let (k, itself, h) = steps[after + i];
                let checked = if block_class.is_some() && itself { self.check_super_self(recv, k) } else { Ok(()) };
                checked.map(|()| (if set == 0 { m } else { asks_caller(self, m) }, h))
            }
            None => Ok((Method::Missing(mid, Missing::Super), Holder::NONE)),
        })
    }

    /// Where `super` in a method of `k` (`refined`: of a refinement of it) goes on in `steps`.
    fn after_step(&self, steps: &Steps, k: ClassId, refined: bool, place: u32) -> Option<usize> {
        let own: Vec<(usize, (ClassId, Holder))> = steps.iter().enumerate().filter(|(_, s)| s.0 == k && s.1 != refined).map(|(i, s)| (i, (k, s.2))).collect();
        let places: Vec<(ClassId, Holder)> = own.iter().map(|o| o.1).collect();
        let i = own[self.place_in(&places, k, place)?].0;
        Some(if refined { i } else { i + 1 })
    }

    /// `lookup_steps` for `super`; `from`: in a method of this refinement, whose scope is this, of the
    /// class of the first step.
    fn super_step(&self, steps: &[(ClassId, bool, Holder)], mid: Sym, set: SetId, from: Option<(ClassId, Cref)>) -> Option<(Method, Visibility, ClassId, usize)> {
        let Some((running, cref)) = from else { return self.lookup_steps(steps, mid, set) };
        let (k, ..) = *steps.first()?;
        // CRuby's search_refined_method: of each scope outward the refinement that a call finds,
        // but not when it is the one running.
        let mut c = cref;
        while let Some(s) = self.scope(c) {
            let t = self.refine.as_ref()?;
            let newest = t.of(s.own, k).find(|&r| self.methods.contains_key(&(r, mid)));
            if let Some(r) = newest
                && r != running
            {
                return self.lookup_steps(&[(r, true, Holder::NONE)], mid, 0).map(|(m, v, o, _)| (m, v, o, 0));
            }
            if s.top {
                break;
            }
            c = s.outer;
        }
        self.lookup_steps(&steps[1..], mid, set).map(|(m, v, o, i)| (m, v, o, i + 1))
    }

    /// `Method#super_method`, with the refinements of the scope of the method `d`: the method, its
    /// owner, name and place.
    pub(crate) fn super_method_refined(&self, d: &MethodData, class: ClassId) -> Option<(Method, ClassId, Sym, u32)> {
        // An alias goes on from the method it was made of, by that one's name.
        let (cref, owner, mid) = match d.entry {
            Method::Func(_, owner, mid, cref) => (cref, owner, mid),
            Method::Proc(i, owner, mid) => (self.proc_data(self.bmethods[i as usize]).map_or(0, |p| p.cref), owner, mid),
            Method::Builtin(_, _, owner, mid) => (0, owner, mid),
            _ => (0, d.owner, d.mid),
        };
        let at = if owner == d.owner { d.at } else { self.mixin_time };
        let steps = self.steps(class);
        let refined = self.refined_class(owner);
        let after = self.after_step(&steps, refined.unwrap_or(owner), refined.is_some(), at)?;
        let (m, _, o, i) = self.super_step(&steps[after..], mid, self.refine_set(cref), refined.map(|_| (owner, cref)))?;
        let (k, itself, h) = steps[after + i];
        Some((m, if itself { k } else { o }, mid, HELD | h.0))
    }

    /// `Method#call` of a method found in a module: `super` in the method goes on from where it
    /// was found (a module may be there more than once).
    pub(crate) fn call_method_at(&mut self, d: MethodData, recv: Value, args: &[Value], a: &Args) -> Result {
        let holder = if d.at & HELD != 0 { Holder(d.at & !HELD) } else { Holder::NONE };
        let top = a.top();
        if !matches!(d.entry, Method::Func(..) | Method::Proc(..)) {
            return self.call_kw(d.entry, recv, args, a.blk, a.kw, top);
        }
        self.reserve(top + 1 + args.len())?;
        self.ec.regs[top] = recv;
        self.ec.regs[top + 1..top + 1 + args.len()].copy_from_slice(args);
        let to = Args { at: top, argc: args.len(), blk: a.blk, kw: a.kw, own: false };
        match d.entry {
            Method::Proc(i, owner, mid) => self.invoke_bmethod_as(i, owner, mid, to, holder),
            Method::Func(id, owner, mid, cref) => {
                self.enter_func(id, owner, mid, cref, to, 0, super::ENTRY | holder.flags())?;
                self.run()
            }
            _ => unreachable!("handled above"),
        }
    }

    /// The scope whose refinements the call of a `&:name` written in the frame running sees (0: none).
    #[inline]
    pub(super) fn pass_scope(&mut self) -> Cref { if self.refine.is_none() { 0 } else { self.pass_scope_refined() } }

    #[cold]
    #[inline(never)]
    fn pass_scope_refined(&mut self) -> Cref {
        let cref = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
        let cref = self.snapshot(cref);
        if self.refine_set(cref) == 0 { 0 } else { cref }
    }

    /// The call of a `&:name` block with the refinements of the scope it was written in; of one
    /// made by `Symbol#to_proc`, or written where there are none, with those of its caller.
    /// `plain_first`: only if there is no plain method (`inject`).
    #[cold]
    #[inline(never)]
    pub(super) fn call_refined_sym(&mut self, cref: Cref, plain_first: bool, recv: Value, name: Sym, args: &[Value], kw: bool, top: usize) -> Result {
        let internal = |f: &super::Frame| self.files[self.codes[f.func.0 as usize].file as usize].starts_with("<internal:");
        let cref = match cref {
            0 => self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0 && !internal(f)).map_or(0, |f| f.cref),
            c => c,
        };
        let class = self.class_of(recv);
        let set = if plain_first && self.lookup(class, name).is_some() { 0 } else { self.refine_set(cref) };
        let refined = self.lookup_refined(class, name, set);
        match refined.or_else(|| self.lookup_entry(class, name)) {
            // (CRuby calls a refined one that is private)
            Some((_, vis @ (Visibility::Private | Visibility::Protected), _)) if refined.is_none() => self.method_missing(recv, name, args, NO_BLOCK, kw, top, Self::missing_of(vis)),
            Some((m, ..)) => self.call_kw(m, recv, args, NO_BLOCK, kw, top),
            None => self.method_missing(recv, name, args, NO_BLOCK, kw, top, Missing::NoEntry),
        }
    }

    /// `to_s_refined` of the value in register `r` (CRuby's objtostring and anytostring).
    #[cold]
    #[inline(never)]
    pub(super) fn to_s_refined(&mut self, r: usize, top: usize) -> Result {
        let v = self.ec.regs[r];
        if self.string_bytes(v).is_some() {
            return Ok(v);
        }
        // (a Symbol's is not looked up while the plain one is the builtin)
        if matches!(v.kind(), Kind::Symbol(_)) && let Some(s) = self.to_s_fast(v) {
            return Ok(s);
        }
        let s = match self.lookup_here(self.class_of(v), TO_S) {
            Some((m, ..)) => self.call(m, v, &[], NO_BLOCK, top)?,
            None => self.method_missing(v, TO_S, &[], NO_BLOCK, false, top, Missing::NoEntry)?,
        };
        if self.string_bytes(s).is_some() {
            return Ok(s);
        }
        let text = crate::builtins::addr_to_s(self, self.ec.regs[r]);
        Ok(self.new_string(text.into_bytes()))
    }

    // --- refine, using

    /// `#<refinement:C@M>`, if `c` is one.
    pub(crate) fn refinement_inspect(&self, c: ClassId) -> Option<String> {
        let &(k, m) = self.refine.as_ref()?.info.get(&c)?;
        Some(format!("#<refinement:{}@{}>", self.class_display(k), self.class_display(m)))
    }

    /// The name of `c`; of a refinement, what it refines and where.
    pub(crate) fn class_label(&self, c: ClassId) -> String { self.class_display(c) }

    /// The class Refinement, made at the first reference or `refine`.
    pub(crate) fn refinement_class(&mut self) -> ClassId {
        let name = intern("Refinement");
        if let Some(c) = self.refinement {
            return c;
        }
        let object = &mut self.classes[ClassId::OBJECT.0 as usize].constants;
        // (a program's own constant of the name stays)
        let own = object.remove(&name);
        let c = self.new_class(ClassId::OBJECT, name, Some(ClassId::MODULE), false);
        self.refinement = Some(c);
        self.const_places.remove(&(ClassId::OBJECT, name));
        if let Some(v) = own {
            self.classes[ClassId::OBJECT.0 as usize].constants.insert(name, v);
        }
        self.def(c, "target", 0, |vm, a| {
            let Kind::Class(r) = vm.recv(&a).kind() else { unreachable!() };
            Ok(vm.refined_class(r).map_or(Value::NIL, Value::class))
        });
        self.def_private(c, "import_methods", -1, import_methods);
        for n in ["append_features", "prepend_features", "extend_object"] {
            self.methods.insert((c, intern(n)), Method::Undef);
        }
        let meta = self.classes[c.0 as usize].meta.expect("Refinement's singleton class");
        self.def(meta, "new", 0, |vm, _| {
            let class = vm.refinement_class();
            Ok(Value::class(vm.new_refinement(class)))
        });
        c
    }

    /// An anonymous module of the class Refinement.
    fn new_refinement(&mut self, class: ClassId) -> ClassId {
        self.new_module_of(class)
    }

    /// The refinement of `k` in the module `m`, made if there is none.
    fn refinement_of(&mut self, m: ClassId, k: ClassId) -> ClassId {
        let old = self.refine_mut().of_module.get(&m).cloned().unwrap_or_default();
        if let Some(r) = old.into_iter().find(|r| self.refined_class(*r) == Some(k)) {
            return r;
        }
        let class = self.refinement_class();
        let r = self.new_refinement(class);
        let t = self.refine_mut();
        t.info.insert(r, (k, m));
        t.of_module.entry(m).or_default().push(r);
        // A scope of the module's `refine` blocks finds it: the caches by set are stale.
        self.serial += 1;
        r
    }

    /// The function of a `refine` block written where the compiler did not know it (`alias`,
    /// `send`), or of a method imported: a copy that looks methods up with refinements.
    fn refined_func(&mut self, f: FuncId) -> FuncId {
        let t = self.refine_mut();
        if t.funcs.contains_key(&f.0) {
            return f;
        }
        if let Some(&c) = t.func_copies.get(&f.0) {
            return c;
        }
        if self.unit_of(f).is_none() {
            return f;
        }
        // The copy shares the Regexp literals, the `/#{x}/o` and the `END`s of the original: all of it is compiled first.
        let mut todo = vec![f];
        while let Some(f) = todo.pop() {
            if self.codes[f.0 as usize].is_deferred() {
                let _ = self.compile_deferred(f);
            }
            let home = self.home(f);
            let u = self.unit_of(home).expect("a function has its unit");
            todo.extend(crate::compile::functions_in(&u.funcs[(home.0 - u.first_func) as usize]));
        }
        let file = self.files.len() as u32;
        let (compile, units, homes) = (&mut self.compile, &self.units, &self.homes);
        let of = |f: FuncId| {
            let home = homes.get(&f.0).copied().unwrap_or(f);
            (units[units.partition_point(|u| u.first_func <= home.0) - 1], home)
        };
        let unit: &'static _ = Box::leak(Box::new(crate::compile::refined_copy(compile, &of, f, file)));
        self.add_unit(unit);
        self.refine_mut().func_copies.insert(f.0, unit.main);
        if self.r2k_funcs.contains(&f.0) {
            self.r2k_funcs.insert(unit.main.0);
        }
        unit.main
    }

    /// The sets of a scope that has `own` and `set`, after `using m`.
    fn sets_using(&mut self, m: ClassId, own: SetId, set: SetId) -> Result<(SetId, SetId)> {
        if self.refined_class(m).is_some() {
            // (CRuby walks a refinement's superclasses: the class it refines)
            return err(ClassId::TYPE_ERROR, "wrong argument type Class (expected Module)");
        }
        // The refinements of what `m` includes first, so that its own are found first.
        let mut used = Vec::new();
        for k in self.ancestors(m).into_iter().rev() {
            used.extend(self.refine_mut().of_module.get(&k).into_iter().flatten());
        }
        let t = self.refine_mut();
        let (mut own, mut set) = (t.sets[own as usize].clone(), t.sets[set as usize].clone());
        for r in used {
            let l = Layer::Used(t.info[&r].0, r);
            let has = own.iter().any(|&x| x == l || matches!(x, Layer::Of(m) if t.info[&r].1 == m));
            if !has {
                own.insert(0, l);
                set.retain(|&x| x != l);
                set.insert(0, l);
            }
        }
        Ok((t.set_id(own), t.set_id(set)))
    }

    /// `using m` from the Ruby frame that called the builtin running.
    fn using(&mut self, m: ClassId) -> Result<()> {
        let i = self.ec.frames.iter().rposition(|f| f.flags & BUILTIN == 0).expect("using is called from Ruby code");
        let (func, mut cref) = (self.ec.frames[i].func, self.ec.frames[i].cref);
        if !self.refine_mut().funcs.contains_key(&func.0) {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "using under another name from code that does not name it");
        }
        let s = self.scope_or_plain(cref);
        if !s.cell {
            cref = self.dup_scope(cref, Scope { cell: true, ..s });
            self.ec.frames[i].cref = cref;
        }
        let (own, set) = self.sets_using(m, s.own, s.set)?;
        let s = Scope { cell: true, ..s };
        self.refine_mut().scopes.insert(cref, Scope { own, set, ..s });
        Ok(())
    }

    /// The refinements that the scopes from the caller's outward have, each scope's by the
    /// class refined.
    fn used_refinements(&self) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut cref = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
        let Some(t) = self.refine.as_ref() else { return out };
        while let Some(s) = t.scopes.get(&cref) {
            let own: Vec<ClassId> = t.sets[s.own as usize]
                .iter()
                .flat_map(|l| match l {
                    &Layer::Used(_, r) => vec![r],
                    Layer::Of(m) => t.of_module.get(m).map_or(Vec::new(), |v| v.iter().rev().copied().collect()),
                })
                .collect();
            let mut classes: Vec<ClassId> = Vec::new();
            for r in own.iter().rev() {
                let k = t.info[r].0;
                if !classes.contains(&k) {
                    classes.push(k);
                }
            }
            for k in classes {
                out.extend(own.iter().filter(|r| t.info[r].0 == k));
            }
            if s.top {
                break;
            }
            cref = s.outer;
        }
        out
    }

    /// What a refinement refines may be the singleton class of an object: it lives as long.
    pub(super) fn refined_targets(&self) -> impl Iterator<Item = ClassId> + '_ { self.refine.iter().flat_map(|t| t.info.values().map(|i| i.0)) }
}

/// A builtin that looks a method up itself, called from a scope with refinements: the one that
/// does it with those of its caller.  (`send`: `Vm::send_target`.)
fn asks_caller(vm: &Vm, m: Method) -> Method {
    let asking = |mid: Sym| vm.refine.as_ref().is_some_and(|t| t.asking.contains(&mid));
    let (n, owner, mid) = match m {
        Method::Builtin(_, n, owner, mid) if asking(mid) => (n, owner, mid),
        // (in Ruby here)
        Method::Func(_, owner, mid, _) if asking(mid) && matches!(mid.name().as_str(), "inject" | "reduce") && !vm.user_defined(owner, mid) => return Method::Builtin(inject, -1, owner, mid),
        _ => return m,
    };
    let name = mid.name();
    let f: Builtin = match (owner, name.as_str()) {
        (ClassId::KERNEL, "public_send") => |vm, a| send(vm, a, false),
        (ClassId::KERNEL, "respond_to?") => respond_to,
        (ClassId::KERNEL, "method") => |vm, a| method(vm, a, false),
        (ClassId::MODULE, "instance_method") => |vm, a| method(vm, a, true),
        _ => return m,
    };
    Method::Builtin(f, n, owner, mid)
}

/// The builtin that `asks_caller` replaced.
fn plain(vm: &mut Vm, a: Args, owner: ClassId, name: &str) -> Result {
    match vm.methods.get(&(owner, intern(name))) {
        Some(&Method::Builtin(f, ..)) => f(vm, a),
        Some(&m) => {
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            vm.call_kw(m, vm.recv(&a), &args, a.blk, a.kw, a.top())
        }
        None => err(ClassId::NO_METHOD_ERROR, format!("undefined method '{name}'")),
    }
}

pub(crate) fn send(vm: &mut Vm, a: Args, private: bool) -> Result {
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "no method name given");
    }
    let name = vm.name_arg(&a, 0)?;
    let recv = vm.recv(&a);
    let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
    let (set, class) = (vm.caller_set(), vm.class_of(recv));
    match vm.lookup_refined(class, name, set).or_else(|| vm.lookup_entry(class, name)) {
        Some((_, vis, _)) if !private && vis != Visibility::Public => vm.method_missing(recv, name, &args, a.blk, a.kw, a.top(), Vm::missing_of(vis)),
        Some((m, ..)) => vm.call_kw(asks_caller(vm, m), recv, &args, a.blk, a.kw, a.top()),
        None => vm.method_missing(recv, name, &args, a.blk, a.kw, a.top(), Missing::NoEntry),
    }
}

/// `inject([init,] :name)`: a name the value has no method of is looked up with the caller's
/// refinements (CRuby's rb_funcallv_public); a String always is (rb_f_send).
fn inject(vm: &mut Vm, a: Args) -> Result {
    let recv = vm.recv(&a);
    let mid = vm.cur().method.1;
    // (one frame in a backtrace, not this one and that of the method in Ruby)
    if let Some(f) = vm.ec.frames.last_mut() {
        f.home = super::HIDDEN;
    }
    let Some(m) = vm.lookup(vm.class_of(recv), mid) else { unreachable!("inject called a method that is not there") };
    let mut args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    if a.blk == NO_BLOCK && (1..=2).contains(&a.argc) {
        let name = args[a.argc - 1];
        let symbol = matches!(name.kind(), Kind::Symbol(_));
        if symbol || vm.string_bytes(name).is_some() {
            let op = vm.name_arg(&a, a.argc - 1)?;
            let h = vm.push_passed_block(Value::symbol(op))?;
            vm.ec.blocks[h as usize].home = symbol as u64;
            args.pop();
            let v = vm.call(m, recv, &args, h, a.top());
            vm.ec.blocks.truncate(h as usize);
            return v;
        }
    }
    vm.call_kw(m, recv, &args, a.blk, a.kw, a.top())
}

fn respond_to(vm: &mut Vm, a: Args) -> Result {
    if (1..=2).contains(&a.argc) {
        let name = vm.name_arg(&a, 0)?;
        let all = a.argc == 2 && vm.arg(&a, 1).truthy();
        if let Some((_, vis, owner)) = vm.lookup_here(vm.class_of(vm.recv(&a)), name)
            && vm.refined_class(owner).is_some()
        {
            if all || vis == Visibility::Public {
                return Ok(Value::TRUE);
            }
            // (a refined method that is not visible hides the class's)
            return match vm.lookup(vm.class_of(vm.recv(&a)), intern("respond_to_missing?")) {
                Some(m) => Ok(Value::bool(vm.call(m, vm.recv(&a), &[Value::symbol(name), Value::bool(all)], NO_BLOCK, a.top())?.truthy())),
                None => Ok(Value::FALSE),
            };
        }
    }
    plain(vm, a, ClassId::KERNEL, "respond_to?")
}

/// `Kernel#method`, `Module#instance_method` (`of_class`).
fn method(vm: &mut Vm, a: Args, of_class: bool) -> Result {
    if a.argc == 1 {
        let mid = vm.name_arg(&a, 0)?;
        let recv = vm.recv(&a);
        let c = match recv.kind() {
            Kind::Class(c) if of_class => c,
            _ => vm.class_of(recv),
        };
        if let Some((entry, _, owner)) = vm.lookup_here(c, mid)
            && vm.refined_class(owner).is_some()
        {
            let data = MethodData { recv: if of_class { Value::UNDEF } else { recv }, entry, owner, mid, from: c, at: vm.first_place(c, owner) };
            return Ok(vm.new_method(if of_class { ClassId::UNBOUND_METHOD } else { ClassId::METHOD }, data));
        }
    }
    if of_class { plain(vm, a, ClassId::MODULE, "instance_method") } else { plain(vm, a, ClassId::KERNEL, "method") }
}

fn module_arg(vm: &Vm, v: Value) -> Result<ClassId> {
    match v.kind() {
        Kind::Class(m) if vm.classes[m.0 as usize].is_module => Ok(m),
        _ => err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Module)", crate::builtins::operand_name(vm, v))),
    }
}

/// `Module#refine(c) { }`.
fn refine(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(m) = vm.recv(&a).kind() else { unreachable!() };
    if a.blk == NO_BLOCK {
        return err(ClassId::ARGUMENT_ERROR, "no block given");
    }
    let br = vm.ec.blocks[a.blk as usize];
    if br.brk != a.blk || br.sym.is_some() || br.lambda {
        return err(ClassId::ARGUMENT_ERROR, "can't pass a Proc as a block to Module#refine");
    }
    let Kind::Class(k) = vm.arg(&a, 0).kind() else {
        return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Class or Module)", vm.class_name(vm.real_class(vm.class_of(vm.arg(&a, 0))))));
    };
    vm.check_class_frozen(m)?;
    let r = vm.refinement_of(m, k);
    let func = vm.refined_func(br.func);
    // The scope of the block: as `class_eval`'s, with the refinements of the module.
    let lexical = vm.snapshot(br.cref);
    let e = vm.eval_scope(r, lexical);
    let t = vm.refine_mut();
    let own = t.set_id(vec![Layer::Of(m)]);
    let around = t.scopes.get(&lexical).map_or(0, |s| s.set);
    let set = t.join(own, around);
    t.scopes.entry(e).or_insert(Scope { own, set, cell: false, top: false, in_proc: false, outer: lexical, lexical: Some(lexical) });
    let cref = if vm.has_using(func) { vm.dup_scope(e, Scope { cell: true, ..vm.scope_or_plain(e) }) } else { e };
    let h = vm.ec.blocks.len() as Blk;
    vm.ec.push_block(BlockRef { func, self_v: Value::class(r), cref, ..br });
    let v = vm.invoke_block(h, &[], false, NO_BLOCK, a.top());
    vm.ec.blocks.truncate(h as usize);
    // `private` in the block lasts as long as it.
    let scope = EVAL_SCOPE | cref as u64;
    vm.default_visibility.retain(|e| e.0 != scope);
    v?;
    Ok(Value::class(r))
}

/// `main.using(m)`.
fn main_using(vm: &mut Vm, a: Args) -> Result {
    let frames = &vm.ec.frames;
    let i = frames.iter().rposition(|f| f.flags & BUILTIN == 0).expect("using is called from Ruby code");
    // (called by another builtin, as `method(:using).call`)
    let by_builtin = frames[i + 1..frames.len() - 1].iter().any(|f| !matches!(f.method.1.name().as_str(), "send" | "__send__" | "public_send"));
    if frames[i].method().is_some() || by_builtin || !vm.is_top_scope(frames[i].cref) {
        return err(ClassId::RUNTIME_ERROR, "main.using is permitted only at toplevel");
    }
    let m = module_arg(vm, vm.arg(&a, 0))?;
    ignored_block(vm, &a, m, "main.")?;
    not_in_proc(vm, "main.")?;
    vm.using(m)?;
    Ok(vm.recv(&a))
}

/// `Module#using(m)`.
fn module_using(vm: &mut Vm, a: Args) -> Result {
    let f = *vm.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).expect("using is called from Ruby code");
    if f.method().is_some() {
        return err(ClassId::RUNTIME_ERROR, "Module#using is not permitted in methods");
    }
    if vm.ec.regs[f.base as usize] != vm.recv(&a) {
        return err(ClassId::RUNTIME_ERROR, "Module#using is not called on self");
    }
    let m = module_arg(vm, vm.arg(&a, 0))?;
    ignored_block(vm, &a, m, "Module#")?;
    not_in_proc(vm, "Module#")?;
    vm.using(m)?;
    Ok(vm.recv(&a))
}

/// The body of a `Proc#refined` keeps the refinements it was given.
fn not_in_proc(vm: &Vm, what: &str) -> Result<()> {
    let cref = vm.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
    if vm.scope(cref).is_some_and(|s| s.in_proc) {
        return err(ClassId::RUNTIME_ERROR, format!("{what}using is not permitted in a proc with refinements"));
    }
    Ok(())
}

/// `Proc#refined(m, ...)`: a copy of the Proc whose body runs with the refinements of the modules.
fn proc_refined(vm: &mut Vm, a: Args) -> Result {
    if a.argc == 0 {
        return Ok(vm.recv(&a));
    }
    let p = vm.proc_data(vm.recv(&a)).expect("a Proc");
    if p.sym.is_some() || p.func == super::NO_FUNC || vm.unit_of(p.func).is_none_or(|u| u.file == crate::compile::PRELUDE || u.path.starts_with("<internal:")) {
        return err(ClassId::ARGUMENT_ERROR, "can't apply refinements to a Proc without a Ruby block");
    }
    let mut modules = Vec::new();
    for i in 0..a.argc {
        modules.push(module_arg(vm, vm.arg(&a, i))?);
    }
    let func = vm.refined_func(p.func);
    let s = vm.scope_or_plain(p.cref);
    let (mut own, mut set) = (s.own, s.set);
    for m in modules {
        (own, set) = vm.sets_using(m, own, set)?;
    }
    let cref = vm.with_sets(p.cref, own, set, true);
    vm.refine_mut().procs.insert((func.0, cref), p.cref);
    // (nothing above allocated in the heap: `p` holds)
    let copy = vm.new_proc(ProcData { func, cref, ..p });
    let class = vm.class_of(vm.recv(&a));
    if class != ClassId::PROC {
        let class = vm.real_class(class);
        vm.heap.set_class(copy, class);
    }
    Ok(copy)
}

fn ignored_block(vm: &mut Vm, a: &Args, m: ClassId, what: &str) -> Result<()> {
    if a.blk == NO_BLOCK {
        return Ok(());
    }
    let anon = if vm.class_name(m).is_empty() { ", maybe for Module.new" } else { "" };
    vm.rb_warn(&format!("{what}using doesn't call the given block{anon}."), a.top())
}

/// `Refinement#import_methods(m, ...)`: copies of the methods of the modules, which see the
/// refinements of the `refine` block.
fn import_methods(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(r) = vm.recv(&a).kind() else { unreachable!() };
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    let mut modules = Vec::new();
    for i in 0..a.argc {
        let m = module_arg(vm, vm.arg(&a, i))?;
        modules.push(m);
        if vm.ancestors(m).len() > 1 {
            vm.rb_warn(&format!("{} has ancestors, but Refinement#import_methods doesn't import their methods", vm.class_display(m)), a.top())?;
        }
    }
    // The refinements of the module of the `refine` block, as they are now (not the scopes around).
    let here = vm.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
    let own = vm.scope_or_plain(here).own;
    let t = vm.refine_mut();
    let fixed: Vec<Layer> = t.sets[own as usize]
        .iter()
        .flat_map(|l| match *l {
            Layer::Of(m) => t.of_module.get(&m).into_iter().flatten().map(|&r| Layer::Used(t.info[&r].0, r)).collect(),
            l => vec![l],
        })
        .collect();
    let own = t.set_id(fixed);
    for m in modules {
        vm.load_core_of(m, a.top())?;
        let mut all: Vec<(Sym, Method)> = vm.methods.iter().filter(|(k, _)| k.0 == m).map(|(k, &e)| (k.1, e)).collect();
        all.sort_by_key(|e| e.0.0);
        for (mid, e) in all {
            let vis = vm.visibility.get(&(m, mid)).copied().unwrap_or(Visibility::Public);
            let written = |vm: &Vm, f: FuncId| vm.unit_of(f).is_some_and(|u| u.file != crate::compile::PRELUDE && !u.path.starts_with("<internal:"));
            match e {
                Method::Func(f, _, name, cref) if written(vm, f) => {
                    let f = vm.refined_func(f);
                    let around = vm.scope(cref).filter(|s| !s.top).map_or(0, |s| s.outer);
                    let around = vm.refine_set(around);
                    let set = vm.refine_mut().join(own, around);
                    let cref = vm.with_sets(cref, own, set, false);
                    vm.set_method(r, mid, Method::Func(f, r, name, cref), vis);
                }
                _ => return err(ClassId::ARGUMENT_ERROR, format!("Can't import method which is not defined with Ruby code: {}#{}", vm.class_display(m), mid.name())),
            }
        }
    }
    Ok(vm.recv(&a))
}

pub fn define(vm: &mut Vm) {
    let module = ClassId::MODULE;
    vm.def_private(module, "refine", 1, refine);
    vm.def_private(module, "using", 1, module_using);
    vm.def(module, "refinements", 0, |vm, a| {
        let Kind::Class(m) = vm.recv(&a).kind() else { unreachable!() };
        let all = vm.refine.as_ref().and_then(|t| t.of_module.get(&m)).into_iter().flatten().map(|&r| Value::class(r)).collect();
        Ok(vm.new_array(all))
    });
    vm.methods.insert((ClassId::CLASS, intern("refine")), Method::Undef);
    vm.def(ClassId::PROC, "refined", -1, proc_refined);
    let meta = vm.classes[module.0 as usize].meta.expect("Module's singleton class");
    vm.def(meta, "used_modules", 0, |vm, _| {
        let mut all: Vec<Value> = Vec::new();
        for r in vm.used_refinements() {
            let m = Value::class(vm.refine.as_ref().expect("a refinement").info[&r].1);
            if !all.contains(&m) {
                all.push(m);
            }
        }
        Ok(vm.new_array(all))
    });
    vm.def(meta, "used_refinements", 0, |vm, _| {
        let all = vm.used_refinements().into_iter().map(Value::class).collect();
        Ok(vm.new_array(all))
    });
    let main = vm.singleton_class(vm.main).expect("main's singleton class");
    vm.def_private(main, "using", 1, main_using);
}
