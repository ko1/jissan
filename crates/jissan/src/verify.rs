//! The TOSSAN verifier: what the allocator and the emitter assume, and the checks docs/jit.md 4.6
//! asks of the TOSSAN (slots within the frame's limit, no derived address live across a call).

use crate::tossan::*;
use crate::live::{Liveness, Set, inst_uses, rpo, term_uses};

struct V<'a> {
    f: &'a Func,
    at: String,
}

type R = Result<(), String>;

impl V<'_> {
    fn err<T>(&self, msg: impl AsRef<str>) -> Result<T, String> {
        Err(format!("{}: {}: {}", self.f.name, self.at, msg.as_ref()))
    }

    fn val(&self, v: Val) -> R {
        if (v.0 as usize) < self.f.vals.len() { Ok(()) } else { self.err(format!("v{} does not exist", v.0)) }
    }

    fn class(&self, o: Opnd) -> Result<Class, String> {
        match o {
            Opnd::Val(v) => {
                self.val(v)?;
                Ok(self.f.class(v))
            }
            Opnd::Imm(_) | Opnd::Pin(_) => Ok(Class::I64),
        }
    }

    fn int(&self, o: Opnd) -> R {
        if self.class(o)? == Class::I64 { Ok(()) } else { self.err(format!("{o} is not an integer")) }
    }

    fn float(&self, v: Val) -> R {
        if self.class(Opnd::Val(v))? == Class::F64 { Ok(()) } else { self.err(format!("v{} is not a float", v.0)) }
    }

    fn slot(&self, s: u32) -> R {
        if s < self.f.slot_limit {
            Ok(())
        } else {
            self.err(format!("slot {s} is outside the frame's limit {}", self.f.slot_limit))
        }
    }

    fn mem(&self, m: &Mem) -> R {
        if let Opnd::Imm(_) = m.base {
            return self.err("an immediate as a memory base");
        }
        self.int(m.base)
    }

    fn exit(&self, e: ExitId) -> R {
        if (e.0 as usize) < self.f.exits.len() { Ok(()) } else { self.err(format!("exit{} does not exist", e.0)) }
    }

    fn test(&self, t: &Test) -> R {
        match *t {
            Test::Cmp(_, a, b) | Test::Bits(_, a, b) => {
                self.int(a)?;
                self.int(b)
            }
            Test::CmpMem(_, a, m) => {
                self.int(a)?;
                self.mem(&m)
            }
            Test::FCmp(_, a, b) => {
                self.float(a)?;
                self.float(b)
            }
        }
    }

    fn inst(&self, inst: &Inst, max_args: usize) -> R {
        use Class::*;
        // the class the destination must have; None: no destination allowed
        let want: Option<Class> = match &inst.op {
            Op::Mov(a) => {
                let c = self.class(*a)?;
                Some(c)
            }
            Op::Fconst(_) => Some(F64),
            Op::Bin(op, a, b) | Op::BinOvf(op, a, b, _) => {
                self.int(*a)?;
                self.int(*b)?;
                if let (BinOp::Shl | BinOp::Shr | BinOp::Sar | BinOp::Rol | BinOp::Ror, Opnd::Imm(n)) = (op, b) {
                    if !(0..64).contains(n) {
                        return self.err(format!("shift count {n}"));
                    }
                }
                if let Op::BinOvf(op, _, _, e) = &inst.op {
                    self.exit(*e)?;
                    if !matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul) {
                        return self.err(format!("{op:?} has no overflow form"));
                    }
                }
                Some(I64)
            }
            Op::Un(_, a) => {
                self.int(*a)?;
                Some(I64)
            }
            Op::Lea(m) => {
                self.mem(m)?;
                Some(I64)
            }
            Op::Load(m, w) => {
                self.mem(m)?;
                match inst.dst.map(|d| self.class(Opnd::Val(d))).transpose()? {
                    Some(F64) if *w != Width::W64 => return self.err("a float load narrower than 64 bits"),
                    c => c,
                }
            }
            Op::AddMem(m, _) => {
                self.mem(m)?;
                None
            }
            Op::Store(m, v, w) => {
                self.mem(m)?;
                if self.class(*v)? == F64 && *w != Width::W64 {
                    return self.err("a float store narrower than 64 bits");
                }
                None
            }
            Op::LoadSlot(s) => {
                self.slot(*s)?;
                Some(I64)
            }
            Op::StoreSlot(s, v) => {
                self.slot(*s)?;
                self.int(*v)?;
                None
            }
            Op::Set(t) => {
                self.test(t)?;
                Some(I64)
            }
            Op::Guard(t, e) => {
                self.test(t)?;
                self.exit(*e)?;
                None
            }
            Op::FBin(_, a, b) => {
                self.float(*a)?;
                self.float(*b)?;
                Some(F64)
            }
            Op::FSqrt(a) => {
                self.float(*a)?;
                Some(F64)
            }
            Op::IntToFloat(a) | Op::BitsToFloat(a) => {
                self.int(*a)?;
                Some(F64)
            }
            Op::FloatToInt(a) | Op::FloatToBits(a) => {
                self.float(*a)?;
                Some(I64)
            }
            Op::CallRt { args, .. } => {
                if args.len() > max_args {
                    return self.err(format!("{} arguments to a helper (at most {max_args})", args.len()));
                }
                for a in args {
                    self.int(*a)?;
                }
                inst.dst.map(|_| I64)
            }
            Op::CallJit { target, .. } => {
                if let Opnd::Imm(_) = target {
                    return self.err("an immediate as a call target");
                }
                self.int(*target)?;
                inst.dst.map(|_| I64)
            }
            Op::CallJitMem { cell, .. } => {
                if let Opnd::Pin(Pin::Regs | Pin::Frame) = cell.base {
                    return self.err("a call target read from a pin that the call advances");
                }
                self.mem(cell)?;
                inst.dst.map(|_| I64)
            }
            Op::PatchPoint(e) | Op::Poll(e) => {
                self.exit(*e)?;
                None
            }
        };
        match (inst.dst, want) {
            (None, None) => Ok(()),
            (Some(d), Some(c)) => {
                if self.class(Opnd::Val(d))? == c {
                    Ok(())
                } else {
                    self.err(format!("v{} has the wrong class for `{}`", d.0, inst.op))
                }
            }
            (Some(_), None) => self.err(format!("`{}` defines nothing", inst.op)),
            (None, Some(_)) => self.err(format!("`{}` needs a destination", inst.op)),
        }
    }

    fn edge(&self, e: &Edge) -> R {
        let Some(to) = self.f.blocks.get(e.to.0 as usize) else {
            return self.err(format!("b{} does not exist", e.to.0));
        };
        if to.params.len() != e.args.len() {
            return self.err(format!("b{} takes {} arguments, {} given", e.to.0, to.params.len(), e.args.len()));
        }
        for (p, a) in to.params.iter().zip(&e.args) {
            self.val(*p)?;
            if self.class(*a)? != self.f.class(*p) {
                return self.err(format!("argument {a} for v{} of b{} has the wrong class", p.0, e.to.0));
            }
        }
        Ok(())
    }
}

