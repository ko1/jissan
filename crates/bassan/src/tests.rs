//! Tests with a small integer language.  `eval` is a reference evaluator (registers indexed by
//! value id, block arguments as a parallel copy), not the JISSAN interpreter.

use crate::*;
use std::fmt;

#[derive(Clone, Debug)]
enum T {
    Const(Value, i64),
    Add(Value, Value, Value),
    Sub(Value, Value, Value),
    Lt(Value, Value, Value),
    /// A call of the function itself.
    Call(Value, ArgList),
}

impl Inst for T {
    fn def(&self) -> Option<Value> {
        match *self {
            T::Const(d, _) | T::Add(d, ..) | T::Sub(d, ..) | T::Lt(d, ..) | T::Call(d, _) => Some(d),
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            T::Const(d, _) | T::Add(d, ..) | T::Sub(d, ..) | T::Lt(d, ..) | T::Call(d, _) => Some(d),
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        match *self {
            T::Add(_, a, b) | T::Sub(_, a, b) | T::Lt(_, a, b) => {
                f(a);
                f(b);
            }
            T::Const(..) | T::Call(..) => {}
        }
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            T::Add(_, a, b) | T::Sub(_, a, b) | T::Lt(_, a, b) => {
                f(a);
                f(b);
            }
            T::Const(..) | T::Call(..) => {}
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match *self {
            T::Call(_, l) => Some(l),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            T::Call(_, l) => Some(l),
            _ => None,
        }
    }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            T::Const(d, n) => write!(f, "{d} = const {n}"),
            T::Add(d, a, b) => write!(f, "{d} = add {a}, {b}"),
            T::Sub(d, a, b) => write!(f, "{d} = sub {a}, {b}"),
            T::Lt(d, a, b) => write!(f, "{d} = lt {a}, {b}"),
            T::Call(d, l) => write!(f, "{d} = call {:?}", l.get(pool)),
        }
    }
}

fn eval(f: &Func<T>, args: &[i64]) -> i64 {
    let mut regs = vec![0i64; f.num_values as usize];
    assert_eq!(f.blocks[0].params.len(), args.len());
    for (p, &a) in f.blocks[0].params.iter().zip(args) {
        regs[p.index()] = a;
    }
    let mut b = 0;
    loop {
        let blk = &f.blocks[b];
        for inst in &blk.insts {
            match *inst {
                T::Const(d, n) => regs[d.index()] = n,
                T::Add(d, x, y) => regs[d.index()] = regs[x.index()] + regs[y.index()],
                T::Sub(d, x, y) => regs[d.index()] = regs[x.index()] - regs[y.index()],
                T::Lt(d, x, y) => regs[d.index()] = (regs[x.index()] < regs[y.index()]) as i64,
                T::Call(d, l) => {
                    let a: Vec<i64> = l.get(&f.pool).iter().map(|v| regs[v.index()]).collect();
                    regs[d.index()] = eval(f, &a);
                }
            }
        }
        let e = match &blk.term {
            Term::Return(v) => return regs[v.index()],
            Term::Jump(e) => e,
            Term::Branch { cond, to } => &to[(regs[cond.index()] == 0) as usize],
        };
        let vals: Vec<i64> = e.args.get(&f.pool).iter().map(|v| regs[v.index()]).collect();
        for (p, v) in f.blocks[e.block.index()].params.iter().zip(vals) {
            regs[p.index()] = v;
        }
        b = e.block.index();
    }
}

fn checked(f: Func<T>) -> Func<T> {
    if let Err(errs) = verify(&f) {
        panic!("verify failed:\n{}\n{f}", errs.join("\n"));
    }
    f
}

fn live(set: &BitSet) -> Vec<usize> { set.iter().collect() }

/// design.md 5.1
#[test]
fn straight_line() {
    let mut b = Builder::<T>::new("f", 2);
    let (v0, v1) = (b.param(0), b.param(1));
    let v2 = b.ins(|d| T::Add(d, v0, v1));
    let v3 = b.ins(|d| T::Sub(d, v2, v1));
    b.ret(v3);
    let f = checked(b.finish());
    assert_eq!(f.to_string(), "func f\nb0(v0, v1):\n    v2 = add v0, v1\n    v3 = sub v2, v1\n    return v3\n");
    assert_eq!(eval(&f, &[5, 3]), 5);
}

/// fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2)
fn fib() -> Func<T> {
    let mut b = Builder::<T>::new("fib", 1);
    let n = b.param(0);
    let (then_b, else_b) = (b.new_block(), b.new_block());
    let two = b.ins(|d| T::Const(d, 2));
    let c = b.ins(|d| T::Lt(d, n, two));
    b.branch(c, then_b, else_b);
    b.seal(then_b);
    b.seal(else_b);
    b.switch_to(then_b);
    b.ret(n);
    b.switch_to(else_b);
    let one = b.ins(|d| T::Const(d, 1));
    let n1 = b.ins(|d| T::Sub(d, n, one));
    let l = b.list(&[n1]);
    let r1 = b.ins(|d| T::Call(d, l));
    let two = b.ins(|d| T::Const(d, 2));
    let n2 = b.ins(|d| T::Sub(d, n, two));
    let l = b.list(&[n2]);
    let r2 = b.ins(|d| T::Call(d, l));
    let s = b.ins(|d| T::Add(d, r1, r2));
    b.ret(s);
    checked(b.finish())
}

#[test]
fn fib_runs() {
    let f = fib();
    assert_eq!(eval(&f, &[10]), 55);
    assert_eq!(
        f.to_string(),
        "func fib\n\
         b0(v0):\n    v1 = const 2\n    v2 = lt v0, v1\n    branch v2, b1, b2\n\
         b1:\n    return v0\n\
         b2:\n    v3 = const 1\n    v4 = sub v0, v3\n    v5 = call [v4]\n    v6 = const 2\n    v7 = sub v0, v6\n    v8 = call [v7]\n    v9 = add v5, v8\n    return v9\n"
    );
}

/// The root sets at the two calls of fib: what a collector would have to scan.
#[test]
fn fib_live_across_calls() {
    let f = fib();
    let cfg = Cfg::new(&f);
    let lv = Liveness::new(&f, &cfg);
    assert_eq!(live(&lv.live_in[2]), [0]); // n
    assert_eq!(live(&lv.live_out[2]), [] as [usize; 0]);
    assert_eq!(live(&lv.live_across(&f, 2, 2)), [0, 4]); // first call: n (for n - 2) and its argument
    assert_eq!(live(&lv.live_across(&f, 2, 5)), [5, 7]); // second call: the first result and its argument
}

/// i = 0; s = 0; while i < n { s = s + i; i = i + 1 }; s
fn sum() -> Func<T> {
    let (i, s, n) = (Var(0), Var(1), Var(2));
    let mut b = Builder::<T>::new("sum", 1);
    let p = b.param(0);
    b.def_var(n, p);
    let zero = b.ins(|d| T::Const(d, 0));
    b.def_var(i, zero);
    b.def_var(s, zero);
    let (head, body, exit) = (b.new_block(), b.new_block(), b.new_block());
    b.jump(head);
    b.switch_to(head);
    let (iv, nv) = (b.use_var(i), b.use_var(n));
    let c = b.ins(|d| T::Lt(d, iv, nv));
    b.branch(c, body, exit);
    b.seal(body);
    b.seal(exit);
    b.switch_to(body);
    let (sv, iv) = (b.use_var(s), b.use_var(i));
    let s2 = b.ins(|d| T::Add(d, sv, iv));
    b.def_var(s, s2);
    let one = b.ins(|d| T::Const(d, 1));
    let i2 = b.ins(|d| T::Add(d, iv, one));
    b.def_var(i, i2);
    b.jump(head);
    b.seal(head);
    b.switch_to(exit);
    let sv = b.use_var(s);
    b.ret(sv);
    checked(b.finish())
}

#[test]
fn loop_with_variables() {
    let f = sum();
    assert_eq!(eval(&f, &[10]), 45);
    assert_eq!(eval(&f, &[0]), 0);
    // i and s are parameters of the loop head; n never changes, so it is not.
    assert_eq!(
        f.to_string(),
        "func sum\n\
         b0(v0):\n    v1 = const 0\n    jump b1(v1, v1)\n\
         b1(v2, v3):\n    v4 = lt v2, v0\n    branch v4, b2, b3\n\
         b2:\n    v5 = add v3, v2\n    v6 = const 1\n    v7 = add v2, v6\n    jump b1(v7, v5)\n\
         b3:\n    return v3\n"
    );
    let cfg = Cfg::new(&f);
    let lv = Liveness::new(&f, &cfg);
    assert_eq!(live(&lv.live_in[1]), [0]); // n; i and s are the head's own parameters
    assert_eq!(live(&lv.live_in[2]), [0, 2, 3]); // n, i, s in the body
    assert_eq!(live(&lv.live_out[2]), [0]);
    assert_eq!(live(&lv.live_in[3]), [3]);
    assert_eq!(cfg.idom(Block(2)), Some(Block(1)));
    assert_eq!(cfg.idom(Block(3)), Some(Block(1)));
    assert!(cfg.dominates(Block(0), Block(3)) && !cfg.dominates(Block(2), Block(3)));
}

