//! `autoload`, `const_added` (docs/autoload.md), as CRuby's variable.c.  A constant to load is a name
//! in its class's table and an entry apart (`Autoloads::pending`): `ConstTable::get`
//! does not see it, so what asks for a value and does not know of `autoload` finds none, never a
//! mark.  A search stops at one and loads it (`autoload_lexical`, `autoload_search`), before the
//! lookup proper, which then finds a value or goes past it.
//!
//! While a feature is loaded by a fiber, a constant set over its entry is kept in the entry and
//! seen by that fiber only; the values take their places when `require` has given true.
//!
//! A submodule of `vm`, for its private parts.

use super::*;
use crate::insn::FxMap;
use crate::require::Provided;
use std::rc::Rc;

/// A constant to be loaded.
#[derive(Debug, Clone)]
pub struct Pending {
    feature: Rc<str>,
    /// Set by the fiber that loads the feature, until it is loaded.
    pub(super) value: Option<Value>,
    /// Where that was (as `Vm::const_places`).
    place: Option<(u32, u32)>,
    /// `private_constant`, `deprecate_constant` while it is loaded.
    private: bool,
    deprecated: bool,
}

#[derive(Default)]
pub(super) struct Autoloads {
    pending: FxMap<(ClassId, Sym), Pending>,
    /// The names with an entry in some class, and in how many.
    names: FxMap<Sym, u32>,
    /// The entries by feature (some may be gone).
    of_feature: HashMap<Rc<str>, Vec<(ClassId, Sym)>>,
    /// What is being loaded, and by which fiber.
    loading: Vec<(Rc<str>, usize)>,
}

impl Autoloads {
    /// The heap values (roots).
    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> { self.pending.values_mut().filter_map(|p| p.value.as_mut()) }

    /// Forgets the entries of the singleton classes let go.
    pub(super) fn release(&mut self, is_dead: &impl Fn(ClassId) -> bool) {
        let dead: Vec<(ClassId, Sym)> = self.pending.keys().filter(|k| is_dead(k.0)).copied().collect();
        for (c, name) in dead {
            self.take(c, name);
        }
    }

    fn take(&mut self, c: ClassId, name: Sym) -> Option<Pending> {
        let p = self.pending.remove(&(c, name))?;
        if let Some(l) = self.of_feature.get_mut(&p.feature) {
            l.retain(|e| *e != (c, name));
            if l.is_empty() {
                self.of_feature.remove(&p.feature);
            }
        }
        if let Some(n) = self.names.get_mut(&name) {
            *n -= 1;
            if *n == 0 {
                self.names.remove(&name);
            }
        }
        Some(p)
    }
}

