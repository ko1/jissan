//! Releasing the singleton classes of dead objects (docs/gc.md "Singleton classes").
//!
//! A collection that sweeps treats the singleton class of an object (and the singleton classes
//! above it: its family) as weak: its constants, instance and class variables and the Procs of
//! its `define_method`s are traced only once something live names a class of the family, and
//! the families nothing names are released, their slots reused.

use super::{Class, Cref, Ctx, Method, NO_CLASS, Vm};
use crate::heap::{ClassRefs, Collector, Pending};
use crate::value::{ClassId, Value};

/// A collection sweeps once as many singleton classes were made since the last sweep as it
/// left (at least this many; under `GARUBY_GC_STRESS`, at least one).
pub(super) const SWEEP_MIN: usize = 64;
/// Not in a family.
pub(super) const NONE: u32 = u32::MAX;

/// Sets the marks (`Collector::class_marks`) of the classes a value outside the heap's values
/// names by `ClassId`: an object's class, the method and lexical scope of a frame or a Proc, ...
struct Marker<'a> {
    crefs: &'a [(ClassId, Cref)],
    eval_scopes: &'a std::collections::HashMap<Cref, ClassId>,
    bmethod_owners: &'a [ClassId],
    /// The scopes whose chain is marked already.
    cref_done: Vec<bool>,
}

fn mark(marks: &mut [bool], c: ClassId) {
    if let Some(m) = marks.get_mut(c.0 as usize) {
        *m = true;
    }
}

impl Marker<'_> {
    fn cref(&mut self, marks: &mut [bool], mut cref: Cref) {
        while !self.cref_done[cref as usize] {
            self.cref_done[cref as usize] = true;
            let (k, outer) = self.crefs[cref as usize];
            mark(marks, k);
            if let Some(&t) = self.eval_scopes.get(&cref) {
                mark(marks, t);
            }
            cref = outer;
        }
    }

    fn method(&mut self, marks: &mut [bool], m: &Method) {
        match *m {
            Method::Func(_, owner, _, cref) => {
                mark(marks, owner);
                self.cref(marks, cref);
            }
            Method::Builtin(_, _, owner, _) => mark(marks, owner),
            Method::Proc(i, owner, _) => {
                mark(marks, owner);
                mark(marks, self.bmethod_owners[i as usize]);
            }
            _ => {}
        }
    }

    fn named(&mut self, marks: &mut [bool], m: Option<(ClassId, crate::insn::Sym)>) {
        if let Some((owner, _)) = m {
            mark(marks, owner);
        }
    }

    /// An object of `class` with `refs` (`Collector::class_refs`, `Pending::class_refs`).
    fn object(&mut self, marks: &mut [bool], class: ClassId, refs: ClassRefs) {
        mark(marks, class);
        match refs {
            ClassRefs::Proc(p) => {
                self.named(marks, p.method);
                mark(marks, p.self_class);
                mark(marks, super::holder_of(p.place));
                self.cref(marks, p.cref);
            }
            ClassRefs::Binding(b) => {
                self.named(marks, b.method);
                self.cref(marks, b.cref);
            }
            ClassRefs::Method(m) => {
                mark(marks, m.owner);
                mark(marks, m.from);
                self.method(marks, &m.entry);
            }
            ClassRefs::Exception(e) => e.backtrace.iter().for_each(|p| self.named(marks, p.method)),
            ClassRefs::None => {}
        }
    }

    fn ctx(&mut self, marks: &mut [bool], ec: &Ctx) {
        for f in &ec.frames {
            mark(marks, f.method.0);
            self.cref(marks, f.cref);
        }
        for b in &ec.blocks {
            mark(marks, b.method.0);
            mark(marks, b.self_class);
            mark(marks, super::holder_of(b.place));
            self.cref(marks, b.cref);
        }
    }
}

