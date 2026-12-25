//! What the collector lets go: finalizers, `ObjectSpace::WeakMap` and `WeakKeyMap` (objspace.rb has their methods;
//! docs/gc.md "Weak references").
//!
//! A map's entries are here, not in its object, which has their index: the collector asks after everything else is
//! traced which keys and values were reached.  The values of a WeakKeyMap are held by the map (as CRuby's).  A key is found
//! by a number: its identity (WeakMap), or what its `hash` gave (WeakKeyMap; objspace.rb compares with `eql?`).
#![forbid(unsafe_code)]

use super::*;
use crate::io::class_named;
use crate::heap::Collector;
use std::collections::VecDeque;

struct Map {
    owner: Value,
    /// A WeakKeyMap.
    keys_only: bool,
    /// In the order they were set (None: deleted), and where those of a number are.
    entries: Vec<Option<(u64, Value, Value)>>,
    index: crate::insn::FxMap<u64, Vec<u32>>,
    live: usize,
    /// The collection running has reached the owner.
    reached: bool,
}

impl Map {
    fn find(&self, n: u64, k: Value) -> Option<usize> { self.index.get(&n)?.iter().map(|&i| i as usize).find(|&i| self.entries[i].is_some_and(|e| e.1 == k)) }

    fn set(&mut self, n: u64, k: Value, v: Value) {
        if let Some(i) = self.find(n, k) {
            self.entries[i] = Some((n, k, v));
            return;
        }
        if self.entries.len() > 16 && self.entries.len() > 2 * self.live {
            self.pack();
        }
        self.index.entry(n).or_default().push(self.entries.len() as u32);
        self.entries.push(Some((n, k, v)));
        self.live += 1;
    }

    fn delete(&mut self, n: u64, k: Value) -> Option<Value> {
        let i = self.find(n, k)?;
        let e = self.entries[i].take()?;
        self.live -= 1;
        self.unlist(n, i);
        Some(e.2)
    }

    fn unlist(&mut self, n: u64, i: usize) {
        if let Some(l) = self.index.get_mut(&n) {
            l.retain(|&x| x as usize != i);
            if l.is_empty() {
                self.index.remove(&n);
            }
        }
    }

    fn pack(&mut self) {
        self.entries.retain(|e| e.is_some());
        self.index.clear();
        for (i, e) in self.entries.iter().enumerate() {
            self.index.entry(e.expect("those left").0).or_default().push(i as u32);
        }
    }
}

struct Final {
    obj: Value,
    callable: Value,
    /// Its `object_id`.
    id: Value,
}

#[derive(Default)]
pub(crate) struct Weak {
    maps: Vec<Option<Map>>,
    finals: Vec<Final>,
    /// Their objects died: (what to call, the id).
    due: VecDeque<(Value, Value)>,
    /// One runs: what dies meanwhile is called after it, not in it.
    running: bool,
}

impl Weak {
    /// The first step of a collection: what is held in any case.
    pub(super) fn trace_roots(&mut self, c: &mut Collector) {
        for f in &mut self.finals {
            c.forward(&mut f.callable);
            c.forward(&mut f.id);
        }
        self.due.iter_mut().for_each(|d| {
            c.forward(&mut d.0);
            c.forward(&mut d.1);
        });
        self.maps.iter_mut().flatten().for_each(|m| m.reached = false);
    }

    /// A pass, after a drain: what the maps hold whose objects have been reached.  Whether there was one.
    pub(super) fn trace_reached(&mut self, c: &mut Collector) -> bool {
        let mut more = false;
        for m in self.maps.iter_mut().flatten().filter(|m| !m.reached) {
            if !c.reached(m.owner) {
                continue;
            }
            (m.reached, more) = (true, true);
            for (_, k, v) in m.entries.iter_mut().flatten() {
                // (a class lives as if it were held)
                if !k.is_object() {
                    c.forward(k);
                }
                if m.keys_only || !v.is_object() {
                    c.forward(v);
                }
            }
        }
        more
    }