/// a = 1; b = 2; i = 0; while i < n { t = a; a = b; b = t; i = i + 1 }; a - b
/// The back edge passes (b, a) for (a, b): wrong unless block arguments are copied in parallel.
#[test]
fn swap_needs_parallel_copy() {
    let (a, bb, i) = (Var(0), Var(1), Var(2));
    let mut b = Builder::<T>::new("swap", 1);
    let n = b.param(0);
    let one = b.ins(|d| T::Const(d, 1));
    let two = b.ins(|d| T::Const(d, 2));
    let zero = b.ins(|d| T::Const(d, 0));
    b.def_var(a, one);
    b.def_var(bb, two);
    b.def_var(i, zero);
    let (head, body, exit) = (b.new_block(), b.new_block(), b.new_block());
    b.jump(head);
    b.switch_to(head);
    let iv = b.use_var(i);
    let c = b.ins(|d| T::Lt(d, iv, n));
    b.branch(c, body, exit);
    b.seal(body);
    b.seal(exit);
    b.switch_to(body);
    let (av, bv) = (b.use_var(a), b.use_var(bb));
    b.def_var(a, bv);
    b.def_var(bb, av);
    let iv = b.use_var(i);
    let i2 = b.ins(|d| T::Add(d, iv, one));
    b.def_var(i, i2);
    b.jump(head);
    b.seal(head);
    b.switch_to(exit);
    let (av, bv) = (b.use_var(a), b.use_var(bb));
    let r = b.ins(|d| T::Sub(d, av, bv));
    b.ret(r);
    let f = checked(b.finish());
    assert_eq!(f.blocks[1].params.len(), 3);
    assert_eq!(eval(&f, &[0]), -1);
    assert_eq!(eval(&f, &[3]), 1);
    assert_eq!(eval(&f, &[4]), -1);
}

/// x = p; if p < 1 { x = 1 } else { x = 2 }; return x; (dead code after the return)
#[test]
fn diamond_and_unreachable_block() {
    let x = Var(0);
    let mut b = Builder::<T>::new("d", 1);
    let p = b.param(0);
    b.def_var(x, p);
    let one = b.ins(|d| T::Const(d, 1));
    let c = b.ins(|d| T::Lt(d, p, one));
    let (t, e, join, dead) = (b.new_block(), b.new_block(), b.new_block(), b.new_block());
    b.branch(c, t, e);
    b.seal(t);
    b.seal(e);
    b.switch_to(t);
    b.def_var(x, one);
    b.jump(join);
    b.switch_to(e);
    let two = b.ins(|d| T::Const(d, 2));
    b.def_var(x, two);
    b.jump(join);
    b.seal(join);
    b.switch_to(join);
    let xv = b.use_var(x);
    b.ret(xv);
    b.seal(dead);
    b.switch_to(dead);
    let xv = b.use_var(x);
    b.ret(xv);
    let f = checked(b.finish());
    assert_eq!(f.blocks.len(), 4);
    assert_eq!(f.blocks[3].params.len(), 1);
    assert_eq!((eval(&f, &[0]), eval(&f, &[5])), (1, 2));
}

fn edge(block: u32) -> Edge { Edge { block: Block(block), args: ArgList::default() } }

#[test]
fn verifier_rejects_bad_functions() {
    let errs = |f: &Func<T>| verify(f).unwrap_err().join("\n");

    // v1 is used before its definition.
    let f = Func {
        name: "bad".into(),
        blocks: vec![BlockData { params: vec![Value(0)], insts: vec![T::Add(Value(2), Value(0), Value(1)), T::Const(Value(1), 1)], term: Term::Return(Value(2)) }],
        pool: vec![],
        num_values: 3,
    };
    assert!(errs(&f).contains("uses v1"), "{}", errs(&f));

    // v1 is defined on one side of a branch and used after the join.
    let f = Func {
        name: "bad".into(),
        blocks: vec![
            BlockData { params: vec![Value(0)], insts: vec![], term: Term::Branch { cond: Value(0), to: [edge(1), edge(2)] } },
            BlockData { params: vec![], insts: vec![T::Const(Value(1), 1)], term: Term::Jump(edge(2)) },
            BlockData { params: vec![], insts: vec![], term: Term::Return(Value(1)) },
        ],
        pool: vec![],
        num_values: 2,
    };
    assert!(errs(&f).contains("does not dominate"), "{}", errs(&f));

    // Defined twice; an edge with the wrong number of arguments; an edge to the entry.
    let mut g = f.clone();
    g.blocks[1].insts.push(T::Const(Value(1), 2));
    assert!(errs(&g).contains("more than once"), "{}", errs(&g));
    let mut g = f.clone();
    g.blocks[2].params.push(Value(1));
    assert!(errs(&g).contains("0 values for 1 parameters"), "{}", errs(&g));
    let mut g = f.clone();
    g.blocks[1].term = Term::Jump(edge(0));
    assert!(errs(&g).contains("entry block"), "{}", errs(&g));
}
