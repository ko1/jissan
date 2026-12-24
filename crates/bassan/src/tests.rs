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
    /// Raises 1000 if the divisor is 0.
    Div(Value, Value, Value),
    /// A call of the function itself.
    Call(Value, ArgList),
}

impl Inst for T {
    fn def(&self) -> Option<Value> {
        match *self {
            T::Const(d, _) | T::Add(d, ..) | T::Sub(d, ..) | T::Lt(d, ..) | T::Div(d, ..) | T::Call(d, _) => Some(d),
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            T::Const(d, _) | T::Add(d, ..) | T::Sub(d, ..) | T::Lt(d, ..) | T::Div(d, ..) | T::Call(d, _) => Some(d),
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        match *self {
            T::Add(_, a, b) | T::Sub(_, a, b) | T::Lt(_, a, b) | T::Div(_, a, b) => {
                f(a);
                f(b);
            }
            T::Const(..) | T::Call(..) => {}
        }
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            T::Add(_, a, b) | T::Sub(_, a, b) | T::Lt(_, a, b) | T::Div(_, a, b) => {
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
    fn can_raise(&self) -> bool { matches!(self, T::Call(..) | T::Div(..)) }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            T::Const(d, n) => write!(f, "{d} = const {n}"),
            T::Add(d, a, b) => write!(f, "{d} = add {a}, {b}"),
            T::Sub(d, a, b) => write!(f, "{d} = sub {a}, {b}"),
            T::Lt(d, a, b) => write!(f, "{d} = lt {a}, {b}"),
            T::Div(d, a, b) => write!(f, "{d} = div {a}, {b}"),
            T::Call(d, l) => write!(f, "{d} = call {:?}", l.get(pool)),
        }
    }
}

/// The `nil` of the test language, for `branch_nil`.
const NIL: i64 = i64::MIN;

/// `Err` is an exception that no handler of the function took.
fn try_eval(f: &Func<T>, args: &[i64]) -> Result<i64, i64> {
    let mut regs = vec![0i64; f.num_values as usize];
    assert_eq!(f.blocks[0].params.len(), args.len());
    for (p, &a) in f.blocks[0].params.iter().zip(args) {
        regs[p.index()] = a;
    }
    fn exec(f: &Func<T>, regs: &mut [i64], inst: &T) -> Result<(), i64> {
        match *inst {
            T::Const(d, n) => regs[d.index()] = n,
            T::Add(d, x, y) => regs[d.index()] = regs[x.index()] + regs[y.index()],
            T::Sub(d, x, y) => regs[d.index()] = regs[x.index()] - regs[y.index()],
            T::Lt(d, x, y) => regs[d.index()] = (regs[x.index()] < regs[y.index()]) as i64,
            T::Div(d, x, y) => {
                if regs[y.index()] == 0 {
                    return Err(1000);
                }
                regs[d.index()] = regs[x.index()] / regs[y.index()];
            }
            T::Call(d, l) => {
                let a: Vec<i64> = l.get(&f.pool).iter().map(|v| regs[v.index()]).collect();
                regs[d.index()] = try_eval(f, &a)?;
            }
        }
        Ok(())
    }
    let mut b = 0;
    loop {
        let blk = &f.blocks[b];
        for inst in &blk.insts {
            exec(f, &mut regs, inst)?;
        }
        // (edge, the exception if it is a handler edge)
        let (e, exc) = match &blk.term {
            Term::Return(v) => return Ok(regs[v.index()]),
            Term::Unreachable => unreachable!("reached an unreachable terminator"),
            Term::Jump(e) => (e, None),
            Term::Branch { cond, to } => (&to[(regs[cond.index()] == 0) as usize], None),
            Term::BranchNil { cond, to } => (&to[(regs[cond.index()] != NIL) as usize], None),
            Term::Try { inst, to } => match exec(f, &mut regs, inst) {
                Ok(()) => (&to[0], None),
                Err(x) => (&to[1], Some(x)),
            },
        };
        let vals: Vec<i64> = exc.into_iter().chain(e.args.get(&f.pool).iter().map(|v| regs[v.index()])).collect();
        for (p, v) in f.blocks[e.block.index()].params.iter().zip(vals) {
            regs[p.index()] = v;
        }
        b = e.block.index();
    }
}

fn eval(f: &Func<T>, args: &[i64]) -> i64 { try_eval(f, args).unwrap() }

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
        blocks: vec![BlockData { params: vec![Value(0)], insts: vec![T::Add(Value(2), Value(0), Value(1)), T::Const(Value(1), 1)], term: Term::Return(Value(2)), lines: vec![] }],
        pool: vec![],
        num_values: 3,
        assigns: Vec::new(),
        clears: Vec::new(),
    };
    assert!(errs(&f).contains("uses v1"), "{}", errs(&f));

    // v1 is defined on one side of a branch and used after the join.
    let f = Func {
        name: "bad".into(),
        blocks: vec![
            BlockData { params: vec![Value(0)], insts: vec![], term: Term::Branch { cond: Value(0), to: [edge(1), edge(2)] }, lines: vec![] },
            BlockData { params: vec![], insts: vec![T::Const(Value(1), 1)], term: Term::Jump(edge(2)), lines: vec![] },
            BlockData { params: vec![], insts: vec![], term: Term::Return(Value(1)), lines: vec![] },
        ],
        pool: vec![],
        num_values: 2,
        assigns: Vec::new(),
        clears: Vec::new(),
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

/// x = 1; begin; x = 2; a = 10 / n; x = 3; b = 10 / m; x = 4; rescue => e; return x + e; end; x
/// In the handler x is 2 or 3, depending on which division raised.
#[test]
fn rescue_sees_variables_at_the_raise() {
    let x = Var(0);
    let mut b = Builder::<T>::new("r", 2);
    let (n, m) = (b.param(0), b.param(1));
    let one = b.ins(|d| T::Const(d, 1));
    b.def_var(x, one);
    let (handler, exc) = b.new_handler_block();
    let ten = b.ins(|d| T::Const(d, 10));
    let two = b.ins(|d| T::Const(d, 2));
    b.def_var(x, two);
    b.try_ins(handler, |d| T::Div(d, ten, n));
    let three = b.ins(|d| T::Const(d, 3));
    b.def_var(x, three);
    let q = b.try_ins(handler, |d| T::Div(d, ten, m));
    let four = b.ins(|d| T::Add(d, three, q)); // uses the value of a try in its normal successor
    b.def_var(x, four);
    let xv = b.use_var(x);
    b.ret(xv);
    b.seal(handler);
    b.switch_to(handler);
    let xv = b.use_var(x);
    let r = b.ins(|d| T::Add(d, xv, exc));
    b.ret(r);
    let f = checked(b.finish());
    assert_eq!(
        f.to_string(),
        "func r\n\
         b0(v0, v1):\n    v2 = const 1\n    v3 = const 10\n    v4 = const 2\n    v5 = div v3, v0 -> b2, rescue b1(v4)\n\
         b1(v6, v7):\n    v8 = add v7, v6\n    return v8\n\
         b2:\n    v9 = const 3\n    v10 = div v3, v1 -> b3, rescue b1(v9)\n\
         b3:\n    v11 = add v9, v10\n    return v11\n"
    );
    assert_eq!(eval(&f, &[5, 5]), 5);
    assert_eq!(eval(&f, &[0, 5]), 1002);
    assert_eq!(eval(&f, &[5, 0]), 1003);

    let cfg = Cfg::new(&f);
    let lv = Liveness::new(&f, &cfg);
    assert_eq!(live(&lv.live_in[3]), [9]); // v10 is defined on entry to b3, like a parameter
    assert_eq!(live(&lv.live_out[2]), [9]);
    assert_eq!(live(&lv.live_across_term(&f, 2)), [1, 3, 9]); // operands, and x for the handler
    assert!(cfg.dominates(Block(0), Block(1)) && !cfg.dominates(Block(2), Block(1)));

    // The value of a try may not be used in the handler, nor may an ordinary edge enter a handler.
    let mut g = f.clone();
    g.blocks[1].insts[0] = T::Add(Value(8), Value(7), Value(5));
    assert!(verify(&g).unwrap_err().join("\n").contains("uses v5"));
    let mut g = f.clone();
    g.blocks[3].term = Term::Jump(Edge { block: Block(1), args: ArgList::default() });
    assert!(verify(&g).unwrap_err().join("\n").contains("both as a handler"));
}

/// x = p&.+(1) (nil stays nil); x < 10.  Each edge of the branch_nil passes its own x to the join.
#[test]
fn branch_nil_with_edge_arguments() {
    let x = Var(0);
    let mut b = Builder::<T>::new("n", 1);
    let p = b.param(0);
    let (add_b, join) = (b.new_block(), b.new_block());
    b.def_var(x, p);
    b.branch_nil(p, join, add_b);
    b.seal(add_b);
    b.switch_to(add_b);
    let one = b.ins(|d| T::Const(d, 1));
    let s = b.ins(|d| T::Add(d, p, one));
    b.def_var(x, s);
    b.jump(join);
    b.seal(join);
    b.switch_to(join);
    let xv = b.use_var(x);
    let ten = b.ins(|d| T::Const(d, 10));
    let r = b.ins(|d| T::Lt(d, xv, ten));
    b.ret(r);
    let f = checked(b.finish());
    assert_eq!(
        f.to_string(),
        "func n\n\
         b0(v0):\n    branch_nil v0, b2(v0), b1\n\
         b1:\n    v1 = const 1\n    v2 = add v0, v1\n    jump b2(v2)\n\
         b2(v3):\n    v4 = const 10\n    v5 = lt v3, v4\n    return v5\n"
    );
    assert_eq!(eval(&f, &[NIL]), 1); // nil < 10 in this language: the nil edge skipped the add
    assert_eq!(eval(&f, &[9]), 0);
    assert_eq!(eval(&f, &[8]), 1);

    let cfg = Cfg::new(&f);
    let lv = Liveness::new(&f, &cfg);
    assert_eq!(live(&lv.live_out[0]), [0]); // the condition and the nil edge's argument
    assert_eq!(live(&lv.live_in[1]), [0]);
    assert!(cfg.dominates(Block(0), Block(2)) && !cfg.dominates(Block(1), Block(2)));

    // A value of one side used after the join, and an edge with too few arguments, are rejected.
    let mut g = f.clone();
    g.blocks[2].insts[1] = T::Lt(Value(5), Value(3), Value(2));
    assert!(verify(&g).unwrap_err().join("\n").contains("does not dominate"));
    let mut g = f.clone();
    let Term::BranchNil { to, .. } = &mut g.blocks[0].term else { unreachable!() };
    to[0].args = ArgList::default();
    assert!(verify(&g).unwrap_err().join("\n").contains("0 values for 1 parameters"));
}

/// An exception without a handler leaves the function; a caller's handler takes it.
#[test]
fn exception_through_a_call() {
    // f(n) = n < 1 ? 10 / n : (begin; f(n - 1); rescue => e; e + n; end)
    let mut b = Builder::<T>::new("f", 1);
    let n = b.param(0);
    let one = b.ins(|d| T::Const(d, 1));
    let c = b.ins(|d| T::Lt(d, n, one));
    let (base, rec) = (b.new_block(), b.new_block());
    b.branch(c, base, rec);
    b.seal(base);
    b.seal(rec);
    b.switch_to(base);
    let ten = b.ins(|d| T::Const(d, 10));
    let q = b.ins(|d| T::Div(d, ten, n));
    b.ret(q);
    b.switch_to(rec);
    let (handler, exc) = b.new_handler_block();
    let n1 = b.ins(|d| T::Sub(d, n, one));
    let l = b.list(&[n1]);
    let r = b.try_ins(handler, |d| T::Call(d, l));
    b.ret(r);
    b.seal(handler);
    b.switch_to(handler);
    let r = b.ins(|d| T::Add(d, exc, n));
    b.ret(r);
    let f = checked(b.finish());
    assert_eq!(try_eval(&f, &[0]), Err(1000));
    assert_eq!(eval(&f, &[1]), 1001); // f(0) raises, f(1) rescues
    assert_eq!(eval(&f, &[3]), 1001); // f(1)'s value passes through f(2) and f(3)
}