impl Vm<'_> {
    /// Some class has an entry of `name`: false for most, before anything is looked for.
    #[inline]
    pub(crate) fn may_autoload(&self, name: Sym) -> bool { !self.autoloads.names.is_empty() && self.autoloads.names.contains_key(&name) }

    fn pending(&self, c: ClassId, name: Sym) -> Option<&Pending> { if self.autoloads.pending.is_empty() { None } else { self.autoloads.pending.get(&(c, name)) } }

    fn pending_mut(&mut self, c: ClassId, name: Sym) -> Option<&mut Pending> { self.autoloads.pending.get_mut(&(c, name)) }

    /// The feature is being loaded by the fiber that runs.
    fn loads_here(&self, feature: &str) -> bool { self.autoloads.loading.iter().any(|l| *l.0 == *feature && l.1 == self.fibers.current()) }

    /// The value of the constant `name` of `c` itself; of one being loaded, for the fiber that loads it.
    pub(crate) fn own_const(&self, c: ClassId, name: Sym) -> Option<Value> {
        if let Some(&v) = self.classes[c.0 as usize].constants.get(&name) {
            return Some(v);
        }
        let p = self.pending(c, name)?;
        p.value.filter(|_| self.loads_here(&p.feature))
    }

    /// `c` itself has the constant or an entry of it.
    pub(crate) fn has_const_entry(&self, c: ClassId, name: Sym) -> bool { self.classes[c.0 as usize].constants.contains_key(&name) || self.pending(c, name).is_some() }

    /// The first class from `c` with the constant or an entry of it (`const_owner_from`, which goes past the entries).
    pub(super) fn const_entry_from(&self, c: ClassId, name: Sym, strict: bool) -> Option<ClassId> {
        self.const_first(c, strict, |vm, a| vm.has_const_entry(a, name))
    }

    /// The fibers let go load nothing.
    pub(super) fn end_autoloads(&mut self) {
        let fibers = &self.fibers;
        self.autoloads.loading.retain(|l| fibers.is_live(l.1));
    }

    /// `Module#autoload`: rb_autoload_str.
    pub(crate) fn set_autoload(&mut self, c: ClassId, name: Sym, feature: &str, top: usize) -> Result<()> {
        if self.classes[c.0 as usize].constants.contains_key(&name) || self.lazy_pending_in(c, name) || c == ClassId::OBJECT && self.lazy_names(name) {
            return Ok(());
        }
        self.check_class_frozen(c)?;
        self.forget_pending(c, name);
        self.add_pending(c, name, feature.into());
        self.note_const_place(c, name);
        self.consts_changed(Some(name), false);
        self.const_added(c, name, top)
    }

    fn add_pending(&mut self, c: ClassId, name: Sym, feature: Rc<str>) {
        *self.autoloads.names.entry(name).or_insert(0) += 1;
        self.autoloads.of_feature.entry(feature.clone()).or_default().push((c, name));
        self.autoloads.pending.insert((c, name), Pending { feature, value: None, place: None, private: false, deprecated: false });
        self.classes[c.0 as usize].constants.order.push(name);
        const_changed();
    }

    /// `Class#dup`: the entries of `from` in its copy.
    pub(crate) fn copy_pending(&mut self, from: ClassId, to: ClassId, name: Sym) {
        if let Some(p) = self.pending(from, name) {
            let feature = p.feature.clone();
            self.add_pending(to, name, feature);
        }
    }

    /// Takes the entry out (its place among the names, and its visibility, go with it).
    pub(crate) fn forget_pending(&mut self, c: ClassId, name: Sym) -> Option<Pending> {
        let p = self.autoloads.take(c, name)?;
        self.classes[c.0 as usize].constants.forget(name);
        const_changed();
        self.consts_changed(Some(name), false);
        Some(p)
    }

    /// `c::name = v`, before the warning, the place and the hook (const_tbl_update).  True: it is kept
    /// in the entry that the fiber running loads.
    pub(super) fn set_over_pending(&mut self, c: ClassId, name: Sym, v: Value) -> bool {
        if !self.may_autoload(name) || self.pending(c, name).is_none() {
            return false;
        }
        let here = self.loads_here(&self.pending(c, name).unwrap().feature.clone());
        if !here {
            self.forget_pending(c, name);
            return false;
        }
        let place = self.here().filter(|&(file, _)| !self.files[file as usize].starts_with("<internal:"));
        let p = self.pending_mut(c, name).unwrap();
        (p.value, p.place) = (Some(v), place);
        const_changed();
        true
    }

    /// `private_constant`, `public_constant`, `deprecate_constant` of an entry being loaded.
    pub(crate) fn flag_pending(&mut self, c: ClassId, name: Sym, private: Option<bool>) {
        let Some(p) = self.pending(c, name) else { return };
        if self.loads_here(&p.feature.clone()) {
            let p = self.pending_mut(c, name).unwrap();
            match private {
                Some(b) => p.private = b,
                None => p.deprecated = true,
            }
        }
    }

    /// Something is to be done for the entry (check_autoload_required): its feature is not loaded, or
    /// is being loaded by another fiber.  `loading`: or by anyone (its path is that).
    fn load_required(&self, feature: &Rc<str>, loading: Option<&mut Option<String>>) -> bool {
        let provided = crate::require::provided(self, feature);
        if let Provided::No = provided {
            return true;
        }
        if self.autoloads.loading.iter().any(|l| l.0 == *feature && l.1 != self.fibers.current()) {
            return true;
        }
        match (loading, provided) {
            (Some(l), Provided::Loading(path)) => {
                *l = Some(path);
                true
            }
            _ => false,
        }
    }

    /// Loads the constant `name` of `c` if it is to be loaded (rb_autoload_load).
    #[cold]
    #[inline(never)]
    pub(crate) fn autoload_load(&mut self, c: ClassId, name: Sym, top: usize) -> Result<()> {
        let Some(p) = self.pending(c, name) else { return Ok(()) };
        let feature = p.feature.clone();
        let mut loading = None;
        if p.value.is_some() && self.loads_here(&feature) || !self.load_required(&feature, Some(&mut loading)) {
            return Ok(());
        }
        // (the file itself, required by its name)
        if let (Some(l), Some((file, _))) = (loading, self.here())
            && self.files[file as usize] == l
        {
            return Ok(());
        }
        match self.autoloads.loading.iter().find(|l| l.0 == feature).map(|l| l.1) {
            Some(f) if f == self.fibers.current() => return Ok(()),
            // Another Thread loads it: what it finds then may be another entry, or none.
            Some(f) if self.fibers.thread_of(f) != self.threads.current() => {
                self.wait_for_load(top)?;
                return self.autoload_load(c, name, top);
            }
            Some(_) => return self.thread_error("deadlock; lock already owned by another fiber belonging to the same thread", top),
            None => {}
        }
        let t = &self.classes[c.0 as usize].constants;
        let (private, deprecated) = (t.is_private(name), t.is_deprecated(name));
        let fiber = self.fibers.current();
        self.autoloads.loading.push((feature.clone(), fiber));
        let r = self.load_pending(&feature, top);
        self.autoloads.loading.retain(|l| *l != (feature.clone(), fiber));
        self.load_ended();
        // (a value kept in an entry was seen by this fiber)
        const_changed();
        r?;
        if self.classes[c.0 as usize].constants.contains_key(&name) {
            let t = &mut self.classes[c.0 as usize].constants;
            if private {
                t.set_private(name, true);
            }
            if deprecated {
                t.set_deprecated(name);
            }
            return Ok(());
        }
        self.check_class_frozen(c)?;
        if self.forget_pending(c, name).is_none() {
            return err_named(ClassId::NAME_ERROR, format!("constant {}::{} not defined", self.class_display(c), name.name()), name, Value::class(c));
        }
        self.forget_const_place(c, name);
        if self.global(intern("$VERBOSE")) == Value::TRUE {
            let full = if c == ClassId::OBJECT { name.name() } else { format!("{}::{}", self.class_display(c), name.name()) };
            let place = self.user_place(0).map_or(String::new(), |p| format!("{p}: "));
            self.warning_warn(format!("{place}warning: Expected {feature} to define {full} but it didn't\n"), top)?;
        }
        Ok(())
    }

    /// `require` of the feature, as the program has it, then the constants it set.
    fn load_pending(&mut self, feature: &Rc<str>, top: usize) -> Result<()> {
        let path = self.new_string(feature.as_bytes().to_vec());
        self.freeze(path);
        if !self.send(self.main, intern("require"), &[path], top)?.truthy() {
            return Ok(());
        }
        for (c, name) in self.autoloads.of_feature.get(feature).cloned().unwrap_or_default() {
            if self.pending(c, name).is_none_or(|p| p.value.is_none()) {
                continue;
            }
            self.check_class_frozen(c)?;
            let Some(Pending { value: Some(v), place, private, deprecated, .. }) = self.autoloads.take(c, name) else { unreachable!() };
            self.classes[c.0 as usize].constants.settle(name, v, private, deprecated);
            match place {
                Some(p) => self.const_places.insert((c, name), p),
                None => self.const_places.remove(&(c, name)),
            };
            self.consts_changed(Some(name), false);
        }
        Ok(())
    }

    fn thread_error<T>(&mut self, msg: &str, top: usize) -> Result<T> {
        self.lazy_lib_const(intern("Mutex"), top).transpose()?;
        self.thread_err(msg)
    }

    /// Loads the entry of `name` in `c`, if there is one; whether `c` has the constant then.
    fn autoload_at(&mut self, c: ClassId, name: Sym, top: usize) -> Result<bool> {
        if self.has_const_entry(c, name) && self.own_const(c, name).is_none() {
            self.autoload_load(c, name, top)?;
        }
        Ok(self.own_const(c, name).is_some())
    }

    /// The constant of `c` that `class name` / `module name` opens again, loaded first if it is to be.
    pub(super) fn const_to_reopen(&mut self, c: ClassId, name: Sym, top: usize) -> Result<Option<Value>> {
        if self.may_autoload(name) {
            self.autoload_load(c, name, top)?;
            // The entry is being loaded and not by a file `require` knows of (a `require` of the program's that
            // evaluates a String): for CRuby it is defined, and then has no value.
            if self.own_const(c, name).is_none() && self.pending(c, name).is_some_and(|p| self.load_required(&p.feature, None)) {
                let e = err_named::<()>(ClassId::NAME_ERROR, format!("uninitialized constant {}{}", if c == ClassId::OBJECT { String::new() } else { format!("{}::", self.class_display(c)) }, name.name()), name, Value::class(c)).unwrap_err();
                return self.const_missing(c, name, e, top).map(Some);
            }
        }
        Ok(self.own_const(c, name))
    }

    /// Before a lexical lookup of `name` (`may_autoload`): loads the entries met on the way to the constant.
    /// The value, if a load gave it: this once it is that of the entry's class, though the file may have set
    /// one in a class nearer.
    #[cold]
    #[inline(never)]
    pub(super) fn autoload_lexical(&mut self, cref: Cref, name: Sym, top: usize) -> Result<Option<Value>> {
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if self.has_const_entry(c, name) {
                if self.own_const(c, name).is_some() {
                    return Ok(None);
                }
                if self.autoload_at(c, name, top)? {
                    return Ok(self.own_const(c, name));
                }
                // (the file may have taken the entry away)
                if self.has_const_entry(c, name) {
                    break;
                }
            }
            r = outer;
        }
        self.autoload_search(self.crefs[cref as usize].0, name, true, false, false, top).map(|()| None)
    }

    /// Before a lookup of `name` from `c` (as `const_owner_from`; without `inherit` in `c` only).
    /// `public`: up to a private one (`A::B`).
    #[cold]
    #[inline(never)]
    pub(crate) fn autoload_search(&mut self, c: ClassId, name: Sym, inherit: bool, strict: bool, public: bool, top: usize) -> Result<()> {
        let mut from = if inherit { self.const_ancestors(c) } else { vec![c] };
        if inherit && !strict && self.classes[c.0 as usize].is_module {
            from.extend(self.const_ancestors(ClassId::OBJECT));
        }
        for a in from {
            if public && self.has_const_entry(a, name) && self.classes[a.0 as usize].constants.is_private(name) || self.autoload_at(a, name, top)? {
                break;
            }
        }
        Ok(())
    }

    /// `rb_const_defined_0` where some class has an entry of `name`: the first class with the constant
    /// or an entry decides, and nothing is loaded.
    #[cold]
    #[inline(never)]
    pub(crate) fn const_entry_defined(&self, c: ClassId, name: Sym, inherit: bool, strict: bool, public: bool) -> bool {
        let mut from = if inherit { self.const_order(c, true) } else { vec![c] };
        if inherit && !strict && self.classes[c.0 as usize].is_module {
            from.extend(self.const_order(ClassId::OBJECT, true));
        }
        let Some(a) = from.into_iter().find(|&a| self.has_const_entry(a, name)) else { return false };
        if public && self.classes[a.0 as usize].constants.is_private(name) || strict && inherit && a == ClassId::OBJECT && c != ClassId::OBJECT {
            return false;
        }
        self.own_const(a, name).is_some() || self.pending(a, name).is_some_and(|p| self.load_required(&p.feature, None))
    }

    /// `defined?(NAME)` where some class has an entry of it: true at one in a class around.
    pub(super) fn lexical_entry_defined(&self, cref: Cref, name: Sym) -> bool {
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if self.has_const_entry(c, name) {
                return true;
            }
            r = outer;
        }
        self.const_entry_defined(self.crefs[cref as usize].0, name, true, false, false)
    }

    /// `Module#autoload?`: rb_autoload_at_p.
    pub(crate) fn autoload_path(&self, c: ClassId, name: Sym, inherit: bool) -> Option<String> {
        if !self.may_autoload(name) {
            return None;
        }
        let from = if inherit { self.const_order(c, true) } else { vec![c] };
        let p = from.into_iter().filter(|&a| self.own_const(a, name).is_none()).find_map(|a| self.pending(a, name))?;
        self.load_required(&p.feature, None).then(|| p.feature.to_string())
    }

    /// Where the entry's constant was set, if the fiber running loads it.
    pub(super) fn pending_place(&self, c: ClassId, name: Sym) -> Option<(u32, u32)> {
        let p = self.pending(c, name)?;
        p.place.filter(|_| self.loads_here(&p.feature))
    }

    /// The class of `Kernel#autoload` in the Ruby frame that calls it.
    pub(crate) fn autoload_cbase(&self) -> ClassId {
        let r = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
        // (in an `instance_eval` or a `class_eval` its class, the superclass of the singleton class)
        match self.eval_scopes.get(&r) {
            Some(&c) if c != NO_CLASS => c,
            _ => self.crefs[r as usize].0,
        }
    }

    /// `c.const_added(:name)`, if a program defined one.
    #[inline]
    pub(crate) fn const_added(&mut self, c: ClassId, name: Sym, top: usize) -> Result<()> {
        if self.hooked(crate::insn::CONST_ADDED) { self.hook(Value::class(c), "const_added", Value::symbol(name), top) } else { Ok(()) }
    }
}