impl Vm<'_> {
    /// For each class, the singleton class of an object whose family it is in (itself, or the
    /// class its singleton class chain is attached to), or `NONE`.
    pub(super) fn sclass_families(&self) -> Vec<u32> {
        let object_sclass = |k: &Class| k.is_singleton && k.attached.is_none() && !k.is_free();
        self.classes
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let (mut i, mut k) = (i, k);
                while let (true, Some(a)) = (k.is_singleton, k.attached) {
                    (i, k) = (a.0 as usize, &self.classes[a.0 as usize]);
                }
                if object_sclass(k) { i as u32 } else { NONE }
            })
            .collect()
    }

    /// The end of a collection that sweeps: with the fibers (`Fibers::trace`), traces each
    /// family once a class of it is marked, until a pass reaches nothing more; releases the
    /// families left.  Whether a fiber was released.
    pub(super) fn trace_weak(&mut self, c: &mut Collector, class: ClassId, pending: &dyn Pending, family: &[u32]) -> bool {
        let mut marker = Marker { crefs: &self.crefs, eval_scopes: &self.eval_scopes, bmethod_owners: &self.bmethod_owners, cref_done: vec![false; self.crefs.len()] };
        let mut marks = std::mem::take(&mut c.class_marks);
        // What names a class outside the heap's values: the object being allocated, the frames
        // and blocks of every context, and the method entries of the other classes (an entry
        // copied by `define_method` / `alias_method` keeps its owner and lexical scope).
        marker.object(&mut marks, class, pending.class_refs());
        marker.ctx(&mut marks, &self.ec);
        self.refined_targets().for_each(|k| mark(&mut marks, k));
        for ec in self.fibers.contexts() {
            marker.ctx(&mut marks, ec);
        }
        for (&(k, _), m) in &self.methods {
            if family[k.0 as usize] == NONE {
                marker.method(&mut marks, m);
            }
        }
        c.class_marks = marks;
        let mut traced = self.fibers.trace_roots(c);
        let mut live = vec![false; self.classes.len()];
        let mut scanned = None;
        loop {
            c.drain();
            if self.weak.as_mut().is_some_and(|w| w.trace_reached(c)) || self.fibers.trace_reached(c, &mut traced) {
                continue;
            }
            let mut marks = std::mem::take(&mut c.class_marks);
            scanned = Some(c.each_copied(scanned, |v| marker.object(&mut marks, c.class(v), c.class_refs(v))));
            // The families a mark reaches now.
            let mut newly = vec![false; self.classes.len()];
            let mut more = false;
            for (i, &r) in family.iter().enumerate() {
                if r != NONE && marks[i] && !live[r as usize] {
                    live[r as usize] = true;
                    newly[r as usize] = true;
                    more = true;
                }
            }
            if !more {
                c.class_marks = marks;
                break;
            }
            for (&(k, _), m) in &self.methods {
                if family[k.0 as usize] != NONE && newly[family[k.0 as usize] as usize] {
                    marker.method(&mut marks, m);
                }
            }
            c.class_marks = marks;
            for (i, k) in self.classes.iter_mut().enumerate() {
                if family[i] != NONE && newly[family[i] as usize] {
                    for v in k.constants.values_mut() {
                        c.forward(v);
                    }
                    for (_, v) in k.ivars.iter_mut().chain(k.cvars.iter_mut()) {
                        c.forward(v);
                    }
                }
            }
            for (v, &o) in self.bmethods.iter_mut().zip(&self.bmethod_owners) {
                if family.get(o.0 as usize).is_some_and(|&r| r != NONE && newly[r as usize]) {
                    c.forward(v);
                }
            }
        }
        c.class_marks = Vec::new();
        let freed = self.fibers.release(&traced);
        self.release_families(family, &live);
        freed
    }

    /// Releases the classes of the families not `live`: their slots, their method entries,
    /// the `define_method` Procs that only they hold.
    fn release_families(&mut self, family: &[u32], live: &[bool]) {
        let dead: Vec<bool> = family.iter().map(|&r| r != NONE && !live[r as usize]).collect();
        let is_dead = |k: ClassId| dead.get(k.0 as usize).copied().unwrap_or(false);
        let mut left = 0;
        let mut any = false;
        for (i, &r) in family.iter().enumerate() {
            if r == i as u32 {
                if dead[i] {
                    any = true;
                } else {
                    left += 1;
                }
            }
        }
        self.sclass_made = 0;
        self.sclass_live = left;
        if !any {
            return;
        }
        for (i, &d) in dead.iter().enumerate() {
            if d {
                self.classes[i] = Class::released();
                self.free_classes.push(ClassId(i as u32));
            }
        }
        self.methods.retain(|&(k, _), _| !is_dead(k));
        self.visibility.retain(|&(k, _), _| !is_dead(k));
        self.user_defs.retain(|&(k, _), _| !is_dead(k));
        self.attr_locs.retain(|&(k, _), _| !is_dead(k));
        self.const_places.retain(|&(k, _), _| !is_dead(k));
        self.autoloads.release(&is_dead);
        self.mixin_times.retain(|&(k, ..), _| !is_dead(k));
        // A string scope keeps the receiver's class (`Module.nesting`): not the next one's.
        // The other scope indexes are by (class, outer scope) only, so they hold for the next.
        self.string_index.retain(|&(k, _, _), _| !is_dead(k));
        for (i, o) in self.bmethod_owners.iter_mut().enumerate() {
            if is_dead(*o) {
                *o = NO_CLASS;
                self.bmethods[i] = Value::NIL;
                self.bmethod_free.push(i as u32);
            }
        }
        // The inline caches, `send_cache` and the constant caches may name a released id.
        self.serial += 1;
        // So may machine code: its calls of a released class's methods, its `self`'s class.
        if self.jit.has_bodies() {
            self.jit_classes_released(&is_dead);
        }
        super::const_changed();
    }
}