    /// The last step: what was not reached is let go.
    pub(super) fn finish(&mut self, c: &mut Collector) {
        for slot in &mut self.maps {
            let Some(m) = slot else { continue };
            if !m.reached {
                *slot = None;
                continue;
            }
            c.forward(&mut m.owner);
            for i in 0..m.entries.len() {
                let Some((n, k, v)) = &mut m.entries[i] else { continue };
                let lives = |v: Value| !v.is_object() || c.reached(v);
                if lives(*k) && (m.keys_only || lives(*v)) {
                    if k.is_object() {
                        c.forward(k);
                    }
                    if !m.keys_only && v.is_object() {
                        c.forward(v);
                    }
                } else {
                    let n = *n;
                    m.entries[i] = None;
                    m.live -= 1;
                    m.unlist(n, i);
                }
            }
        }
        let due = &mut self.due;
        self.finals.retain_mut(|f| {
            let lives = c.reached(f.obj);
            if lives {
                c.forward(&mut f.obj);
            } else {
                due.push_back((f.callable, f.id));
            }
            lives
        });
        if self.is_due() {
            crate::interrupt::poke();
        }
    }

    pub(super) fn is_due(&self) -> bool { !self.due.is_empty() && !self.running }
}

impl Vm<'_> {
    /// Finalizers whose objects died, at a check.
    #[cold]
    #[inline(never)]
    pub(crate) fn run_finalizers(&mut self, top: usize) -> Result<()> {
        while let Some(w) = self.weak.as_mut().filter(|w| w.is_due()) {
            let (f, id) = w.due.pop_front().expect("one is due");
            w.running = true;
            // (as before a handler: handover.rs `every_order_shows_the_tick`)
            crate::interrupt::show_tick();
            let r = self.finalizing(|vm| vm.run_finalizer(f, id, top));
            self.weak().running = false;
            // (what was sent meanwhile)
            self.int_again();
            r?;
        }
        Ok(())
    }

    fn run_finalizer(&mut self, f: Value, id: Value, top: usize) -> Result<()> {
        let space = self.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("ObjectSpace")).copied().expect("a finalizer was defined with it");
        self.send(space, intern("__finalize"), &[f, id], top).map(|_| ())
    }

    /// At the end of the program: all that are left.
    pub(super) fn finalizers_at_end(&mut self) {
        while self.weak.is_some() {
            let w = self.weak.as_mut().expect("there");
            if let Some((f, id)) = w.due.pop_front() {
                let _ = self.run_finalizer(f, id, 0);
            } else if !w.finals.is_empty() {
                let f = w.finals.remove(0);
                w.due.push_back((f.callable, f.id));
            } else {
                return;
            }
        }
    }

    fn weak(&mut self) -> &mut Weak { self.weak.get_or_insert_default() }

    /// The number of a key of a WeakMap.
    fn weak_number(&self, k: Value) -> u64 { if k.is_object() { self.heap.identity(k) as u64 } else { k.raw() } }

    /// It may have finalizers: the mark saves the look through all of them.
    fn finalized(&self, v: Value) -> bool { self.weak.as_ref().is_some_and(|w| !w.finals.is_empty()) && self.get_ivar(v, intern("__finalized")) != Value::NIL }

    /// `dup` and `clone`: the copy has the finalizers of its original.
    pub(crate) fn copy_finalizers(&mut self, from: Value, to: Value) {
        if !self.finalized(from) {
            return;
        }
        // (its `object_id`, made here: `new_integer_i128` may collect, and `to` is no root)
        let id = Value::fixnum(8 * self.heap.identity(to) as i64).expect("an identity is small");
        let w = self.weak();
        let new: Vec<Final> = w.finals.iter().filter(|f| f.obj == from).map(|f| Final { obj: to, callable: f.callable, id }).collect();
        w.finals.extend(new);
    }
}