/// Checks `f`.  `max_args` is the target's limit on helper arguments.
pub fn verify(f: &Func, max_args: usize) -> Result<(), String> {
    let mut v = V { f, at: "func".to_string() };
    if f.blocks.is_empty() {
        return v.err("no blocks");
    }
    if !f.blocks[0].params.is_empty() {
        return v.err("the entry block has parameters");
    }
    for (i, info) in f.vals.iter().enumerate() {
        v.at = format!("v{i}");
        if let Some(h) = info.home {
            v.slot(h)?;
        }
        if (info.home.is_some() || info.derived) && info.class != Class::I64 {
            return v.err("a float with a home or derived");
        }
        if info.home.is_some() && info.derived {
            return v.err("a derived address with a home");
        }
    }
    for (i, e) in f.exits.iter().enumerate() {
        v.at = format!("exit{i}");
        for (s, o) in &e.stores {
            v.slot(*s)?;
            // (a double: the exit's helper makes its word)
            v.class(*o)?;
        }
    }

    // structure and classes of the reachable blocks; each value defined once
    let order = rpo(f);
    let nv = f.vals.len();
    let mut defined = Set::new(nv);
    let mut define = |v: &V, d: Val| -> R {
        v.val(d)?;
        if defined.contains(d.0) {
            return v.err(format!("v{} is defined twice", d.0));
        }
        defined.insert(d.0);
        Ok(())
    };
    for &b in &order {
        let bd = f.bd(b);
        v.at = format!("b{}", b.0);
        for p in &bd.params {
            define(&v, *p)?;
        }
        for (i, inst) in bd.insts.iter().enumerate() {
            v.at = format!("b{} #{i} `{}`", b.0, inst.op);
            v.inst(inst, max_args)?;
            if let Some(d) = inst.dst {
                define(&v, d)?;
            }
        }
        v.at = format!("b{} terminator", b.0);
        match &bd.term {
            None => return v.err("missing"),
            Some(Term::Jmp(e)) => v.edge(e)?,
            Some(Term::Br(t, x, y)) => {
                v.test(t)?;
                v.edge(x)?;
                v.edge(y)?;
            }
            Some(Term::Ret(a)) => v.int(*a)?,
            Some(Term::Exit(e)) => v.exit(*e)?,
        }
    }

    // every use is dominated by its definition
    let nb = f.blocks.len();
    let mut avail_in = vec![Set::new(nv); nb];
    let mut avail_out = vec![Set::new(nv); nb];
    for &b in &order {
        if b.0 != 0 {
            avail_in[b.0 as usize].fill();
        }
        avail_out[b.0 as usize].fill();
    }
    let mut preds = vec![Vec::new(); nb];
    for &b in &order {
        for e in f.bd(b).term.as_ref().unwrap().edges() {
            preds[e.to.0 as usize].push(b);
        }
    }
    loop {
        let mut changed = false;
        for &b in &order {
            let bi = b.0 as usize;
            let mut a = avail_in[bi].clone();
            for p in &preds[bi] {
                a.intersect_with(&avail_out[p.0 as usize]);
            }
            avail_in[bi] = a.clone();
            let bd = f.bd(b);
            bd.params.iter().chain(bd.insts.iter().filter_map(|i| i.dst.as_ref())).for_each(|d| a.insert(d.0));
            if a != avail_out[bi] {
                avail_out[bi] = a;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for &b in &order {
        let bd = f.bd(b);
        let mut a = avail_in[b.0 as usize].clone();
        bd.params.iter().for_each(|p| a.insert(p.0));
        let mut bad = None;
        for (i, inst) in bd.insts.iter().enumerate() {
            inst_uses(f, inst, &mut |u| {
                if !a.contains(u.0) {
                    bad.get_or_insert((format!("b{} #{i} `{}`", b.0, inst.op), u));
                }
            });
            if let Some(d) = inst.dst {
                a.insert(d.0);
            }
        }
        term_uses(f, bd.term.as_ref().unwrap(), &mut |u| {
            if !a.contains(u.0) {
                bad.get_or_insert((format!("b{} terminator", b.0), u));
            }
        });
        if let Some((at, u)) = bad {
            v.at = at;
            return v.err(format!("v{} is used where its definition does not reach", u.0));
        }
    }

    // homes and derived addresses
    let live = Liveness::new(f);
    for &b in &order {
        let bd = f.bd(b);
        let mut bad: Option<(String, String)> = None;
        // two live values with one home?
        let clash = |live: &Set, extra: Option<Val>| -> Option<String> {
            let mut owner: Vec<(u32, u32)> = Vec::new();
            for w in live.iter().chain(extra.map(|d| d.0)) {
                if let Some(h) = f.vals[w as usize].home {
                    if let Some(&(_, o)) = owner.iter().find(|(s, _)| *s == h) {
                        return Some(format!("v{o} and v{w} are live together with the same home {h}"));
                    }
                    owner.push((h, w));
                }
            }
            None
        };
        let at_start = live.walk(f, b, &mut |i, after| {
            if bad.is_some() {
                return;
            }
            let inst = &bd.insts[i];
            let at = format!("b{} #{i} `{}`", b.0, inst.op);
            if inst.op.is_call() {
                if let Some(w) = after.iter().find(|&w| f.vals[w as usize].derived) {
                    bad = Some((at, format!("the derived address v{w} is live across a call")));
                    return;
                }
            }
            if let Some(m) = clash(after, inst.dst) {
                bad = Some((at, m));
                return;
            }
            let slot = match inst.op {
                Op::StoreSlot(s, o) => Some((s, o)),
                Op::LoadSlot(s) => Some((s, Opnd::Imm(0))),
                _ => None,
            };
            if let Some((s, o)) = slot {
                if let Some(w) = after.iter().find(|&w| f.vals[w as usize].home == Some(s) && o != Opnd::Val(Val(w))) {
                    bad = Some((at, format!("slot {s} is the home of the live v{w}")));
                }
            }
        });
        if bad.is_none() {
            if let Some(m) = clash(&at_start, None) {
                bad = Some((format!("b{}", b.0), m));
            }
        }
        if let Some((at, m)) = bad {
            v.at = at;
            return v.err(m);
        }
    }
    Ok(())
}