/// The natives of objspace.rb.
pub(crate) fn define(vm: &mut Vm) {
    let k = ClassId::KERNEL;
    // __finalizer(obj, its id, callable or nil): adds one; nil: drops those of `obj`.
    vm.def_private(k, "__finalizer", 3, |vm, a| {
        let (obj, id, callable) = (vm.arg(&a, 0), vm.arg(&a, 1), vm.arg(&a, 2));
        if callable == Value::NIL {
            if vm.finalized(obj) {
                vm.weak().finals.retain(|f| f.obj != obj);
            }
        } else {
            vm.weak().finals.push(Final { obj, callable, id });
            // (`dup` of a String without instance variables copies the bytes only: one that has a finalizer has one)
            vm.set_ivar_unchecked(obj, intern("__finalized"), Value::TRUE)?;
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__finalizers", 1, |vm, a| {
        let obj = vm.arg(&a, 0);
        if !vm.finalized(obj) {
            return Ok(vm.new_array(Vec::new()));
        }
        let l = vm.weak().finals.iter().filter(|f| f.obj == obj).map(|f| f.callable).collect();
        Ok(vm.new_array(l))
    });
    /// The entries of the map `a`'s first argument is, made at its first use.  The index in its instance variable is another's
    /// if it was copied with it.
    fn map<'a>(vm: &'a mut Vm, a: &Args) -> Result<&'a mut Map> {
        let owner = vm.arg(a, 0);
        let i = vm.get_ivar(owner, intern("__weak"));
        let own = |w: &Weak, i: usize| w.maps.get(i).is_some_and(|m| m.as_ref().is_some_and(|m| m.owner == owner));
        if i.is_fixnum() && own(vm.weak(), i.as_fixnum() as usize) {
            return Ok(vm.weak().maps[i.as_fixnum() as usize].as_mut().expect("its own"));
        }
        let space = class_named(vm, "ObjectSpace");
        let keyed = crate::builtins::const_class(vm, space, "WeakKeyMap");
        let keys_only = keyed.is_some_and(|k| vm.subclass_of(vm.heap.class(owner), k));
        let w = vm.weak();
        let i = w.maps.iter().position(|m| m.is_none()).unwrap_or(w.maps.len());
        if i == w.maps.len() {
            w.maps.push(None);
        }
        w.maps[i] = Some(Map { owner, keys_only, entries: Vec::new(), index: Default::default(), live: 0, reached: false });
        vm.set_ivar_unchecked(owner, intern("__weak"), Value::fixnum(i as i64).expect("an index"))?;
        Ok(vm.weak().maps[i].as_mut().expect("just made"))
    }
    /// The number of the key: `hash` (nil: its identity).
    fn number(vm: &Vm, hash: Value, k: Value) -> u64 { if hash == Value::NIL { vm.weak_number(k) } else { hash.raw() } }
    // __weak_set(map, hash, key, value)
    vm.def_private(k, "__weak_set", 4, |vm, a| {
        map(vm, &a)?; // (made before the others are read)
        let (h, k, v) = (vm.arg(&a, 1), vm.arg(&a, 2), vm.arg(&a, 3));
        let n = number(vm, h, k);
        map(vm, &a)?.set(n, k, v);
        Ok(v)
    });
    // __weak_get(map, hash, key, none): the value, or `none`.
    vm.def_private(k, "__weak_get", 4, |vm, a| {
        map(vm, &a)?;
        let (h, k, none) = (vm.arg(&a, 1), vm.arg(&a, 2), vm.arg(&a, 3));
        let n = number(vm, h, k);
        let m = map(vm, &a)?;
        Ok(m.find(n, k).and_then(|i| m.entries[i]).map_or(none, |e| e.2))
    });
    // __weak_delete(map, hash, key, none): the value it had, or `none`.
    vm.def_private(k, "__weak_delete", 4, |vm, a| {
        map(vm, &a)?;
        let (h, k, none) = (vm.arg(&a, 1), vm.arg(&a, 2), vm.arg(&a, 3));
        let n = number(vm, h, k);
        Ok(map(vm, &a)?.delete(n, k).unwrap_or(none))
    });
    // __weak_keys(map, hash or nil): the keys of that number, or all.
    vm.def_private(k, "__weak_keys", 2, |vm, a| {
        let h = vm.arg(&a, 1);
        let m = map(vm, &a)?;
        let keys = match h {
            Value::NIL => m.entries.iter().flatten().map(|e| e.1).collect(),
            _ => m.index.get(&h.raw()).map_or(Vec::new(), |l| l.iter().filter_map(|&i| m.entries[i as usize].map(|e| e.1)).collect()),
        };
        Ok(vm.new_array(keys))
    });
    vm.def_private(k, "__weak_size", 1, |vm, a| Ok(Value::fixnum(map(vm, &a)?.live as i64).expect("a count")));
    vm.def_private(k, "__weak_clear", 1, |vm, a| {
        let m = map(vm, &a)?;
        m.entries.clear();
        m.index.clear();
        m.live = 0;
        Ok(Value::NIL)
    });
}
