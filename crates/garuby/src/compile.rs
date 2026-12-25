//! The AST-to-BASSAN compiler.  Local variables become SSA values through the builder's
//! variables; anything not supported yet is a `CompileError` naming the prism node.
//!
//! Exceptions need no run-time state but `$!`: inside `begin ... rescue` every instruction that
//! can raise is emitted as a `Try` with an edge to the handler block.  `ensure` is compiled several times:
//! after the body, in a handler that raises again, and before each `return` / `break` / `next`
//! that leaves it.
//!
//! A block is a function of its own.  The local variables that a block uses (of its own scope or
//! an outer one) live in an environment, the other ones are SSA values.  `break` and `return` in
//! a block are instructions that leave through the handlers like an exception, so `ensure`
//! clauses run on the way and `rescue` clauses do not take them.

use crate::enc::{Enc, Tag};
use crate::code::{Code, SendSite, SiteBlock, SiteForm, Tables, UnitCode, lower, unit_code};
use crate::insn::{ASET, BLOCK_GIVEN, BinaryOp, BlockArg, CheckMatchType, DefinedType, FuncId, HashCopy, Insn, Keywords, Splat, LENGTH, NOT, SIZE, Sym, intern};
use crate::prism::{Cst, ParseResult, Seen};
use crate::prism_ast::{self as pa, Kind, Node};
use crate::value::{ClassId, Value as V};
use bassan::{ArgList, Block, Builder, Func, Inst, Term, Value, Var};
use std::collections::HashSet;

type HashMap<K, V> = crate::insn::FxMap<K, V>;
/// The string literals: their numbers by their bytes and encoding.
type StringIds = std::collections::HashMap<(Vec<u8>, u32), u32, std::hash::BuildHasherDefault<crate::insn::NameHasher>>;

/// What the interpreter needs to know of a function besides its code.
#[derive(Clone, Copy, Debug)]
pub struct FuncInfo {
    /// The frame slots after the registers: 1 in a block (the environment it was made in).
    pub nenv: u32,
    pub block: bool,
    /// The required parameters: those before the first optional one and those after
    /// the optional ones or `*rest` (`npost`).
    pub nrequired: u32,
    pub npost: u32,
    /// How many blocks deep the function is (0: not a block).  A block's name is the name of
    /// the method or body it is in.
    pub block_level: u32,
    /// A parameter is `*rest` (the last one, or the one before the keywords).
    pub rest: bool,
    /// As in `Code`.
    pub kw: bool,
    pub nkw: u32,
    /// The names of the keywords (a list of `Vm::kw_lists`), the first `nkwreq` of them required;
    /// after their parameters is one for `**rest` (`kwrest`).
    pub kw_names: u32,
    pub nkwreq: u32,
    pub kwrest: bool,
    /// It is an anonymous one: nil if nothing comes to it.
    pub kwanon: bool,
    /// It is that of `...`.
    pub dots: bool,
    /// `**nil`.
    pub nokey: bool,
    /// A block's `&b`: the last parameter, the Proc of the block given to the block (or nil).
    pub block_param: bool,
    /// A block of internal code whose parameter is `__pv` or `__mv` (docs/enumerator.md): it
    /// takes the values of one yield packed as CRuby's rb_enum_values_pack.  `__mv`
    /// (`values`): its `yield(__mv)` gives the block of its method those values as they came.
    pub pack: bool,
    pub values: bool,
    /// A class or module body, or that of `class << x`: a `return` in a block of it goes on to
    /// the method around it (`Vm::return_home`).
    pub class_body: bool,
    /// The source file (an index into `Program::files`).
    pub file: u32,
}

/// A parameter of a method or block.
#[derive(Clone)]
struct Param<'a> {
    /// `None`: `it`, an anonymous `*`, or the keywords.
    name: Option<Cst>,
    /// The default of an optional parameter.
    default: Option<&'a Node>,
    kind: ParamKind,
    /// `Keywords`: each keyword and its default (`None`: required).
    keywords: Vec<(Cst, Option<&'a Node>)>,
    /// `Keywords`: `**name` (`Some(None)`: `**` without a name).
    keyword_rest: Option<Option<Cst>>,
    /// A required parameter that is destructured (`def f((a, b))`): its `MultiTargetNode`.  In
    /// the block of `for t in c`: the target `t` (or each of `for a, *b in c`), assigned the argument.
    pattern: Option<&'a Node>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ParamKind {
    Positional,
    Rest,
    /// A required one after the optional ones or `*rest` (`def f(a, *r, b)`).
    Post,
    /// After the positional ones: the keywords, a register each (`Param::width`).
    Keywords,
    /// `&b`, last.  In a method it is not an argument of the function (`b` is the method's
    /// block as a Proc); in a block it is the last one.
    Block,
}

impl<'a> Param<'a> {
    fn positional(name: Option<Cst>, default: Option<&'a Node>) -> Self { Param { name, default, kind: ParamKind::Positional, keywords: Vec::new(), keyword_rest: None, pattern: None } }
    fn rest(name: Option<Cst>) -> Self { Param { kind: ParamKind::Rest, ..Param::positional(name, None) } }
    /// The registers it takes.
    fn width(&self) -> usize { if self.kind == ParamKind::Keywords { self.keywords.len() + matches!(self.keyword_rest, Some(Some(_))) as usize } else { 1 } }
    /// Its keywords in the order of their registers: the required ones first.
    fn keyword_order(&self) -> impl Iterator<Item = (Cst, Option<&'a Node>)> + '_ { self.keywords.iter().filter(|k| k.1.is_none()).chain(self.keywords.iter().filter(|k| k.1.is_some())).copied() }
}

/// One source file compiled (the prelude, the script, a file `require` read): docs/require.md 1.3.
/// Its function ids, send sites, class definitions and strings are numbered after those of the
/// units before it (`CompileState`), so that the VM appends its tables to its own.
pub struct Unit {
    /// The source file: its index in `Vm::files`, and its name there.
    pub file: u32,
    pub path: String,
    /// The top level.
    pub main: FuncId,
    /// Its functions are `first_func ..`; `funcs` is for `--dump` and the JIT's input
    /// (docs/jit.md 2.1), the interpreter runs `codes`.
    pub first_func: u32,
    pub funcs: Vec<Func<Insn>>,
    /// JIT mode: `maps[i]` is what `lower` decided for `funcs[i]` (empty otherwise).
    pub maps: Vec<crate::code::LowerMap>,
    pub infos: Vec<FuncInfo>,
    /// `codes[i]` is the executable form of `funcs[i]`.
    pub codes: Vec<UnitCode>,
    /// The `def`s that are compiled when they are first called (docs/lazy-compile.md), and the parse they are in.
    pub deferred: HashMap<u32, DeferredDef>,
    pub source: Option<ParseResult>,
    /// What it was compiled with: so are they.
    pub settings: Settings,
    /// One per send (site `first_site + i`); also the number of inline caches.
    pub first_site: u32,
    pub sites: Vec<SendSite>,
    /// (name, body, is a module) of each `define_class` (`first_class_def + i`).
    pub first_class_def: u32,
    pub class_defs: Vec<crate::code::ClassDef>,
    /// Its `get/set_instance_variable` caches are `first_ivc ..` (`nivcs` of them).
    pub first_ivc: u32,
    pub nivcs: u32,
    /// The bytes of the string literals new in this unit (`new_string`, `first_string + i`).
    pub first_string: u32,
    pub strings: Vec<(Vec<u8>, Tag)>,
    /// The lists of keyword names new in this unit (`Keywords::Names`, `Code::kw_names`).
    pub kw_lists: Vec<Box<[Sym]>>,
    /// Its Regexp literals without interpolations: the source, its encoding, the options.
    pub regexps: Vec<(Vec<u8>, Tag, u8)>,
    /// Its long Array literals of immediates (`dup_array`, `first_array + i`).
    pub arrays: Vec<Box<[V]>>,
    /// What compiling them warned of: the line, the message, for `$VERBOSE` only?
    pub warnings: Vec<(u32, String, bool)>,
    /// It has a Regexp literal or a `/#{x}/o`: each `eval` of the same text has its own.
    pub once: bool,
    /// Of each `def`'s function: its parameters as `Method#inspect` shows them, and its line.
    pub sigs: HashMap<u32, (String, u32)>,
    /// Of each function but the prelude's: its locals, for `binding` (docs/eval.md 3.1).
    pub scopes: HashMap<u32, ScopeInfo>,
    /// The functions rewritten by `refine_func` (docs/refinements.md), and whether each calls
    /// `using` itself.
    pub refined: Vec<(FuncId, bool)>,
}

/// What the compiler is told of a file, or finds in all of it, and the code of a `def` depends on.  One value, which the
/// unit keeps: a `def` compiled later is compiled with it, whole (docs/lazy-compile.md 5).  A setting of a file goes here,
/// not in `Compiler`.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// The prelude or an `<internal:...>` source: `|__pv|` / `|__mv|` blocks pack (`FuncInfo::pack`).
    internal: bool,
    /// The names of `MARK_NAMES` the file has (the prelude: none): a function with such a call
    /// keeps all its locals in its environment (docs/eval.md 2.3).
    marks: Vec<Cst>,
}

impl Settings {
    /// Of the file `path`; of an eval's code (None).
    fn of(pr: &ParseResult, file: u32, path: Option<&str>) -> Self {
        let internal = file == PRELUDE || path.is_some_and(|p| p.starts_with("<internal:"));
        let marks = if file == PRELUDE { Vec::new() } else { pr.constants.iter().enumerate().filter(|(_, b)| MARK_NAMES.contains(b)).map(|(i, _)| i as Cst).collect() };
        Settings { internal, marks }
    }
}

/// A `def` that is not compiled yet: its `funcs`, `codes` have only what a caller may ask of its parameters.
#[derive(Clone, Copy, Debug)]
pub struct DeferredDef {
    /// `Deferred::at`
    at: u32,
    /// It is in a scope with refinements.
    refined: bool,
}

/// Where a local variable of a function lives: the slot of its own environment, or a register.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Env(u32),
    Reg,
}

/// A function's locals for `binding` and `eval` (docs/eval.md 3.1): a side table, not `FuncInfo`,
/// which the call path reads.
#[derive(Debug, Clone)]
pub struct ScopeInfo {
    /// The function around a block; None for a method, class body or top level.
    pub parent: Option<FuncId>,
    /// Its named locals in the order of prism's table (not the hidden ones).
    pub locals: Vec<(Sym, Slot)>,
    /// The register of its own environment (the `new_env` value, written in the entry block).
    /// `lower` keeps it in this register while the frame lives (docs/design.md 6.6).
    pub env_reg: Option<u32>,
    /// Its environment is the one it is given, not one it makes (eval's top level with locals).
    pub own_env: bool,
    /// The block of a `for` loop: no scope of prism's.
    pub for_body: bool,
    /// A method's parameters by name (not `&b`), for `super` without arguments in an eval of it.
    pub zsuper: Option<Vec<ZsuperParam>>,
}

/// A parameter of a method as `ScopeInfo::zsuper` keeps it: the anonymous `*` / `**` by those
/// names (`hidden_name`); a name of None is no name.
#[derive(Debug, Clone)]
pub struct ZsuperParam {
    kind: ParamKind,
    name: Option<Sym>,
    keywords: Vec<Sym>,
    keyword_rest: Option<Option<Sym>>,
}

impl std::fmt::Display for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, (func, info)) in self.funcs.iter().zip(&self.infos).enumerate() {
            writeln!(f, "; func{}: {} values, environment {}\n{func}", self.first_func as usize + i, func.num_values, info.nenv)?;
        }
        Ok(())
    }
}

/// What the compilation of one unit leaves to the next (docs/require.md 2): the numbers given
/// so far, the string literals (shared by all units), and `opt`.
pub struct CompileState {
    /// Emit the `opt_*` instructions.
    pub opt: bool,
    /// Lower for the JIT: the counting ops, and the maps of `Unit::maps` (docs/jit.md 4.5).
    pub jit: bool,
    next_func: u32,
    nsites: u32,
    nclass_defs: u32,
    nivcs: u32,
    nkw_lists: u32,
    strings: StringIds,
    nregexps: u32,
    narrays: u32,
    /// The lowest native stack address the compiler's recursion may reach (0: unchecked); set
    /// by the caller, as a Fiber's stack is much smaller than the main thread's.
    pub native_floor: usize,
    /// Compile the bodies of methods when they are read (`GARUBY_EAGER_COMPILE=1`, `--dump`).
    pub eager: bool,
}

impl CompileState {
    pub fn new(opt: bool) -> Self { CompileState { opt, jit: false, next_func: 0, nsites: 0, nclass_defs: 0, nivcs: 0, nkw_lists: 0, strings: StringIds::default(), nregexps: 0, narrays: 0, native_floor: 0, eager: std::env::var("GARUBY_EAGER_COMPILE").is_ok_and(|v| v == "1") } }
}

#[derive(Debug)]
pub struct CompileError {
    pub line: u32,
    pub msg: String,
    /// The nesting ran into `CompileState::native_floor`: the caller raises SystemStackError.
    pub too_deep: bool,
    /// The program is wrong (a SyntaxError), not only unsupported.
    pub syntax: bool,
}

type Result<T> = std::result::Result<T, CompileError>;

/// The hidden locals of the anonymous `*` and `**` parameters, and the two of `...`: names that are no constant of the
/// parse.  Only `g(...)` and `super` read those of `...` (what they hold: `Vm::enter_dots`).
const ANON_REST: Cst = u32::MAX - 1;
const ANON_KWREST: Cst = u32::MAX - 2;
const DOTS_REST: Cst = u32::MAX - 11;
const DOTS_KWREST: Cst = u32::MAX - 12;
const HIDDEN: [Cst; 4] = [ANON_REST, ANON_KWREST, DOTS_REST, DOTS_KWREST];

/// The hidden local of the state of the flip-flop node `id` (`flip_flop_name`): names that are no
/// constant of the parse.
const FLIP_FLOP_BASE: Cst = u32::MAX - 16;
fn flip_flop_name(id: u32) -> Cst { FLIP_FLOP_BASE - id }

/// A parameter without a name in a signature (`|(a, b)|`, `it`); not "_", a real name.
const PATTERN_PARAM: &str = "\u{1}";

/// `Vm::files` index of the prelude and of the script.
pub const PRELUDE: u32 = 0;
pub const SCRIPT: u32 = 1;

/// The name of the top level of a file that `require` or `load` reads (in backtraces).
pub const TOP_REQUIRED: &str = "<top (required)>";

/// Compiles the parsed file `path` (`Vm::files` index `file`) into a unit, its top level named
/// `label`.  Without `st.opt` every operator, `!` and `block_given?` is a `send` (the same program).
pub fn compile_unit(st: &mut CompileState, pr: ParseResult, file: u32, path: &str, label: &str) -> Result<Unit> {
    // `name` assumes UTF-8 names (the source encoding is not kept); refuse others here, not with a panic
    if file != PRELUDE && pr.constants.iter().any(|b| std::str::from_utf8(b).is_err()) {
        return Err(CompileError { too_deep: false, syntax: false, line: 1, msg: "not supported yet: a name that is not UTF-8 (source encoding)".into() });
    }
    let first_string = st.strings.len() as u32;
    let mut c = Compiler::new(st, &pr, file, Settings::of(&pr, file, Some(path)));
    let Kind::ProgramNode { locals, statements } = &pr.root.kind else { panic!("the root is not a ProgramNode") };
    c.begin_in_file = file != PRELUDE && has_begin(statements);
    let main = c.new_func();
    let r = c.function(main, label, Scope::Method, 0, Definee::Object, &[], locals, Some(statements), false);
    st.strings = std::mem::take(&mut c.strings);
    // (as `compile_eval`)
    let f = r.inspect_err(|_| st.strings.retain(|_, i| *i < first_string))?;
    c.put_func(main, f);
    assert!(c.envs.is_empty() && c.method_params.is_empty(), "compiler state left after a top level");
    let unit = c.finish(st, path, main, first_string);
    Ok(unit.with_source(pr))
}

/// Compiles the `def` `id` of `u`, deferred until now, into a unit of its own of the same file: its `main` is the method.
pub fn compile_deferred(st: &mut CompileState, u: &Unit, id: FuncId) -> Result<Unit> {
    let d = u.deferred[&id.0];
    let source = u.source.as_ref().expect("a deferred def has its source");
    let too_deep = || CompileError { line: 0, msg: "stack level too deep".into(), too_deep: true, syntax: false };
    let pr = source.read_def(d.at, st.native_floor).ok_or_else(too_deep)?;
    let Kind::DefNode { name, parameters, body, locals, .. } = &pr.root.kind else { panic!("a deferred def is a DefNode") };
    let first_string = st.strings.len() as u32;
    let mut c = Compiler::new(st, &pr, u.file, u.settings.clone());
    c.refined = d.refined;
    let main = c.new_func();
    let r = match parameters.as_deref() {
        Some(p) => c.params(p),
        None => Ok(Vec::new()),
    };
    let r = r.and_then(|params| c.function(main, c.name(*name), Scope::Method, 0, Definee::Unknown, &params, locals, body.as_deref(), false));
    st.strings = std::mem::take(&mut c.strings);
    // (as `compile_eval`)
    let f = r.inspect_err(|_| st.strings.retain(|_, i| *i < first_string))?;
    c.put_func(main, f);
    let unit = c.finish(st, &u.path, main, first_string);
    Ok(unit.with_source(pr))
}

impl Unit {
    /// Keeps the parse if a `def` of it is still to be compiled.
    fn with_source(mut self, pr: ParseResult) -> Unit {
        if !self.deferred.is_empty() {
            self.source = Some(pr.without_root());
        }
        self
    }
}

/// The top level `statements` has a `BEGIN { }`.
fn has_begin(statements: &Node) -> bool { matches!(&statements.kind, Kind::StatementsNode { body } if body.iter().any(|s| matches!(s.kind, Kind::PreExecutionNode { .. }))) }

fn has_using_literal(n: &Node) -> bool {
    match &n.kind {
        Kind::SymbolNode { unescaped } | Kind::StringNode { unescaped } if unescaped == b"using" => true,
        _ => n.any_child(&mut has_using_literal),
    }
}

/// `n` has a call `using(m)` (of self), or one that may be: `send(:using, m)`, `method("using")`, and with
/// `dynamic` (the file has the literal somewhere) `send(name, m)`; in the scope of `n` only, or (`deep`)
/// in the method, class and module bodies in it too.
fn names_using(n: &Node, pr: &ParseResult, deep: bool, dynamic: bool) -> bool {
    let named = |a: &Option<Box<Node>>| match a.as_deref() {
        Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) => match arguments.first().map(|a| &a.kind) {
            Some(Kind::SymbolNode { unescaped } | Kind::StringNode { unescaped }) => unescaped == b"using",
            Some(_) => dynamic,
            None => false,
        },
        _ => false,
    };
    match &n.kind {
        Kind::DefNode { .. } | Kind::ClassNode { .. } | Kind::ModuleNode { .. } | Kind::SingletonClassNode { .. } if !deep => false,
        Kind::CallNode { name, receiver, arguments, .. } if pr.constants[*name as usize] == *b"using" && one_arg_of_self(receiver, arguments) => true,
        Kind::CallNode { name, arguments, .. } if matches!(&pr.constants[*name as usize][..], b"send" | b"__send__" | b"public_send" | b"method") && named(arguments) => true,
        _ => n.any_child(&mut |c| names_using(c, pr, deep, dynamic)),
    }
}

/// A call without a receiver or with `self`, and with one argument (`using m`, `refine(c) { }`).
fn one_arg_of_self(receiver: &Option<Box<Node>>, arguments: &Option<Box<Node>>) -> bool {
    matches!(receiver.as_deref(), None | Some(Node { kind: Kind::SelfNode, .. })) && matches!(arguments.as_deref(), Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) if arguments.len() == 1)
}

/// Rewrites `f`, a function in a scope with refinements (docs/refinements.md): every call is a
/// `send` that looks the method up with them (no `opt_*`), the `to_s` of an interpolation too.
fn refine_func(f: &mut Func<Insn>) {
    let Func { blocks, pool, num_values, .. } = f;
    let mut send = |dst, recv, mid, args: &[Value], cache, fcall| {
        let start = pool.len() as u32;
        pool.extend_from_slice(args);
        Insn::Send { dst, recv, mid, args: ArgList { start, len: args.len() as u32 }, cache, vcall: false, fcall, block: BlockArg::None, splat: Splat::No, kw: Keywords::None, refined: true }
    };
    let insts = blocks.iter_mut().flat_map(|b| {
        let last = match &mut b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        b.insts.iter_mut().chain(last)
    });
    for i in insts {
        match i {
            Insn::Send { refined, .. } => *refined = true,
            Insn::Binary { op, dst, recv, arg, cache, fcall } => *i = send(*dst, *recv, op.sym(), &[*arg], *cache, *fcall),
            Insn::Aset { recv, idx, val, cache, fcall } => {
                *num_values += 1;
                *i = send(Value(*num_values - 1), *recv, ASET, &[*idx, *val], *cache, *fcall);
            }
            Insn::Not { dst, recv, cache, fcall } => *i = send(*dst, *recv, NOT, &[], *cache, *fcall),
            Insn::BlockGiven { dst, recv, cache } => *i = send(*dst, *recv, BLOCK_GIVEN, &[], *cache, true),
            Insn::Size { dst, recv, cache, length } => *i = send(*dst, *recv, if *length { LENGTH } else { SIZE }, &[], *cache, false),
            Insn::ToS(dst, v) => *i = Insn::ToSRefined(*dst, *v),
            _ => {}
        }
    }
}

/// The functions made in `f`: of its blocks, its `def`s, its class bodies.
pub fn functions_in(f: &Func<Insn>) -> Vec<FuncId> {
    let mut ids = Vec::new();
    let mut look = |i: &Insn| match i {
        Insn::Send { block: BlockArg::Literal(id, _), .. } | Insn::Super { block: BlockArg::Literal(id, _), .. } => ids.push(*id),
        Insn::NewLambda(_, id, _) | Insn::DefineMethod { func: id, .. } | Insn::DefineSingletonMethod { func: id, .. } | Insn::DefineClass { body: id, .. } | Insn::SingletonClass { body: id, .. } => ids.push(*id),
        _ => {}
    };
    for b in &f.blocks {
        b.insts.iter().for_each(&mut look);
        if let Term::Try { inst, .. } = &b.term {
            look(inst);
        }
    }
    ids
}

/// A copy of the function `id` and of those in it, rewritten by `refine_func`, as a unit of
/// its own (`Refinement#import_methods`: the methods run with the refinements of the `refine`
/// block, which their own scope does not have).  Its `main` is the copy.  `of`: the unit of a function's body, and its id
/// there.
pub fn refined_copy<'u>(st: &mut CompileState, of: &dyn Fn(FuncId) -> (&'u Unit, FuncId), id: FuncId, file: u32) -> Unit {
    let u = of(id).0;
    let home = |id: FuncId| {
        let (u, id) = of(id);
        (u, (id.0 - u.first_func) as usize)
    };
    let mut olds = vec![id];
    let mut i = 0;
    while i < olds.len() {
        let (u, k) = home(olds[i]);
        olds.extend(functions_in(&u.funcs[k]));
        i += 1;
    }
    let first_func = st.next_func;
    let new_id = |old: FuncId| olds.iter().position(|&o| o == old).map(|i| FuncId(first_func + i as u32));
    let first_site = st.nsites;
    let mut ncaches = first_site;
    let mut funcs = Vec::new();
    for &old in &olds {
        let (u, k) = home(old);
        let mut f = u.funcs[k].clone();
        let mut renumber = |i: &mut Insn| match i {
            Insn::Send { cache, block, .. } | Insn::Super { cache, block, .. } => {
                *cache = ncaches;
                ncaches += 1;
                if let BlockArg::Literal(id, _) = block {
                    *id = new_id(*id).expect("a block of the function");
                }
            }
            Insn::Binary { cache, .. } | Insn::Aset { cache, .. } | Insn::Not { cache, .. } | Insn::BlockGiven { cache, .. } | Insn::Size { cache, .. } => {
                *cache = ncaches;
                ncaches += 1;
            }
            Insn::NewLambda(_, id, _) | Insn::DefineMethod { func: id, .. } | Insn::DefineSingletonMethod { func: id, .. } | Insn::DefineClass { body: id, .. } | Insn::SingletonClass { body: id, .. } => {
                *id = new_id(*id).expect("a body in the function");
            }
            _ => {}
        };
        for b in &mut f.blocks {
            b.insts.iter_mut().for_each(&mut renumber);
            if let Term::Try { inst, .. } = &mut b.term {
                renumber(inst);
            }
        }
        refine_func(&mut f);
        funcs.push(f);
    }
    let infos: Vec<FuncInfo> = olds.iter().map(|&o| {
        let (u, k) = home(o);
        FuncInfo { file, ..u.infos[k] }
    }).collect();
    let mut tables = Tables { first_site, sites: vec![None; (ncaches - first_site) as usize], first_class_def: st.nclass_defs, class_defs: Vec::new(), first_ivc: st.nivcs, nivcs: 0 };
    let mut maps = Vec::new();
    let (mut scopes, mut sigs) = (HashMap::default(), HashMap::default());
    let (mut deferred, mut source) = (HashMap::default(), None);
    let codes = funcs.iter().zip(&infos).zip(&olds).map(|((f, i), old)| {
        let new = new_id(*old).unwrap().0;
        let (u, old) = of(*old);
        // (one that cannot be compiled raises when it is called, as the original)
        let (code, reg) = if let Some(d) = u.deferred.get(&old.0) {
            deferred.insert(new, DeferredDef { refined: true, ..*d });
            source = u.source.as_ref();
            maps.extend(st.jit.then(crate::code::LowerMap::default));
            (Code::deferred(f, i), Vec::new())
        } else {
            let (code, reg, map) = lower(f, i, &mut tables, st.jit);
            maps.extend(map);
            (code, reg)
        };
        if let Some(s) = u.scopes.get(&old.0) {
            let mut s = s.clone();
            s.parent = s.parent.map(|p| olds.iter().position(|&o| of(o).1 == p).map_or(p, |i| FuncId(first_func + i as u32)));
            // (the value of the `new_env`, as `finish`)
            s.env_reg = s.env_reg.and_then(|_| f.blocks[0].insts.iter().find_map(|i| if let Insn::NewEnv(d, ..) = i { Some(reg[d.index()]) } else { None }));
            scopes.insert(new, s);
        }
        if let Some(s) = u.sigs.get(&old.0) {
            sigs.insert(new, s.clone());
        }
        unit_code(code)
    }).collect();
    st.next_func = first_func + funcs.len() as u32;
    st.nsites = ncaches;
    st.nclass_defs += tables.class_defs.len() as u32;
    st.nivcs += tables.nivcs;
    let unused = SendSite { mid: Sym(0), args: Default::default(), form: SiteForm::Call, fcall: false, block: SiteBlock::None, splat: Splat::No, kw: crate::code::KwCode::NONE };
    let sites = tables.sites.into_iter().map(|s| s.unwrap_or(unused)).collect();
    let refined = olds.iter().map(|&o| (new_id(o).unwrap(), of(o).0.refined.contains(&(of(o).1, true)))).collect();
    let main = FuncId(first_func);
    Unit { file, path: u.path.clone(), main, first_func, funcs, maps, infos, codes, first_site, sites, first_class_def: tables.first_class_def, class_defs: tables.class_defs, first_ivc: tables.first_ivc, nivcs: tables.nivcs, first_string: st.strings.len() as u32, strings: Vec::new(), kw_lists: Vec::new(), regexps: Vec::new(), arrays: Vec::new(), warnings: Vec::new(), once: u.once, sigs, scopes, refined, deferred, source: source.map(ParseResult::share), settings: u.settings.clone() }
}

/// The scopes around the code of an `eval` (docs/eval.md 3.3).
pub struct EvalOuter {
    /// Outermost first: each scope's named locals and whether it has an environment (a step of
    /// the chain).  No `for` blocks (prism does not count them).
    pub layers: Vec<(Vec<(Sym, Slot)>, bool)>,
    /// The function the Binding is of: the parent of eval's top level.
    pub parent: FuncId,
    /// The caller's function name and block level: eval's top level has its label (docs/eval.md 4.3).
    pub name: String,
    pub block_level: u32,
    /// The caller's label, for the message of a local kept in a register.
    pub label: String,
    /// The parameters of the method the scopes are in (None: not in a method).
    pub zsuper: Option<Vec<ZsuperParam>>,
    /// The Binding's lexical scope has refinements (docs/refinements.md).
    pub refined: bool,
}

/// The constant of the name `n` of an outer scope in an eval's parse; the anonymous `*` / `**` are
/// the hidden locals (`&` is no local).
fn eval_cst(csts: &HashMap<&[u8], Cst>, n: Sym) -> Option<Cst> {
    match &*n.name() {
        "*" => Some(ANON_REST),
        "**" => Some(ANON_KWREST),
        "..." => Some(DOTS_REST),
        "...**" => Some(DOTS_KWREST),
        "&" => None,
        name => csts.get(name.as_bytes()).copied(),
    }
}

/// The name of a hidden local in `ScopeInfo` (CRuby's local table has these).
fn hidden_name(c: Cst) -> Option<&'static str> {
    match c {
        ANON_REST => Some("*"),
        ANON_KWREST => Some("**"),
        DOTS_REST => Some("..."),
        DOTS_KWREST => Some("...**"),
        _ => None,
    }
}

/// Compiles the parsed code of an `eval`: its top level is a block whose environment (all its
/// locals) the caller makes, the Binding's as its parent.  Also returns that environment's size
/// (0: the top level runs in the Binding's).
pub fn compile_eval(st: &mut CompileState, pr: ParseResult, file: u32, path: &str, outer: &EvalOuter) -> Result<(Unit, u32)> {
    if pr.constants.iter().any(|b| std::str::from_utf8(b).is_err()) {
        return Err(CompileError { too_deep: false, syntax: false, line: 1, msg: "not supported yet: a name that is not UTF-8 (source encoding)".into() });
    }
    let first_string = st.strings.len() as u32;
    let mut c = Compiler::new(st, &pr, file, Settings::of(&pr, file, None));
    let csts: HashMap<&[u8], Cst> = pr.constants.iter().enumerate().map(|(i, b)| (&b[..], i as Cst)).collect();
    for (names, has_env) in &outer.layers {
        let (mut env, mut regs) = (HashMap::default(), HashSet::new());
        for &(n, slot) in names {
            let Some(c) = eval_cst(&csts, n) else { continue };
            match slot {
                Slot::Env(i) => {
                    env.insert(c, i);
                }
                Slot::Reg => {
                    regs.insert(c);
                }
            }
        }
        // `var_in` counts the scopes with a non-empty map as the steps of the chain.
        if *has_env && env.is_empty() {
            env.insert(EVAL_STEP, 0);
        }
        c.envs.push(env);
        c.for_envs.push(false);
        c.eval_regs.push(regs);
    }
    c.refined = outer.refined;
    c.eval_top = true;
    c.eval_label = outer.label.clone();
    // `super` without arguments passes the method's parameters: by the names of this parse.
    if let Some(ps) = &outer.zsuper {
        let cst = |n: Option<Sym>| n.and_then(|n| eval_cst(&csts, n));
        let mut params = Vec::new();
        for p in ps {
            let (name, keyword_rest) = (cst(p.name), p.keyword_rest.map(cst));
            let keywords: Vec<(Cst, Option<&Node>)> = p.keywords.iter().filter_map(|&k| cst(Some(k))).map(|k| (k, None)).collect();
            let lost = p.name.is_some() != name.is_some() || keywords.len() != p.keywords.len() || p.keyword_rest.is_some_and(|r| r.is_some() != keyword_rest.flatten().is_some());
            if lost || p.kind != ParamKind::Keywords && name.is_none() {
                c.eval_zsuper = Some("super without arguments in eval of a method with a destructured parameter");
                params.clear();
                break;
            }
            params.push(Param { name, default: None, kind: p.kind, keywords, keyword_rest, pattern: None });
        }
        if c.eval_zsuper.is_none() {
            c.method_params.push(params);
        }
    }
    let Kind::ProgramNode { locals, statements } = &pr.root.kind else { panic!("the root is not a ProgramNode") };
    c.begin_in_file = has_begin(statements);
    let main = c.new_func();
    let r = c.function(main, &outer.name, Scope::Block, outer.block_level, Definee::Unknown, &[], locals, Some(statements), false);
    st.strings = std::mem::take(&mut c.strings);
    // The program goes on after an error: forget the strings of the unit that will not be.
    let f = r.inspect_err(|_| st.strings.retain(|_, i| *i < first_string))?;
    c.put_func(main, f);
    let info = c.scopes.get_mut(&main.0).expect("eval's top level has its ScopeInfo");
    info.parent = Some(outer.parent);
    let hidden = if c.flip_flop_in_file { flip_flops(Some(statements)).len() } else { 0 };
    let size = (info.locals.len() + hidden) as u32;
    info.own_env = size > 0;
    c.envs.clear();
    c.for_envs.clear();
    c.method_params.clear();
    let unit = c.finish(st, path, main, first_string);
    Ok((unit.with_source(pr), size))
}

impl<'a> Compiler<'a> {
    fn new(st: &mut CompileState, pr: &'a ParseResult, file: u32, settings: Settings) -> Self {
        let first_func = st.next_func;
        let mut c = Compiler { pr, file, settings, opt: st.opt, refined: false, refined_funcs: Vec::new(), using_in_file: false, dynamic_using: false, first_func, funcs: Vec::new(), ncaches: st.nsites, native_floor: st.native_floor, envs: Vec::new(), for_envs: Vec::new(), strings: std::mem::take(&mut st.strings), new_strings: Vec::new(), first_kw_list: st.nkw_lists, kw_lists: Vec::new(), first_regexp: st.nregexps, regexps: Vec::new(), first_array: st.narrays, arrays: Vec::new(), warnings: Vec::new(), once: false, enc: Enc::find(pr.encoding.as_bytes()).unwrap_or(Enc::UTF8), method_params: Vec::new(), body_exits: Vec::new(), redo_in_file: false, flip_flop_in_file: false, begin_in_file: false, pre_targets: HashMap::default(), sigs: HashMap::default(), scopes: HashMap::default(), scope_ids: Vec::new(), eval_top: false, eval_regs: Vec::new(), eval_label: String::new(), eval_zsuper: None, toplevel_binding: false, proc_binding: false, deferred: HashMap::default(), deferring: false };
        // The prelude has no `redo`: looking for it there would cost every run.
        c.redo_in_file = file != PRELUDE && any_redo(&pr.root);
        c.flip_flop_in_file = file != PRELUDE && any_flip_flop(&pr.root);
        // (a deferred `def` has no `using`)
        if file != PRELUDE && !pr.part {
            // The switches of docs/eval.md 7 questions 3 and 2.
            c.toplevel_binding = file == SCRIPT && (TOPLEVEL_BINDING_ALWAYS || pr.constants.iter().any(|b| b == b"TOPLEVEL_BINDING"));
            // (`send(name, m)` may be a `using` if the file has the name as a literal)
            // (`prism::read_serialized` looked for it before it passed over a body)
            let dynamic = !pr.deferred && has_using_literal(&pr.root);
            c.dynamic_using = dynamic;
            c.using_in_file = !pr.deferred && names_using(&pr.root, pr, true, dynamic);
            c.proc_binding = PROC_BINDING_ALL_LOCALS && pr.constants.iter().any(|b| b == b"binding");
        }
        c
    }

    /// The unit of the functions compiled, `main` its top level.
    fn finish(self, st: &mut CompileState, path: &str, main: FuncId, first_string: u32) -> Unit {
        let (file, first_func) = (self.file, self.first_func);
        let c = self;
        let (mut funcs, infos): (Vec<Func<Insn>>, Vec<FuncInfo>) = c.funcs.into_iter().map(Option::unwrap).unzip();
        let first_site = st.nsites;
        let ncaches = c.ncaches;
        for &(id, _) in &c.refined_funcs {
            refine_func(&mut funcs[(id.0 - first_func) as usize]);
        }
        let mut tables = Tables { first_site, sites: vec![None; (ncaches - first_site) as usize], first_class_def: st.nclass_defs, class_defs: Vec::new(), first_ivc: st.nivcs, nivcs: 0 };
        let mut scopes = c.scopes;
        let mut maps = Vec::new();
        let codes = funcs.iter().zip(&infos).enumerate().map(|(k, (f, i))| {
            if c.deferred.contains_key(&(first_func + k as u32)) {
                maps.extend(st.jit.then(crate::code::LowerMap::default));
                return unit_code(Code::deferred(f, i));
            }
            let (code, reg, map) = lower(f, i, &mut tables, st.jit);
            maps.extend(map);
            // `env_reg` was the value of the `new_env`: now its register.
            if let Some(s) = scopes.get_mut(&(first_func + k as u32)) && let Some(r) = s.env_reg {
                s.env_reg = Some(reg[r as usize]);
            }
            unit_code(code)
        }).collect();
        st.next_func = first_func + funcs.len() as u32;
        st.nsites = ncaches;
        st.nregexps += c.regexps.len() as u32;
        st.narrays += c.arrays.len() as u32;
        st.nclass_defs += tables.class_defs.len() as u32;
        st.nivcs += tables.nivcs;
        st.nkw_lists += c.kw_lists.len() as u32;
        // A send in code that nothing reaches was dropped by the builder: its site stays unused.
        let unused = SendSite { mid: Sym(0), args: Default::default(), form: SiteForm::Call, fcall: false, block: SiteBlock::None, splat: Splat::No, kw: crate::code::KwCode::NONE };
        let sites = tables.sites.into_iter().map(|s| s.unwrap_or(unused)).collect();
        Unit { file, path: path.to_string(), main, first_func, funcs, maps, infos, codes, first_site, sites, first_class_def: tables.first_class_def, class_defs: tables.class_defs, first_ivc: tables.first_ivc, nivcs: tables.nivcs, first_string, strings: c.new_strings, kw_lists: c.kw_lists, once: c.once || !c.regexps.is_empty(), regexps: c.regexps, arrays: c.arrays, warnings: c.warnings, sigs: c.sigs, scopes, refined: c.refined_funcs, settings: c.settings, deferred: c.deferred, source: None }
    }
}

struct Compiler<'a> {
    pr: &'a ParseResult,
    settings: Settings,
    /// The file being compiled (its index in `Vm::files`).
    file: u32,
    /// Emit the `opt_*` instructions (`compile_unit`).
    opt: bool,
    /// The functions of this unit: `funcs[i]` is `FuncId(first_func + i)`.
    first_func: u32,
    funcs: Vec<Option<(Func<Insn>, FuncInfo)>>,
    ncaches: u32,
    native_floor: usize,
    /// The environments of the scopes around the code being compiled, innermost last: the
    /// index of each variable that lives there.  A method or class body starts a new list.
    envs: Vec<HashMap<Cst, u32>>,
    /// Of each of `envs`: it is the block of a `for` loop, which prism does not count in the
    /// depth of a variable.
    for_envs: Vec<bool>,
    /// The index of each string literal of all units so far; those new in this one.
    strings: StringIds,
    new_strings: Vec<(Vec<u8>, Tag)>,
    /// The lists of keyword names of this unit, numbered from `first_kw_list`.
    first_kw_list: u32,
    kw_lists: Vec<Box<[Sym]>>,
    first_regexp: u32,
    once: bool,
    warnings: Vec<(u32, String, bool)>,
    regexps: Vec<(Vec<u8>, Tag, u8)>,
    first_array: u32,
    arrays: Vec<Box<[V]>>,
    /// The source's encoding.
    enc: Enc,
    /// The parameters of the method bodies (and other method scopes) around, innermost last:
    /// what `super` without arguments in a block passes.
    method_params: Vec<Vec<Param<'a>>>,
    /// The `Exit`s of the class body compiled last (`Cx::exits`).
    body_exits: Vec<Exit>,
    /// The file has a `redo` (a block's body gets a start to go back to only then).
    redo_in_file: bool,
    /// The file has a flip-flop (the prelude has none: looking for it there would cost every run).
    flip_flop_in_file: bool,
    /// The top level has a `BEGIN { }` (the prelude has none).
    begin_in_file: bool,
    /// The receivers and arguments (or constant scope) of the targets of a multiple assignment,
    /// by node id: CRuby evaluates them before the value, left to right.
    pre_targets: HashMap<u32, (Value, Vec<Value>)>,
    sigs: HashMap<u32, (String, u32)>,
    scopes: HashMap<u32, ScopeInfo>,
    /// The functions being compiled, innermost last.
    scope_ids: Vec<FuncId>,
    /// The next function is eval's top level (`compile_eval`).
    eval_top: bool,
    /// Of each of `envs` around an eval's code: the caller's locals kept in registers, which
    /// the code cannot see (docs/eval.md 2.4), and the caller's label for that message.
    eval_regs: Vec<HashSet<Cst>>,
    eval_label: String,
    /// Why `super` without arguments in this eval's code cannot pass the method's parameters.
    eval_zsuper: Option<&'static str>,
    /// The main script names `TOPLEVEL_BINDING`: its top level keeps all its locals in its
    /// environment (docs/eval.md 7 question 3).
    toplevel_binding: bool,
    /// `PROC_BINDING_ALL_LOCALS` and the file names `binding`: a function that makes a block keeps
    /// all its locals in its environment.
    proc_binding: bool,
    /// The code being compiled is in a scope that may have refinements (docs/refinements.md).
    refined: bool,
    refined_funcs: Vec<(FuncId, bool)>,
    /// The file names `using` (looked for in each scope only then).
    using_in_file: bool,
    /// The file has a literal `:using` or `"using"`.
    dynamic_using: bool,
    /// `Unit::deferred`.
    deferred: HashMap<u32, DeferredDef>,
    /// The next function is one of them: only its parameters are compiled.
    deferring: bool,
}

/// docs/eval.md 7 question 3: false = (a), only a main script that names `TOPLEVEL_BINDING` keeps
/// its top-level locals in its environment; true = (b), every main script (the loop bench slows).
const TOPLEVEL_BINDING_ALWAYS: bool = false;
/// docs/eval.md 7 question 2: false = (b), `Proc#binding` reads only the locals the block
/// captured (others: NotImplementedError); true = (a), in a file that names `binding`, a function
/// that makes a block keeps all its locals in its environment.
const PROC_BINDING_ALL_LOCALS: bool = false;

/// `n` makes a block (not in a method or class body in it).
fn has_block(n: &Node) -> bool {
    match &n.kind {
        Kind::DefNode { .. } | Kind::ClassNode { .. } | Kind::ModuleNode { .. } | Kind::SingletonClassNode { .. } => false,
        Kind::BlockNode { .. } | Kind::LambdaNode { .. } | Kind::PostExecutionNode { .. } => true,
        _ => n.any_child(&mut has_block),
    }
}

/// A name that is no constant of the parse: it makes the map of an eval's outer scope that has an
/// environment but no variable the code names non-empty (a step of the chain).
const EVAL_STEP: Cst = u32::MAX - 3;

/// Calls that see the caller's locals: `binding` without a receiver or arguments, and the
/// others with arguments (any receiver).
const MARK_NAMES: [&[u8]; 5] = [b"binding", b"eval", b"instance_eval", b"class_eval", b"module_eval"];

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    /// A method, a class body, the top level.
    Method,
    Block,
}

/// Where a local variable lives.
#[derive(Clone, Copy)]
enum Loc {
    Ssa(Var),
    /// (level, index) as in `get_local`
    Env(u32, u32),
    /// An instance variable of `self`.
    Ivar(Sym),
    /// A class variable of the lexical scope.
    Cvar(Sym),
    /// A global variable.
    Gvar(Sym),
}

/// A `while` / `until` loop around the code being compiled: where `next`, `break` and `redo`
/// go, and the variable of its value (`break v`).
#[derive(Clone, Copy)]
struct Loop {
    next: Block,
    brk: Block,
    redo: Block,
    value: Var,
}

/// A jump to a loop, block or method around the code: also out of a class body in it
/// (`while c; class C; break; end; end`), which returns `[value, ..]` with `true` at the index
/// of the jump, for the code around the class body to go on with (docs/frames.md 4.1).
#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Break = 1,
    Next,
    Redo,
    /// Only out of a `class << x` body.
    Return,
}

/// What leaving an `Ensure` runs.
#[derive(Clone, Copy)]
enum EnsureBody<'a> {
    /// An `ensure` clause.
    Clause(Option<&'a Node>),
    /// The end of a `rescue` clause (or of an `ensure` clause run for an exception): `$!` is set
    /// back to this value, what it was before.
    Errinfo(Value),
}

/// An `ensure` clause (or a `rescue` clause, for `$!`) the code being compiled is inside of.
#[derive(Clone, Copy)]
struct Ensure<'a> {
    body: EnsureBody<'a>,
    /// The lengths of `Cx::handlers` and `Cx::loops` outside of its `begin`.
    handlers: usize,
    loops: usize,
}

/// The variables of a pattern that tells why it did not match (`=>`, `case/in` with one clause
/// and no `else`): the reason, and for a missing key (NoMatchingPatternKeyError) the Hash and
/// the key.
#[derive(Clone, Copy)]
struct PatternError {
    msg: Var,
    key_error: Var,
    matchee: Var,
    key: Var,
}

/// A part of the message of a pattern that did not match.
enum Part {
    Text(String),
    Inspect(Value),
}

/// What the function is: a method body (where `super` without arguments has parameters to pass) or not.
#[derive(Clone, Copy, PartialEq)]
enum Definee {
    /// The top level.
    Object,
    /// A class body.
    SelfClass,
    /// A method body.
    Unknown,
}

/// The function being compiled.
struct Cx<'a> {
    b: Builder<Insn>,
    name: String,
    scope: Scope,
    self_v: Value,
    definee: Definee,
    /// The parameter of a block that uses `it`.
    it: Option<Var>,
    /// The first environment of the chain this function sees (its own, or the one it was made
    /// in), or nil.
    env: Value,
    block_level: u32,
    vars: HashMap<Cst, Var>,
    next_var: u32,
    /// Enclosing `while` loops.
    loops: Vec<Loop>,
    /// In a block: the start of its body, where `redo` outside of a loop goes.
    redo: Option<Block>,
    /// A class body: the `Exit`s out of it that were compiled.  With one it returns an Array.
    exits: Option<Vec<Exit>>,
    /// Enclosing handler blocks; an instruction that can raise goes to the last one.
    handlers: Vec<Block>,
    ensures: Vec<Ensure<'a>>,
    /// In a `rescue` clause: (the start of its `begin` body, the length of `ensures` there).
    retry: Option<(Block, usize)>,
}

impl Cx<'_> {
    fn temp(&mut self) -> Var {
        self.next_var += 1;
        Var(self.next_var - 1)
    }
    fn lit(&mut self, v: V) -> Value { self.b.ins(|d| Insn::Lit(d, v)) }
    fn nil(&mut self) -> Value { self.lit(V::NIL) }
    /// Appends an instruction, as a `Try` if it can raise inside a handler's region.
    fn push(&mut self, inst: Insn) {
        match self.handlers.last() {
            Some(&h) if inst.can_raise() => self.b.try_push(h, inst),
            _ => self.b.push(inst),
        }
    }
    fn ins(&mut self, make: impl FnOnce(Value) -> Insn) -> Value {
        let v = self.b.new_value();
        self.push(make(v));
        v
    }
    /// After a jump out (`return`, `break`, `next`, `retry`) or an instruction that never
    /// returns: what follows is emitted into a block nothing reaches, which the builder drops.
    fn dead_block(&mut self) {
        let dead = self.b.new_block();
        self.b.seal(dead);
        self.b.switch_to(dead);
    }
    /// Raises `exc` again.
    fn reraise(&mut self, exc: Value) {
        self.push(Insn::Raise(exc));
        self.never_returns();
    }
    /// After an instruction that never returns (`raise`, `break`, ...): a terminator nothing
    /// reaches, and a new block for what follows.
    fn never_returns(&mut self) {
        self.b.unreachable();
        self.dead_block();
    }
}

impl<'a> Compiler<'a> {
    fn unsupported<T>(&self, n: &Node, what: &str) -> Result<T> {
        Err(CompileError { too_deep: false, syntax: false, line: self.pr.line_of(n.loc.start), msg: format!("not supported yet: {what}") })
    }

    fn name(&self, c: Cst) -> &'a str { std::str::from_utf8(&self.pr.constants[c as usize]).expect("a name that is not UTF-8") }

    /// Reserves a function id; the function is put there when it is compiled.
    fn new_func(&mut self) -> FuncId {
        self.funcs.push(None);
        FuncId(self.first_func + self.funcs.len() as u32 - 1)
    }

    fn put_func(&mut self, id: FuncId, f: (Func<Insn>, FuncInfo)) { self.funcs[(id.0 - self.first_func) as usize] = Some(f); }

    /// Compiles a function.  `params` are its parameters after `self`.  `for_body`: the block of
    /// a `for` loop, which is no scope of its own (its variables are those of the scope around).
    #[allow(clippy::too_many_arguments)]
    fn function(&mut self, id: FuncId, name: &str, scope: Scope, block_level: u32, definee: Definee, params: &[Param<'a>], locals: &[Cst], body: Option<&'a Node>, for_body: bool) -> Result<(Func<Insn>, FuncInfo)> {
        let outer = if scope == Scope::Method { (std::mem::take(&mut self.envs), std::mem::take(&mut self.for_envs)) } else { Default::default() };
        let mut env = HashMap::default();
        // The state of each flip-flop of a method (a block's too) lives in the method's environment.
        // (Of an eval's code: in the environment the caller makes for it.)
        let flip_flops = if (scope == Scope::Method || self.eval_top) && self.flip_flop_in_file { flip_flops(body) } else { Vec::new() };
        let with_flip_flops: Vec<Cst>;
        let locals = if flip_flops.is_empty() {
            locals
        } else {
            with_flip_flops = locals.iter().copied().chain(flip_flops.iter().copied()).collect();
            &with_flip_flops[..]
        };
        // A hidden local of the anonymous `*` / `**` only in the function that has the parameter.
        let declares = |c: Cst| params.iter().any(|p| p.name == Some(c) || p.keyword_rest == Some(Some(c)));
        // `super` without arguments in a block reads the method's parameters.
        let zsuper: Vec<Cst> = if scope == Scope::Method && definee == Definee::Unknown { param_names(params) } else { Vec::new() };
        // `binding` or `eval` in it (or in a block in it) sees every local, in the order of the scope's table.
        // eval's top level: all its locals in the environment the caller makes (to keep on a Binding).
        let eval_top = std::mem::take(&mut self.eval_top);
        let deferring = std::mem::take(&mut self.deferring);
        let binds = eval_top
            || !for_body && !self.settings.marks.is_empty() && body.into_iter().chain(params.iter().flat_map(|p| p.default.into_iter().chain(p.keywords.iter().filter_map(|k| k.1)))).any(|n| self.has_mark(n))
            || self.toplevel_binding && scope == Scope::Method && self.scope_ids.is_empty()
            || self.proc_binding && !for_body && body.is_some_and(has_block);
        if binds {
            // (The anonymous `*` / `**` too: an eval's code may forward them.)
            for &c in locals.iter().chain(HIDDEN.iter().filter(|&&c| declares(c))) {
                if !env.contains_key(&c) {
                    env.insert(c, env.len() as u32);
                }
            }
        }
        for c in if for_body { Vec::new() } else { captured(params, body, &zsuper) } {
            // (Only after `binds` can it be there already; a lookup costs every function of the prelude.)
            if HIDDEN.contains(&c) && !declares(c) || binds && env.contains_key(&c) {
                continue;
            }
            env.insert(c, env.len() as u32);
        }
        for &c in &flip_flops {
            if !binds || !env.contains_key(&c) {
                env.insert(c, env.len() as u32);
            }
        }
        let nenv = (scope == Scope::Block) as u32;
        self.envs.push(env);
        self.for_envs.push(for_body);
        if scope == Scope::Method {
            self.method_params.push(params.iter().filter(|p| p.kind != ParamKind::Block).cloned().collect());
        }
        let parent = if scope == Scope::Block { self.scope_ids.last().copied() } else { None };
        self.scope_ids.push(id);
        let using = self.using_in_file && body.is_some_and(|n| names_using(n, self.pr, false, self.dynamic_using));
        let refined = self.refined;
        self.refined |= using;
        if self.refined {
            self.refined_funcs.push((id, using));
        }
        let r = self.function_body(name, scope, block_level, definee, params, locals, body, eval_top, deferring);
        self.refined = refined;
        self.scope_ids.pop();
        // (Not the prelude's: the names cost every run.)
        let named = if self.file != PRELUDE && !deferring { self.scope_locals(locals, params) } else { Vec::new() };
        if scope == Scope::Method {
            self.method_params.pop();
        }
        self.envs.pop();
        self.for_envs.pop();
        if scope == Scope::Method {
            (self.envs, self.for_envs) = outer;
        }
        let f = r?;
        if !deferring && let Err(errs) = bassan::verify(&f) {
            panic!("compiler bug: invalid BASSAN\n{}\n{f}", errs.join("\n"));
        }
        if self.file != PRELUDE && !deferring {
            // The `new_env` of `function_body` is in the entry block.
            let env_reg = f.blocks[0].insts.iter().find_map(|i| match i {
                Insn::NewEnv(d, ..) => Some(d.index() as u32),
                _ => None,
            });
            let zsuper = (scope == Scope::Method && definee == Definee::Unknown).then(|| params.iter().filter(|p| p.kind != ParamKind::Block).map(|p| self.zsuper_param(p)).collect());
            self.scopes.insert(id.0, ScopeInfo { parent, locals: named, env_reg, own_env: false, for_body, zsuper });
        }
        let npost = params.iter().filter(|p| p.kind == ParamKind::Post).count() as u32;
        let nrequired = params.iter().take_while(|p| p.default.is_none() && p.kind == ParamKind::Positional).count() as u32 + npost;
        let rest = params.iter().any(|p| p.kind == ParamKind::Rest);
        let kws = params.iter().find(|p| p.kind == ParamKind::Keywords);
        let (nkw, nkwreq) = kws.map_or((0, 0), |p| (p.width() as u32, p.keywords.iter().filter(|k| k.1.is_none()).count() as u32));
        let (nokey, kwrest) = kws.map_or((false, false), |p| (p.keyword_rest == Some(None), matches!(p.keyword_rest, Some(Some(_)))));
        let kwanon = kws.is_some_and(|p| matches!(p.keyword_rest, Some(Some(ANON_KWREST | DOTS_KWREST))));
        let dots = kws.is_some_and(|p| p.keyword_rest == Some(Some(DOTS_KWREST)));
        let kw_names = match kws {
            Some(p) => {
                let names = p.keyword_order().map(|k| intern(self.name(k.0))).collect();
                self.kw_list(names)
            }
            None => 0,
        };
        let block_param = scope == Scope::Block && params.last().is_some_and(|p| p.kind == ParamKind::Block);
        let pack = match params {
            [p] if self.settings.internal && scope == Scope::Block && p.kind == ParamKind::Positional && p.default.is_none() && p.pattern.is_none() => p.name.map(|c| self.name(c)),
            _ => None,
        };
        let (pack, values) = (matches!(pack, Some("__pv" | "__mv")), pack == Some("__mv"));
        // A block in it would take `VALUES_BLOCK` as its outer block (`Vm::real_blk` reads only one level).
        assert!(!values || !body.is_some_and(has_block), "a block in a |__mv| block");
        Ok((f, FuncInfo { nenv, block: scope == Scope::Block, nrequired, npost, block_level, rest, kw: kws.is_some(), nokey, nkw, nkwreq, kwrest, kwanon, dots, kw_names, block_param, pack, values, class_body: definee == Definee::SelfClass && scope == Scope::Method, file: self.file }))
    }

    #[allow(clippy::too_many_arguments)]
    fn function_body(&mut self, name: &str, scope: Scope, block_level: u32, definee: Definee, params: &[Param<'a>], locals: &[Cst], body: Option<&'a Node>, eval_top: bool, deferring: bool) -> Result<Func<Insn>> {
        // A method's `&b` is not one of its arguments.
        let is_arg = |p: &Param| p.kind != ParamKind::Block || scope == Scope::Block;
        // The entry block's parameter that is the first of `params[i]`.
        let slot = |i: usize| 1 + params[..i].iter().map(Param::width).sum::<usize>();
        let mut b = Builder::new(name, 1 + params.iter().filter(|p| is_arg(p)).map(Param::width).sum::<usize>());
        if deferring {
            b.unreachable();
            return Ok(b.finish());
        }
        if let Some(n) = body {
            b.set_line(self.pr.line_of(n.loc.start));
        }
        let mut cx = Cx {
            self_v: b.param(0),
            name: name.to_string(),
            scope,
            definee,
            it: None,
            env: Value(0),
            block_level,
            b,
            vars: HashMap::default(),
            next_var: 0,
            loops: Vec::new(),
            redo: None,
            exits: (definee == Definee::SelfClass && scope == Scope::Method).then(Vec::new),
            handlers: Vec::new(),
            ensures: Vec::new(),
            retry: None,
        };
        let nil = cx.nil();
        // The chain of environments: a block sees the one it was made in; a scope whose locals
        // a block uses adds its own.
        let outer = if scope == Scope::Block { cx.ins(Insn::OuterEnv) } else { nil };
        let size = self.envs.last().unwrap().len() as u32;
        // eval's top level is given its own environment (`compile_eval`).
        cx.env = if size > 0 && !eval_top { cx.ins(|d| Insn::NewEnv(d, outer, size)) } else { outer };
        if let Some(i) = params.iter().position(|p| p.name.is_none() && p.pattern.is_none() && p.kind == ParamKind::Positional) {
            let var = cx.temp();
            let p = cx.b.param(slot(i));
            cx.b.def_var(var, p);
            cx.it = Some(var);
        }
        // The hidden locals of the anonymous `*` and `**`.
        let hidden = params.iter().filter_map(|p| match p.kind {
            ParamKind::Rest => p.name.filter(|c| HIDDEN.contains(c)),
            ParamKind::Keywords => p.keyword_rest.flatten().filter(|c| HIDDEN.contains(c)),
            _ => None,
        });
        let locals: Vec<Cst> = locals.iter().copied().chain(hidden).collect();
        // The registers of the keywords; those with a default get their variables below.
        let kws: Vec<(Cst, Option<&Node>, usize)> = params.iter().position(|p| p.kind == ParamKind::Keywords).map_or(Vec::new(), |i| {
            let rest = params[i].keyword_rest.flatten().map(|r| (r, None));
            params[i].keyword_order().chain(rest).enumerate().map(|(j, (name, default))| (name, default, slot(i) + j)).collect()
        });
        for &l in &locals {
            // (of parameters of one name, `_a`, the first; one with a default gets its value below)
            let keyword = kws.iter().find(|k| k.0 == l);
            let v = match params.iter().position(|p| p.name == Some(l) && p.kind != ParamKind::Keywords && is_arg(p)) {
                Some(i) if keyword.is_none() || params[i].kind != ParamKind::Block => cx.b.param(slot(i)),
                _ => match keyword {
                    Some(k) if k.1.is_none() => cx.b.param(k.2),
                    _ => nil,
                },
            };
            match self.envs.last().unwrap().get(&l) {
                Some(&index) => {
                    let env = cx.env;
                    cx.push(Insn::SetLocal(env, 0, index, v));
                }
                None => {
                    let var = cx.temp();
                    // (a variable of the core library keeps nothing: its analysis would cost every start)
                    if !self.settings.internal {
                        cx.b.name_var(var);
                    }
                    cx.vars.insert(l, var);
                    cx.b.def_var(var, v);
                }
            }
        }
        // A default that is code can see the keywords (`a: b, b: 1`): those given are there, the others nil.
        let seen = params.iter().filter_map(|p| p.default).chain(kws.iter().filter_map(|k| k.1)).any(|d| !plain_default(d));
        if seen {
            for &(name, default, at) in &kws {
                let Some(default) = default else { continue };
                if static_default(default) {
                    self.keyword_default(&mut cx, name, default, at)?;
                    continue;
                }
                let p = cx.b.param(at);
                let v = self.given_or_nil(&mut cx, p);
                let loc = self.local(&cx, name);
                self.write(&mut cx, loc, v);
            }
        }
        // The default of each optional parameter that was not given, in order.
        for (i, p) in params.iter().enumerate() {
            let (Some(name), Some(default)) = (p.name, p.default) else { continue };
            let p = cx.b.param(slot(i));
            let missing = cx.ins(|d| Insn::ArgumentMissing(d, p));
            let (set, join) = (cx.b.new_block(), cx.b.new_block());
            cx.b.branch(missing, set, join);
            cx.b.seal(set);
            cx.b.switch_to(set);
            // A default that reads an optional parameter not given yet (`a = a`, `a = b, b = 1`) sees nil, not the unset marker.
            if !plain_default(default) {
                let nil = cx.nil();
                for q in &params[i..] {
                    if let (Some(n), Some(_)) = (q.name, q.default) {
                        let l = self.local(&cx, n);
                        self.write(&mut cx, l, nil);
                    }
                }
            }
            let v = self.expr(&mut cx, default)?;
            let loc = self.local(&cx, name);
            self.write(&mut cx, loc, v);
            cx.b.jump(join);
            cx.b.seal(join);
            cx.b.switch_to(join);
        }
        for &(name, default, at) in &kws {
            let Some(default) = default else { continue };
            if !seen {
                self.keyword_default(&mut cx, name, default, at)?;
            } else if !static_default(default) {
                let p = cx.b.param(at);
                let missing = cx.ins(|d| Insn::ArgumentMissing(d, p));
                let (set, join) = (cx.b.new_block(), cx.b.new_block());
                cx.b.branch(missing, set, join);
                cx.b.seal(set);
                cx.b.switch_to(set);
                let v = self.expr(&mut cx, default)?;
                let loc = self.local(&cx, name);
                self.write(&mut cx, loc, v);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
            }
        }
        if let Some(Param { name: Some(name), kind: ParamKind::Block, .. }) = params.last()
            && scope == Scope::Method
            // (`**_a, &_a`: the first of a name)
            && !params[..params.len() - 1].iter().any(|p| p.name == Some(*name) || p.keyword_rest == Some(Some(*name)) || p.keywords.iter().any(|k| k.0 == *name))
        {
            let b = cx.ins(Insn::BlockProc);
            let loc = self.local(&cx, *name);
            self.write(&mut cx, loc, b);
        }
        // `(a, b)` parameters, after the defaults (which see their variables nil, as in CRuby).
        // The targets of a `for` loop are parameters with a pattern too.
        for (i, p) in params.iter().enumerate() {
            let Some(t) = p.pattern else { continue };
            let v = cx.b.param(slot(i));
            self.assign_target(&mut cx, t, v)?;
        }
        // `redo` in a block runs its body again, with the parameters as they are.
        if scope == Scope::Block && self.redo_in_file && body.is_some_and(has_redo) {
            let start = cx.b.new_block();
            cx.b.jump(start);
            cx.b.switch_to(start);
            cx.redo = Some(start);
        }
        let mut v = self.opt(&mut cx, body)?;
        if cx.exits.as_ref().is_some_and(|e| !e.is_empty()) {
            let list = cx.b.list(&[v]);
            v = cx.ins(|d| Insn::NewArray(d, list));
        }
        self.body_exits = cx.exits.take().unwrap_or_default();
        cx.b.ret(v);
        if let Some(start) = cx.redo {
            cx.b.seal(start);
        }
        let mut f = cx.b.finish();
        crate::held::find_clears(&mut f);
        Ok(f)
    }

    /// The keyword `name`, given in the entry block's parameter `at` or not: its variable gets that or its default.
    fn keyword_default(&mut self, cx: &mut Cx<'a>, name: Cst, default: &'a Node, at: usize) -> Result<()> {
        let p = cx.b.param(at);
        let missing = cx.ins(|d| Insn::ArgumentMissing(d, p));
        let (set, join) = (cx.b.new_block(), cx.b.new_block());
        let tmp = cx.temp();
        cx.b.def_var(tmp, p);
        cx.b.branch(missing, set, join);
        cx.b.seal(set);
        cx.b.switch_to(set);
        let v = self.expr(cx, default)?;
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        let v = cx.b.use_var(tmp);
        let loc = self.local(cx, name);
        self.write(cx, loc, v);
        Ok(())
    }

    /// The number of a list of keyword names (`Vm::kw_lists`).
    fn kw_list(&mut self, names: Vec<Sym>) -> u32 {
        self.kw_lists.push(names.into());
        self.first_kw_list + self.kw_lists.len() as u32 - 1
    }

    /// The names of `f(k: 1, l: 2)`, if each key is a Symbol literal, of each element: None for
    /// one that is there again after it (CRuby evaluates its value and drops it).
    fn keyword_names(&self, elements: &[Node]) -> Option<Vec<Option<Sym>>> {
        if elements.len() > MAX_NAMES {
            return None;
        }
        let mut names: Vec<Option<Sym>> = Vec::with_capacity(elements.len());
        for e in elements {
            let Kind::AssocNode { key, .. } = &e.kind else { return None };
            let Kind::SymbolNode { unescaped } = &key.kind else { return None };
            let name = Some(intern(std::str::from_utf8(unescaped).ok()?));
            if let Some(i) = names.iter().position(|n| *n == name) {
                names[i] = None;
            }
            names.push(name);
        }
        Some(names)
    }

    /// The parameters of a method or block (`ParametersNode`): required ones, optional ones,
    /// `*rest`, required ones again, the keywords, `&b`.
    fn params(&self, p: &'a Node) -> Result<Vec<Param<'a>>> {
        let Kind::ParametersNode { requireds, optionals, rest, posts, keywords, keyword_rest, block } = &p.kind else {
            return self.unsupported(p, pa::kind_name(&p.kind));
        };
        let mut out = Vec::new();
        let required = |r: &'a Node, kind: ParamKind| match &r.kind {
            Kind::RequiredParameterNode { name } => Ok(Param { kind, ..Param::positional(Some(*name), None) }),
            Kind::MultiTargetNode { .. } => Ok(Param { kind, pattern: Some(r), ..Param::positional(None, None) }),
            k => self.unsupported(r, pa::kind_name(k)),
        };
        for r in requireds {
            out.push(required(r, ParamKind::Positional)?);
        }
        for o in optionals {
            match &o.kind {
                Kind::OptionalParameterNode { name, value } => out.push(Param::positional(Some(*name), Some(&**value))),
                k => return self.unsupported(o, pa::kind_name(k)),
            }
        }
        // `...` is `*, **, &`.
        let forwarding = matches!(keyword_rest.as_deref(), Some(Node { kind: Kind::ForwardingParameterNode, .. }));
        match rest.as_deref() {
            None if forwarding => out.push(Param::rest(Some(DOTS_REST))),
            None => {}
            Some(Node { kind: Kind::RestParameterNode { name }, .. }) => out.push(Param::rest(Some(name.unwrap_or(ANON_REST)))),
            // `|a, |`: the block takes the elements of one Array argument, as with `|a, *|`.
            Some(Node { kind: Kind::ImplicitRestNode, .. }) => out.push(Param::rest(None)),
            Some(r) => return self.unsupported(r, pa::kind_name(&r.kind)),
        }
        for r in posts {
            out.push(required(r, ParamKind::Post)?);
        }
        if !keywords.is_empty() || keyword_rest.is_some() {
            let mut kws = Vec::new();
            for k in keywords {
                match &k.kind {
                    Kind::RequiredKeywordParameterNode { name } => kws.push((*name, None)),
                    Kind::OptionalKeywordParameterNode { name, value } => kws.push((*name, Some(&**value))),
                    other => return self.unsupported(k, pa::kind_name(other)),
                }
            }
            let keyword_rest = match keyword_rest.as_deref() {
                None => None,
                // `**nil`: no keywords at all (`keywords`).
                Some(Node { kind: Kind::NoKeywordsParameterNode, .. }) => Some(None),
                Some(Node { kind: Kind::KeywordRestParameterNode { name }, .. }) => Some(Some(name.unwrap_or(ANON_KWREST))),
                Some(Node { kind: Kind::ForwardingParameterNode, .. }) => Some(Some(DOTS_KWREST)),
                Some(r) => return self.unsupported(r, pa::kind_name(&r.kind)),
            };
            out.push(Param { name: None, default: None, kind: ParamKind::Keywords, keywords: kws, keyword_rest, pattern: None });
        }
        match block.as_deref() {
            None if forwarding => out.push(Param { kind: ParamKind::Block, ..Param::positional(None, None) }),
            None => {}
            // `&` without a name: `g(&)` passes the block on.
            Some(Node { kind: Kind::BlockParameterNode { name }, .. }) => out.push(Param { kind: ParamKind::Block, ..Param::positional(*name, None) }),
            Some(b) => return self.unsupported(b, pa::kind_name(&b.kind)),
        }
        Ok(out)
    }

    /// The parameters as CRuby's `Method#inspect` shows them: `a, b=..., *c, d, e:, f: ..., **g, &h`
    /// (`*, **, &` without names is `...`).
    fn signature(&self, params: &[Param]) -> String {
        let name = |c: Option<Cst>| match c {
            Some(c) if !HIDDEN.contains(&c) => self.name(c).to_string(),
            _ => String::new(),
        };
        let mut out: Vec<String> = Vec::new();
        for p in params {
            match p.kind {
                ParamKind::Positional | ParamKind::Post if p.pattern.is_some() => out.push(PATTERN_PARAM.into()),
                ParamKind::Positional if p.default.is_some() => out.push(format!("{}=...", name(p.name))),
                ParamKind::Positional | ParamKind::Post => out.push(name(p.name)),
                // `|a, |`: the implicit rest is no parameter.
                ParamKind::Rest if p.name.is_none() => {}
                ParamKind::Rest => out.push(format!("*{}", name(p.name))),
                ParamKind::Keywords => {
                    for (k, default) in p.keyword_order() {
                        out.push(if default.is_some() { format!("{}: ...", self.name(k)) } else { format!("{}:", self.name(k)) });
                    }
                    if let Some(r) = p.keyword_rest {
                        out.push(if r.is_none() { "**nil".to_string() } else { format!("**{}", name(r)) });
                    }
                }
                ParamKind::Block => out.push(format!("&{}", name(p.name))),
            }
        }
        if out.len() >= 3 && out[out.len() - 3..] == ["*", "**", "&"] {
            out.truncate(out.len() - 3);
            out.push("...".into());
        }
        out.join(", ")
    }

    /// The scope of `scope::name`; `::name` is Object's.
    fn constant_scope(&mut self, cx: &mut Cx<'a>, parent: Option<&'a Node>) -> Result<Value> {
        match parent {
            Some(p) => self.expr(cx, p),
            None => Ok(cx.lit(V::class(ClassId::OBJECT))),
        }
    }

    /// `under` of `class under::name` (`None` for `class name`).
    fn class_under(&mut self, cx: &mut Cx<'a>, path: &'a Node) -> Result<Option<Value>> {
        match &path.kind {
            Kind::ConstantReadNode { .. } => Ok(None),
            Kind::ConstantPathNode { parent, .. } => Ok(Some(self.constant_scope(cx, parent.as_deref())?)),
            k => self.unsupported(path, pa::kind_name(k)),
        }
    }

    /// The named locals of the function being compiled and where each lives (`ScopeInfo`).
    /// `p` by its names (a hidden one, as the anonymous `*`'s, has none).
    fn zsuper_param(&self, p: &Param) -> ZsuperParam {
        let sym = |c: Cst| if (c as usize) < self.pr.constants.len() { Some(intern(self.name(c))) } else { hidden_name(c).map(intern) };
        ZsuperParam { kind: p.kind, name: p.name.and_then(sym), keywords: p.keyword_order().filter_map(|k| sym(k.0)).collect(), keyword_rest: p.keyword_rest.map(|r| r.and_then(sym)) }
    }

    /// The named locals and the anonymous `*`, `**` (and `&`, no local: for prism's forwarding).
    fn scope_locals(&self, locals: &[Cst], params: &[Param]) -> Vec<(Sym, Slot)> {
        let env = self.envs.last().unwrap();
        let slot = |c: &Cst| env.get(c).map_or(Slot::Reg, |&i| Slot::Env(i));
        let named = locals.iter().filter(|&&c| (c as usize) < self.pr.constants.len()).map(|c| (intern(self.name(*c)), slot(c)));
        let hidden = params.iter().flat_map(|p| match p.kind {
            ParamKind::Rest => p.name.and_then(|c| Some((intern(hidden_name(c)?), slot(&c)))),
            ParamKind::Keywords => p.keyword_rest.flatten().and_then(|c| Some((intern(hidden_name(c)?), slot(&c)))),
            // (`g(&)` is an error in a method of `...`)
            ParamKind::Block if p.name.is_none() && !params.iter().any(|q| q.name == Some(DOTS_REST)) => Some((intern("&"), Slot::Reg)),
            _ => None,
        });
        named.chain(hidden).collect()
    }

    /// `n` has a call that sees the caller's locals (`MARK_NAMES`) in its scope or in a block in
    /// it (not in a method or class body in it).
    fn has_mark(&self, n: &Node) -> bool {
        match &n.kind {
            Kind::DefNode { .. } | Kind::ClassNode { .. } | Kind::ModuleNode { .. } | Kind::SingletonClassNode { .. } => false,
            Kind::CallNode { receiver, name, arguments, block, .. } if self.settings.marks.contains(name) => {
                let marked = if self.pr.constants[*name as usize] == *b"binding" { receiver.is_none() && arguments.is_none() && block.is_none() } else { arguments.is_some() };
                marked || n.any_child(&mut |c| self.has_mark(c))
            }
            _ => n.any_child(&mut |c| self.has_mark(c)),
        }
    }

    /// A local variable of the function being compiled.
    fn local(&self, cx: &Cx, name: Cst) -> Loc {
        match self.envs.last().unwrap().get(&name) {
            Some(&index) => Loc::Env(0, index),
            None => Loc::Ssa(cx.vars[&name]),
        }
    }

    /// The parameter `name` of the method, from the method or a block in it.
    /// The method's parameter `name` for `super` without arguments (in an eval: not in a register).
    fn zsuper_loc(&self, cx: &Cx, name: Cst) -> Result<Loc> {
        if self.eval_regs.first().is_some_and(|r| r.contains(&name)) {
            return Err(CompileError { too_deep: false, syntax: false, line: 0, msg: self.in_register(name) });
        }
        Ok(self.param_loc(cx, name))
    }

    fn param_loc(&self, cx: &Cx, name: Cst) -> Loc {
        if cx.scope == Scope::Method { self.local(cx, name) } else { self.var_in(cx, 0, name) }
    }

    /// The hidden local `name` (`ANON_REST`, `ANON_KWREST`) of the method, from the function or
    /// a block in it.
    fn anonymous(&mut self, cx: &mut Cx<'a>, n: &Node, name: Cst) -> Result<Value> {
        let loc = if cx.vars.contains_key(&name) || self.envs.last().unwrap().contains_key(&name) {
            self.local(cx, name)
        } else {
            match (0..self.envs.len()).rev().find(|&s| self.envs[s].contains_key(&name)) {
                Some(scope) => self.var_in(cx, scope, name),
                None if self.eval_regs.iter().any(|r| r.contains(&name)) => return Err(CompileError { too_deep: false, syntax: false, line: 0, msg: self.in_register(name) }),
                None => return self.unsupported(n, "an anonymous parameter outside of the method that has it"),
            }
        };
        Ok(self.read(cx, loc))
    }

    /// The block of a call: a block literal (`BlockNode`), compiled into a function of its own,
    /// or `&x` (`BlockArgumentNode`).
    fn block_arg(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<BlockArg> {
        match &n.kind {
            Kind::BlockNode { locals, parameters, body } => Ok(BlockArg::Literal(self.block_func(cx, locals, parameters.as_deref(), body.as_deref(), self.pr.line_of(n.loc.start))?, cx.env)),
            Kind::BlockArgumentNode { expression: Some(e) } => Ok(BlockArg::Pass(self.expr(cx, e)?)),
            // `g(&)`: the method's block, as a Proc.
            Kind::BlockArgumentNode { expression: None } => Ok(BlockArg::Pass(cx.ins(Insn::BlockProc))),
            _ => self.unsupported(n, pa::kind_name(&n.kind)),
        }
    }

    /// The function of a block or lambda literal.
    fn block_func(&mut self, cx: &Cx, locals: &[Cst], parameters: Option<&'a Node>, body: Option<&'a Node>, line: u32) -> Result<FuncId> {
        let params = match parameters {
            None => Vec::new(),
            Some(Node { kind: Kind::BlockParametersNode { parameters, .. }, .. }) => match parameters.as_deref() {
                None => Vec::new(),
                Some(p) => self.params(p)?,
            },
            Some(Node { kind: Kind::NumberedParametersNode { maximum }, .. }) => (1..=*maximum)
                .map(|i| locals.iter().copied().find(|&l| self.name(l) == format!("_{i}")).expect("a numbered parameter that is not a local"))
                .map(|l| Param::positional(Some(l), None))
                .collect(),
            Some(Node { kind: Kind::ItParametersNode, .. }) => vec![Param::positional(None, None)],
            Some(p) => return self.unsupported(p, pa::kind_name(&p.kind)),
        };
        let id = self.new_func();
        let f = self.function(id, &cx.name, Scope::Block, cx.block_level + 1, cx.definee, &params, locals, body, false)?;
        self.put_func(id, f);
        // Not the prelude's blocks: nobody asks, and the strings cost every run (+157K instructions).
        if self.file != PRELUDE {
            let sig = if matches!(parameters, Some(Node { kind: Kind::ItParametersNode, .. })) { PATTERN_PARAM.to_string() } else { self.signature(&params) };
            self.sigs.insert(id.0, (sig, line));
        }
        Ok(id)
    }

    fn opt(&mut self, cx: &mut Cx<'a>, n: Option<&'a Node>) -> Result<Value> {
        match n {
            Some(n) => self.expr(cx, n),
            None => Ok(cx.nil()),
        }
    }

    /// The local `name` of the scope `depth` out (prism's depth: the block of a `for` is no scope).
    fn var(&self, cx: &Cx, n: &Node, name: Cst, depth: u32) -> Result<Loc> {
        let Some(scope) = (0..self.envs.len()).rev().filter(|&s| !self.for_envs[s]).nth(depth as usize) else {
            return self.unsupported(n, "a variable of a scope outside of the method");
        };
        if self.eval_regs.get(scope).is_some_and(|r| r.contains(&name)) {
            return Err(CompileError { too_deep: false, syntax: false, line: 0, msg: self.in_register(name) });
        }
        Ok(self.var_in(cx, scope, name))
    }

    fn in_register(&self, name: Cst) -> String {
        let n = hidden_name(name).unwrap_or_else(|| self.name(name));
        format!("eval cannot see local variable '{n}' of {}: it is kept in a register (call eval directly, not through send or an alias)", self.eval_label)
    }

    /// The local `name` of `envs[scope]`.
    fn var_in(&self, cx: &Cx, scope: usize, name: Cst) -> Loc {
        match self.envs[scope].get(&name) {
            // The environments between: those of the scopes inside `scope` that have one.
            Some(&index) => Loc::Env((scope + 1..self.envs.len()).filter(|&s| !self.envs[s].is_empty()).count() as u32, index),
            None if scope + 1 == self.envs.len() => Loc::Ssa(cx.vars[&name]),
            None => panic!("compiler bug: {} of an outer scope is not in its environment", self.name(name)),
        }
    }

    fn read(&self, cx: &mut Cx, loc: Loc) -> Value {
        match loc {
            Loc::Ssa(var) => cx.b.use_var(var),
            Loc::Env(hops, index) => {
                let env = cx.env;
                cx.ins(|d| Insn::GetLocal(d, env, hops, index))
            }
            Loc::Ivar(name) => Self::known_ivar(cx, name).unwrap_or_else(|| cx.ins(|d| Insn::GetInstanceVariable(d, name))),
            Loc::Cvar(name) => cx.ins(|d| Insn::GetClassVariable(d, name)),
            Loc::Gvar(name) => cx.ins(|d| Insn::GetGlobal(d, name)),
        }
    }

    /// `@name` of self as an earlier read or write in the same block left it, if nothing between
    /// can run Ruby code or set it (docs/ivar.md "Forwarding").
    fn known_ivar(cx: &Cx, name: Sym) -> Option<Value> {
        for i in cx.b.current_insts().iter().rev().take(32) {
            match *i {
                Insn::GetInstanceVariable(d, n) if n == name => return Some(d),
                Insn::SetInstanceVariable(n, v) if n == name => return Some(v),
                ref i if i.keeps_ivars() => {}
                _ => return None,
            }
        }
        None
    }

    fn write(&mut self, cx: &mut Cx, loc: Loc, v: Value) {
        match loc {
            Loc::Ssa(var) => cx.b.def_var(var, v),
            Loc::Env(hops, index) => {
                let env = cx.env;
                cx.push(Insn::SetLocal(env, hops, index, v));
            }
            Loc::Ivar(name) => cx.push(Insn::SetInstanceVariable(name, v)),
            Loc::Cvar(name) => cx.push(Insn::SetClassVariable(name, v)),
            Loc::Gvar(name) => self.set_global(cx, name, v),
        }
    }

    /// `$name = v` in the program.  `$!` is read-only (only `with_errinfo` sets it): a NameError,
    /// as CRuby's rb_gvar_readonly_setter, after `v` is evaluated.
    fn set_global(&mut self, cx: &mut Cx, name: Sym, v: Value) {
        if name != errinfo_sym() {
            cx.push(Insn::SetGlobal(name, v));
            return;
        }
        let class = cx.lit(V::class(ClassId::NAME_ERROR));
        let msg = self.string(cx, b"$! is a read-only variable");
        let exc = self.send(cx, class, intern("new"), &[msg], false, false, BlockArg::None);
        cx.reraise(exc);
    }

    /// A Regexp literal, also the one of `if /re/`.
    fn regexp(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<Value> {
        match &n.kind {
            Kind::RegularExpressionNode { unescaped } | Kind::MatchLastLineNode { unescaped } => {
                self.regexp_lit(cx, n, unescaped)
            }
            // `/#{x}/o`: made once, then a hidden global has it.
            Kind::InterpolatedRegularExpressionNode { parts } | Kind::InterpolatedMatchLastLineNode { parts } if n.flags & pa::REGULAR_EXPRESSION_FLAGS_ONCE != 0 => {
                self.once = true;
                let name = intern(&format!("$re_once#{}_{}", self.file, n.loc.start));
                let done = cx.ins(|d| Insn::GetGlobal(d, name));
                let (make, join) = (cx.b.new_block(), cx.b.new_block());
                cx.b.branch(done, join, make);
                cx.b.seal(make);
                cx.b.switch_to(make);
                let r = self.interpolated_regexp(cx, parts, n.flags)?;
                cx.push(Insn::SetGlobal(name, r));
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                Ok(cx.ins(|d| Insn::GetGlobal(d, name)))
            }
            Kind::InterpolatedRegularExpressionNode { parts } | Kind::InterpolatedMatchLastLineNode { parts } => self.interpolated_regexp(cx, parts, n.flags),
            k => self.unsupported(n, pa::kind_name(k)),
        }
    }

    /// A Regexp literal without interpolations: checked here, made when it is first evaluated.
    fn regexp_lit(&mut self, cx: &mut Cx, n: &Node, src: &[u8]) -> Result<Value> {
        let enc = self.regexp_enc(n.flags);
        let tag = Tag::new(enc, enc.scan(src));
        let flags = Self::regexp_flags(n.flags);
        // (those of a deferred `def` were checked when the file was read)
        if !self.pr.part {
            self.check_regexp(n.loc.start, src, tag, flags)?;
        }
        self.regexps.push((src.to_vec(), tag, flags));
        let i = self.first_regexp as usize + self.regexps.len() - 1;
        Ok(cx.ins(|d| Insn::GetRegexp(d, i as u32)))
    }

    fn check_regexp(&mut self, at: u32, src: &[u8], tag: Tag, flags: u8) -> Result<()> {
        let line = self.pr.line_of(at);
        match crate::regexp::check_literal(src, tag, flags) {
            Ok(w) => self.warnings.extend(w.into_iter().map(|(m, verbose)| (line, m, verbose))),
            Err(msg) => return Err(CompileError { too_deep: false, syntax: true, line, msg }),
        }
        Ok(())
    }

    /// Checks the Regexp literals of the `def` deferred at `at`: what is wrong in them is told when the file is read.
    fn check_deferred(&mut self, at: u32) -> Result<()> {
        let mut found = Vec::new();
        let mut once = false;
        self.pr.scan_def(at, &mut |n| match n {
            Seen::Node(pa::T_REGULAR_EXPRESSION | pa::T_MATCH_LAST_LINE, loc, flags, text) => found.push((loc.start, flags, text.to_vec())),
            Seen::Node(pa::T_INTERPOLATED_REGULAR_EXPRESSION | pa::T_INTERPOLATED_MATCH_LAST_LINE, _, flags, _) => once |= flags & pa::REGULAR_EXPRESSION_FLAGS_ONCE != 0,
            _ => {}
        });
        self.once |= once || !found.is_empty();
        for (at, flags, src) in found {
            let enc = self.regexp_enc(flags);
            self.check_regexp(at, &src, Tag::new(enc, enc.scan(&src)), Self::regexp_flags(flags))?;
        }
        Ok(())
    }

    fn interpolated_regexp(&mut self, cx: &mut Cx<'a>, parts: &'a [Node], flags: u32) -> Result<Value> {
        let (mut vals, mut lits, mut enc) = (Vec::with_capacity(parts.len()), vec![Vec::new()], None);
        self.interpolation_parts(cx, parts, &mut vals, &mut lits, &mut enc, true)?;
        // The pieces apart: each is looked at in its own encoding (`rb_reg_preprocess_dregexp`).
        let own = if vals.len() == 1 && lits.iter().all(Vec::is_empty) { None } else { Some(self.regexp_enc(flags)) };
        let mut pieces = Vec::with_capacity(vals.len() + lits.len() + 1);
        // (`/#{x}/u`: the encoding is that of the first piece)
        let asked = pa::REGULAR_EXPRESSION_FLAGS_UTF_8 | pa::REGULAR_EXPRESSION_FLAGS_EUC_JP | pa::REGULAR_EXPRESSION_FLAGS_WINDOWS_31J;
        if flags & asked != 0 && lits[0].is_empty() {
            pieces.push(self.string_lit(cx, b"", self.regexp_enc(flags), true));
        }
        for (i, l) in lits.iter().enumerate() {
            if !l.is_empty() {
                pieces.push(self.string_lit(cx, l, enc.or(own).unwrap_or(self.enc), true));
            }
            pieces.extend(vals.get(i));
        }
        let list = cx.b.list(&pieces);
        let s = cx.ins(|d| Insn::NewArray(d, list));
        Ok(self.regexp_new(cx, s, flags))
    }

    /// `Regexp.__dynamic(pieces, flags)` of an Array of the pieces of an interpolation (regexp/mod.rs; its programs are cached).
    fn regexp_new(&mut self, cx: &mut Cx, pieces: Value, prism_flags: u32) -> Value {
        let flags = cx.lit(V::fixnum(Self::regexp_flags(prism_flags) as i64).unwrap());
        let class = cx.lit(V::class(ClassId::REGEXP));
        self.send_fc(cx, class, intern("__dynamic"), &[pieces, flags], true)
    }

    fn regexp_flags(prism_flags: u32) -> u8 {
        // prism's IGNORE_CASE 4, EXTENDED 8, MULTI_LINE 16 are Ruby's 1, 2, 4; a `u`, `e` or `s`
        // is FIXEDENCODING (16), an `n` NOENCODING (32).
        let fixed = pa::REGULAR_EXPRESSION_FLAGS_UTF_8 | pa::REGULAR_EXPRESSION_FLAGS_EUC_JP | pa::REGULAR_EXPRESSION_FLAGS_WINDOWS_31J;
        let enc = if prism_flags & fixed != 0 { 16 } else if prism_flags & pa::REGULAR_EXPRESSION_FLAGS_ASCII_8BIT != 0 { 32 } else { 0 };
        (prism_flags >> 2 & 7) as u8 | enc
    }

    /// The encoding of a Regexp literal's source.
    fn regexp_enc(&self, flags: u32) -> Enc {
        let any = |f: u32| flags & f != 0;
        if any(pa::REGULAR_EXPRESSION_FLAGS_UTF_8) {
            Enc::UTF8
        } else if any(pa::REGULAR_EXPRESSION_FLAGS_EUC_JP) {
            Enc::EUC_JP
        } else if any(pa::REGULAR_EXPRESSION_FLAGS_WINDOWS_31J) {
            Enc::WINDOWS_31J
        } else {
            self.enc
        }
    }

    fn string(&mut self, cx: &mut Cx, bytes: &[u8]) -> Value { self.string_lit(cx, bytes, self.enc, false) }

    /// The encoding of a literal: the source's, or what an escape in it asks for (`\u`: UTF-8).
    /// The flags of a StringNode, an XStringNode, a SymbolNode and an interpolation are the same bits.
    fn lit_enc(&self, flags: u32) -> Enc {
        const _: () = assert!(pa::STRING_FLAGS_FORCED_UTF8_ENCODING == pa::SYMBOL_FLAGS_FORCED_UTF8_ENCODING && pa::STRING_FLAGS_FORCED_BINARY_ENCODING == pa::SYMBOL_FLAGS_FORCED_BINARY_ENCODING);
        if flags & pa::STRING_FLAGS_FORCED_UTF8_ENCODING != 0 {
            Enc::UTF8
        } else if flags & pa::STRING_FLAGS_FORCED_BINARY_ENCODING != 0 {
            Enc::BINARY
        } else {
            self.enc
        }
    }

    /// `new_string`; `frozen` (`# frozen_string_literal: true`) sets `FROZEN_STRING` in its operand.
    fn string_lit(&mut self, cx: &mut Cx, bytes: &[u8], enc: Enc, frozen: bool) -> Value {
        let i = self.literal(bytes, Tag::new(enc, enc.scan(bytes)));
        let i = if frozen { i | crate::insn::FROZEN_STRING } else { i };
        cx.ins(|d| Insn::NewString(d, i))
    }

    /// The index of the program's literal `bytes` (or template) with the tag.
    fn literal(&mut self, bytes: &[u8], tag: Tag) -> u32 {
        let key = (bytes.to_vec(), tag.0);
        match self.strings.get(&key) {
            Some(&i) => i,
            None => {
                let i = self.strings.len() as u32;
                self.strings.insert(key, i);
                self.new_strings.push((bytes.to_vec(), tag));
                i
            }
        }
    }

    /// `**kw` of the elements of keyword arguments, for `Splat::Tail`.  `quiet`: what comes after changes nothing.
    fn tail_hash(&mut self, cx: &mut Cx<'a>, elements: &'a [Node], quiet: bool) -> Result<(Value, Splat)> {
        let [Node { kind: Kind::AssocSplatNode { value }, .. }] = elements else { return Ok((self.hash_of(cx, elements)?, Splat::TailOwn)) };
        let v = match value.as_deref() {
            Some(v) => self.expr(cx, v)?,
            // (a Hash or nil, and nothing the program can reach)
            None => return Ok((self.anonymous(cx, &elements[0], ANON_KWREST)?, Splat::Tail)),
        };
        Ok((cx.ins(|d| Insn::SplatHash(d, v, if quiet { HashCopy::No } else { HashCopy::Pairs })), if quiet { Splat::Tail } else { Splat::TailOwn }))
    }

    /// The arguments of a call: the values, or some of them in an Array (`Splat`), if one is `*x`; and the keywords among
    /// them.  `named`: a call of a method, not `yield`: they may be `Keywords::Names` and `Splat::Tail`.  `block`: is
    /// evaluated after them.
    fn call_args(&mut self, cx: &mut Cx<'a>, a: Option<&'a Node>, named: bool, block: Option<&'a Node>) -> Result<(Vec<Value>, Splat, Keywords)> {
        if let Some(n @ Node { kind: Kind::ArgumentsNode { arguments }, .. }) = a {
            // `g(a, ...)`: `g(a, *, **, &)`.
            if let Some((Node { kind: Kind::ForwardingArgumentsNode, .. }, lead)) = arguments.split_last()
                && !lead.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. }))
            {
                let mut args = Vec::with_capacity(lead.len() + 2);
                for x in lead {
                    args.push(self.expr(cx, x)?);
                }
                let rest = self.anonymous(cx, n, DOTS_REST)?;
                args.push(cx.ins(|d| Insn::SplatArray(d, rest, true)));
                args.push(self.anonymous(cx, n, DOTS_KWREST)?);
                return Ok((args, Splat::Tail, Keywords::Hash));
            }
            if named
                && !matches!(arguments.last(), Some(Node { kind: Kind::ForwardingArgumentsNode, .. }))
                && let Some((lead, rest, kws)) = tail_form(arguments)
            {
                let mut args = Vec::with_capacity(lead.len() + 2);
                for x in lead {
                    args.push(self.expr(cx, x)?);
                }
                let quiet = block.is_none_or(changes_nothing);
                args.push(match rest {
                    Some(Node { kind: Kind::SplatNode { expression }, .. }) => {
                        let v = match expression {
                            Some(x) => self.expr(cx, x)?,
                            None => self.anonymous(cx, n, ANON_REST)?,
                        };
                        let shared = quiet && kws.is_none_or(|k| k.iter().all(changes_nothing));
                        cx.ins(|d| Insn::SplatArray(d, v, shared))
                    }
                    _ => cx.nil(),
                });
                let Some(kws) = kws else { return Ok((args, Splat::Tail, Keywords::None)) };
                let (h, splat) = self.tail_hash(cx, kws, quiet)?;
                args.push(h);
                return Ok((args, splat, Keywords::Hash));
            }
            // `g(*a, *b, **h)`
            if named
                && let Some((Node { kind: Kind::KeywordHashNode { elements }, .. }, lead)) = arguments.split_last()
                && lead.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. }))
            {
                let arr = self.array_of(cx, lead)?;
                let (h, splat) = self.tail_hash(cx, elements, block.is_none_or(changes_nothing))?;
                return Ok((vec![arr, h], splat, Keywords::Hash));
            }
            // `g(*a, ...)`
            if let Some((Node { kind: Kind::ForwardingArgumentsNode, .. }, lead)) = arguments.split_last() {
                let arr = self.array_of(cx, lead)?;
                let rest = self.anonymous(cx, n, DOTS_REST)?;
                let rest = cx.ins(|d| Insn::SplatArray(d, rest, true));
                let arr = cx.ins(|d| Insn::ConcatArray(d, arr, rest));
                let kwrest = self.anonymous(cx, n, DOTS_KWREST)?;
                return Ok((vec![arr, kwrest], Splat::Tail, Keywords::Hash));
            }
            let kw = arguments.last().is_some_and(|x| matches!(x.kind, Kind::KeywordHashNode { .. }));
            // `f(**h)` passes nothing if `h` is empty: as `f(*[**h])`, whose empty Hash `invoke_splat` drops.
            let kw_splat = matches!(arguments.last(), Some(Node { kind: Kind::KeywordHashNode { elements }, .. }) if elements.iter().any(|e| matches!(e.kind, Kind::AssocSplatNode { .. })));
            // `f(*a, &b)`: the Array itself, read after the `to_proc` of `b`, as CRuby (`lone_splats` has `f(*a)`).
            if named
                && block.is_some_and(|b| !matches!(b.kind, Kind::BlockNode { .. }) && changes_nothing(b))
                && let [Node { kind: Kind::SplatNode { expression }, .. }] = &arguments[..]
            {
                let v = match expression {
                    Some(x) => self.expr(cx, x)?,
                    None => self.anonymous(cx, n, ANON_REST)?,
                };
                return Ok((vec![cx.ins(|d| Insn::SplatArray(d, v, true))], Splat::Whole, Keywords::None));
            }
            if kw_splat || arguments.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. })) {
                // `f(x, *a)`: `a` too, which says whether the last argument is one of the splat
                // (a Hash that `ruby2_keywords` marked is keywords only there).
                if let Some((Node { kind: Kind::SplatNode { expression }, .. }, lead)) = arguments.split_last()
                    && !lead.is_empty()
                    && !lead.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. }))
                {
                    let lead = self.array_of(cx, lead)?;
                    let rest = match expression {
                        Some(x) => self.expr(cx, x)?,
                        None => self.anonymous(cx, n, ANON_REST)?,
                    };
                    let rest = cx.ins(|d| Insn::SplatArray(d, rest, false));
                    let all = cx.ins(|d| Insn::ConcatArray(d, lead, rest));
                    return Ok((vec![all, rest], Splat::Whole, Keywords::None));
                }
                return Ok((vec![self.array_of(cx, arguments)?], Splat::Whole, if kw { Keywords::Hash } else { Keywords::None }));
            }
            if named
                && let Some((Node { kind: Kind::KeywordHashNode { elements }, .. }, lead)) = arguments.split_last()
                && let Some(names) = self.keyword_names(elements)
            {
                let mut args = Vec::with_capacity(lead.len() + names.len());
                for x in lead {
                    args.push(self.expr(cx, x)?);
                }
                let mut hash = Vec::new();
                for (e, name) in elements.iter().zip(&names) {
                    let Kind::AssocNode { value, .. } = &e.kind else { unreachable!() };
                    let v = self.expr(cx, value)?;
                    if let Some(n) = name {
                        if self.opt {
                            args.push(v);
                        } else {
                            hash.extend([cx.lit(V::symbol(*n)), v]);
                        }
                    }
                }
                if self.opt {
                    return Ok((args, Splat::No, Keywords::Names(self.kw_list(names.into_iter().flatten().collect()))));
                }
                // `GARUBY_NO_OPT=1`: every call passes a Hash.
                let list = cx.b.list(&hash);
                args.push(cx.ins(|d| Insn::NewHash(d, list)));
                return Ok((args, Splat::No, Keywords::Hash));
            }
            return Ok((self.args(cx, a)?, Splat::No, if kw { Keywords::Hash } else { Keywords::None }));
        }
        Ok((Vec::new(), Splat::No, Keywords::None))
    }

    /// `h.update(v)` for `**v`: nothing if `v` is nil.
    fn update_unless_nil(&mut self, cx: &mut Cx<'a>, h: Value, v: Value) {
        let (some, falsy, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        cx.b.branch(v, some, falsy);
        cx.b.seal(falsy);
        cx.b.switch_to(falsy);
        let nil = cx.nil();
        // (`false` is the TypeError of `update`)
        let is_nil = self.send_fc(cx, nil, intern("equal?"), &[v], true);
        cx.b.branch(is_nil, join, some);
        cx.b.seal(some);
        cx.b.switch_to(some);
        self.send(cx, h, intern("update"), &[v], false, false, BlockArg::None);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
    }

    /// A new Hash of the `AssocNode`s (and `**h`) of a Hash literal or keyword arguments.
    fn hash_of(&mut self, cx: &mut Cx<'a>, elements: &'a [Node]) -> Result<Value> {
        if !elements.iter().any(|e| matches!(e.kind, Kind::AssocSplatNode { .. })) {
            let mut vals = Vec::with_capacity(elements.len() * 2);
            for e in elements {
                let Kind::AssocNode { key, value } = &e.kind else { return self.unsupported(e, pa::kind_name(&e.kind)) };
                vals.push(self.expr(cx, key)?);
                vals.push(self.expr(cx, value)?);
            }
            let list = cx.b.list(&vals);
            return Ok(cx.ins(|d| Insn::NewHash(d, list)));
        }
        // With `**h`: an empty Hash, filled in order.
        let none = cx.b.list(&[]);
        let h = cx.ins(|d| Insn::NewHash(d, none));
        for e in elements {
            match &e.kind {
                Kind::AssocNode { key, value } => {
                    let k = self.expr(cx, key)?;
                    let v = self.expr(cx, value)?;
                    self.send(cx, h, intern("[]="), &[k, v], false, false, BlockArg::None);
                }
                Kind::AssocSplatNode { value } => {
                    let v = match value.as_deref() {
                        // `**nil` is `**{}`
                        Some(Node { kind: Kind::NilNode, .. }) => continue,
                        Some(v) => self.expr(cx, v)?,
                        None => self.anonymous(cx, e, ANON_KWREST)?,
                    };
                    if self.settings.internal && value.is_some() {
                        // (never nil there, and the test costs every startup)
                        self.send(cx, h, intern("update"), &[v], false, false, BlockArg::None);
                    } else {
                        self.update_unless_nil(cx, h, v);
                    }
                }
                k => return self.unsupported(e, pa::kind_name(k)),
            }
        }
        Ok(h)
    }

    /// A new Array of the values of `elements`, some of them `*x`.
    fn array_of(&mut self, cx: &mut Cx<'a>, elements: &'a [Node]) -> Result<Value> {
        let mut acc: Option<Value> = None;
        let mut chunk = Vec::new();
        let concat = |cx: &mut Cx, acc: Option<Value>, x: Value| match acc {
            None => x,
            Some(a) => cx.ins(|d| Insn::ConcatArray(d, a, x)),
        };
        for e in elements {
            match &e.kind {
                Kind::SplatNode { expression } => {
                    if !chunk.is_empty() {
                        let list = cx.b.list(&std::mem::take(&mut chunk));
                        let arr = cx.ins(|d| Insn::NewArray(d, list));
                        acc = Some(concat(cx, acc, arr));
                    }
                    let v = match expression {
                        Some(x) => self.expr(cx, x)?,
                        None => self.anonymous(cx, e, ANON_REST)?,
                    };
                    let s = cx.ins(|d| Insn::SplatArray(d, v, false));
                    acc = Some(concat(cx, acc, s));
                }
                Kind::KeywordHashNode { elements } => chunk.push(self.hash_of(cx, elements)?),
                Kind::BlockArgumentNode { .. } => return self.unsupported(e, pa::kind_name(&e.kind)),
                _ => chunk.push(self.expr(cx, e)?),
            }
        }
        if !chunk.is_empty() || acc.is_none() {
            let list = cx.b.list(&chunk);
            let arr = cx.ins(|d| Insn::NewArray(d, list));
            acc = Some(concat(cx, acc, arr));
        }
        Ok(acc.unwrap())
    }

    /// Assigns the elements of the Array `arr` to the targets of a multiple assignment.
    /// `a, *r, b = arr`: the targets after `*r` (`rights`) take the last elements, but not
    /// those of the ones before it.
    fn destructure(&mut self, cx: &mut Cx<'a>, arr: Value, lefts: &'a [Node], rest: Option<&'a Node>, rights: &'a [Node]) -> Result<()> {
        for (i, t) in lefts.iter().enumerate() {
            let e = cx.ins(|d| Insn::ArrayElement(d, arr, i as u32));
            self.assign_target(cx, t, e)?;
        }
        let (n, npost) = (lefts.len() as u32, rights.len() as u32);
        match rest {
            Some(Node { kind: Kind::SplatNode { expression: Some(t) }, .. }) => {
                let r = cx.ins(|d| Insn::ArrayRest(d, arr, n, npost));
                self.assign_target(cx, t, r)?;
            }
            Some(Node { kind: Kind::SplatNode { expression: None } | Kind::ImplicitRestNode, .. }) | None => {}
            Some(r) => return self.unsupported(r, pa::kind_name(&r.kind)),
        }
        if !rights.is_empty() {
            let post = cx.ins(|d| Insn::ArrayPost(d, arr, n, npost));
            for (i, t) in rights.iter().enumerate() {
                let e = cx.ins(|d| Insn::ArrayElement(d, post, i as u32));
                self.assign_target(cx, t, e)?;
            }
        }
        Ok(())
    }

    fn assign_target(&mut self, cx: &mut Cx<'a>, t: &'a Node, v: Value) -> Result<()> {
        match &t.kind {
            Kind::LocalVariableTargetNode { name, depth } => {
                let loc = self.var(cx, t, *name, *depth)?;
                self.write(cx, loc, v);
            }
            // In a destructured parameter, `def f((a, b))`.
            Kind::RequiredParameterNode { name } => {
                let loc = self.local(cx, *name);
                self.write(cx, loc, v);
            }
            Kind::InstanceVariableTargetNode { name } => self.write(cx, Loc::Ivar(intern(self.name(*name))), v),
            Kind::ClassVariableTargetNode { name } => self.write(cx, Loc::Cvar(intern(self.name(*name))), v),
            Kind::GlobalVariableTargetNode { name } => self.write(cx, Loc::Gvar(intern(self.name(*name))), v),
            Kind::MultiTargetNode { lefts, rest, rights } => {
                let arr = cx.ins(|d| Insn::ToArray(d, v));
                self.destructure(cx, arr, lefts, rest.as_deref(), rights)?;
            }
            // `for *a in c` (prism's index): each element as `*a = x`.
            Kind::SplatNode { .. } => {
                let arr = cx.ins(|d| Insn::ToArray(d, v));
                self.destructure(cx, arr, &[], Some(t), &[])?;
            }
            Kind::CallTargetNode { name, .. } => {
                let (recv, _) = self.target_operands(cx, t)?;
                let fc = t.flags & pa::CALL_NODE_FLAGS_IGNORE_VISIBILITY != 0;
                let mid = intern(self.name(*name));
                // `for o&.x in c`
                if t.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 {
                    self.safe_navigation(cx, recv, |this, cx| Ok(this.send_fc(cx, recv, mid, &[v], fc)))?;
                } else {
                    self.send_fc(cx, recv, mid, &[v], fc);
                }
            }
            Kind::IndexTargetNode { block: None, arguments, .. } => {
                let (recv, args) = self.target_operands(cx, t)?;
                let fc = t.flags & pa::CALL_NODE_FLAGS_IGNORE_VISIBILITY != 0;
                self.aset_i(cx, recv, &args, has_splat(arguments.as_deref()), v, fc);
            }
            Kind::ConstantTargetNode { name } => cx.push(Insn::SetConstant(intern(self.name(*name)), v)),
            Kind::ConstantPathTargetNode { name: Some(name), .. } => {
                let (scope, _) = self.target_operands(cx, t)?;
                cx.push(Insn::SetConstantIn(scope, intern(self.name(*name)), v));
            }
            k => return self.unsupported(t, pa::kind_name(k)),
        }
        Ok(())
    }

    /// The receiver and arguments (the scope for `A::B`) of the target `t`: those `pre_evaluate`
    /// evaluated, or evaluated now.
    fn target_operands(&mut self, cx: &mut Cx<'a>, t: &'a Node) -> Result<(Value, Vec<Value>)> {
        if let Some(ops) = self.pre_targets.remove(&t.id) {
            return Ok(ops);
        }
        match &t.kind {
            Kind::CallTargetNode { receiver, .. } => Ok((self.expr(cx, receiver)?, Vec::new())),
            Kind::IndexTargetNode { receiver, arguments, .. } => {
                let recv = self.expr(cx, receiver)?;
                Ok((recv, self.index_args(cx, arguments.as_deref())?))
            }
            Kind::ConstantPathTargetNode { parent, .. } => Ok((self.constant_scope(cx, parent.as_deref())?, Vec::new())),
            k => self.unsupported(t, pa::kind_name(k)),
        }
    }

    /// Evaluates the operands of the targets of `lefts, *rest, rights = value`, nested ones too.
    fn pre_evaluate(&mut self, cx: &mut Cx<'a>, lefts: &'a [Node], rest: Option<&'a Node>, rights: &'a [Node]) -> Result<()> {
        let rest = match rest {
            Some(Node { kind: Kind::SplatNode { expression: Some(t) }, .. }) => Some(&**t),
            _ => None,
        };
        for t in lefts.iter().chain(rest).chain(rights) {
            match &t.kind {
                Kind::MultiTargetNode { lefts, rest, rights } => self.pre_evaluate(cx, lefts, rest.as_deref(), rights)?,
                Kind::CallTargetNode { .. } | Kind::IndexTargetNode { .. } | Kind::ConstantPathTargetNode { .. } => {
                    let ops = self.target_operands(cx, t)?;
                    self.pre_targets.insert(t.id, ops);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The values of an `ArgumentsNode` (`None`: no arguments).
    fn args(&mut self, cx: &mut Cx<'a>, a: Option<&'a Node>) -> Result<Vec<Value>> {
        let mut args = Vec::new();
        if let Some(a) = a {
            let Kind::ArgumentsNode { arguments } = &a.kind else { return self.unsupported(a, pa::kind_name(&a.kind)) };
            for a in arguments {
                match &a.kind {
                    Kind::SplatNode { .. } | Kind::BlockArgumentNode { .. } => return self.unsupported(a, pa::kind_name(&a.kind)),
                    Kind::KeywordHashNode { elements } => args.push(self.hash_of(cx, elements)?),
                    _ => args.push(self.expr(cx, a)?),
                }
            }
        }
        Ok(args)
    }

    /// The operands of `r[args]` as a write target: the values, or (`*x` among them) one Array.
    fn index_args(&mut self, cx: &mut Cx<'a>, a: Option<&'a Node>) -> Result<Vec<Value>> {
        match a {
            Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) if has_splat(a) => Ok(vec![self.array_of(cx, arguments)?]),
            _ => self.args(cx, a),
        }
    }

    /// `r[args]` (`splat`: `args` is one Array).
    fn aref_i(&mut self, cx: &mut Cx, r: Value, args: &[Value], splat: bool, fc: bool) -> Value {
        if splat { self.send_full(cx, r, BinaryOp::Aref.sym(), args, false, false, BlockArg::None, Splat::Whole, Keywords::None, fc) } else { self.aref(cx, r, args, fc) }
    }

    /// `r[args] = v`.
    fn aset_i(&mut self, cx: &mut Cx, r: Value, args: &[Value], splat: bool, v: Value, fc: bool) {
        if splat {
            let list = cx.b.list(&[v]);
            let last = cx.ins(|d| Insn::NewArray(d, list));
            let all = cx.ins(|d| Insn::ConcatArray(d, args[0], last));
            self.send_full(cx, r, intern("[]="), &[all], false, false, BlockArg::None, Splat::Whole, Keywords::None, fc);
        } else {
            let mut w = args.to_vec();
            w.push(v);
            self.aset(cx, r, &w, fc);
        }
    }

    /// The value of `return x` / `break x` / `next x` (nil for none).
    /// Several values or `*a` are an Array.
    fn jump_value(&mut self, cx: &mut Cx<'a>, arguments: Option<&'a Node>) -> Result<Value> {
        if let Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) = arguments
            && (arguments.len() > 1 || arguments.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. })))
        {
            return self.array_of(cx, arguments);
        }
        match self.args(cx, arguments)?[..] {
            [v] => Ok(v),
            _ => Ok(cx.nil()),
        }
    }

    /// Leaves the code being compiled with `break v`, `next v`, `redo` or `return v`.
    fn leave(&mut self, cx: &mut Cx<'a>, n: &'a Node, exit: Exit, v: Value) -> Result<Value> {
        if let (Some(&l), true) = (cx.loops.last(), exit != Exit::Return) {
            // The ensure clauses entered inside the loop run first.
            let keep = cx.ensures.iter().take_while(|e| e.loops < cx.loops.len()).count();
            self.run_ensures(cx, keep)?;
            // (past the check at the loop's start)
            if exit == Exit::Redo {
                cx.push(Insn::CheckInts(true));
            }
            // `break v`: the value of the loop; `next v` evaluates `v` only.
            if exit == Exit::Break {
                cx.b.def_var(l.value, v);
            }
            cx.b.jump(match exit {
                Exit::Break => l.brk,
                Exit::Next => l.next,
                _ => l.redo,
            });
        } else if cx.scope == Scope::Block && matches!(exit, Exit::Break | Exit::Return) {
            cx.push(if exit == Exit::Break { Insn::Break(v) } else { Insn::NonlocalReturn(v) });
            cx.never_returns();
            return Ok(cx.nil());
        } else if let (Exit::Redo, Some(start)) = (exit, cx.redo) {
            self.run_ensures(cx, 0)?;
            cx.push(Insn::CheckInts(true));
            cx.b.jump(start);
        } else if cx.exits.is_some() {
            self.run_ensures(cx, 0)?;
            let exits = cx.exits.as_mut().unwrap();
            if !exits.contains(&exit) {
                exits.push(exit);
            }
            let (nil, yes) = (cx.nil(), cx.lit(V::TRUE));
            let mut list = vec![nil; exit as usize + 1];
            list[0] = v;
            list[exit as usize] = yes;
            let list = cx.b.list(&list);
            let v = cx.ins(|d| Insn::NewArray(d, list));
            cx.b.ret(v);
        } else if exit == Exit::Return || cx.scope == Scope::Block && exit == Exit::Next {
            // `next` ends this call of the block.
            self.run_ensures(cx, 0)?;
            cx.b.ret(v);
        } else {
            return self.unsupported(n, "break / next / redo outside of a loop or a block");
        }
        cx.dead_block();
        Ok(cx.nil())
    }

    /// What a class body with the `exits` gave (`r`): its value, or one of its `Exit`s, which goes on here.
    fn class_exits(&mut self, cx: &mut Cx<'a>, n: &'a Node, exits: Vec<Exit>, r: Value) -> Result<Value> {
        if exits.is_empty() {
            return Ok(r);
        }
        let v = cx.ins(|d| Insn::ArrayElement(d, r, 0));
        for exit in exits {
            let taken = cx.ins(|d| Insn::ArrayElement(d, r, exit as u32));
            let (out, on) = (cx.b.new_block(), cx.b.new_block());
            cx.b.branch(taken, out, on);
            cx.b.seal(out);
            cx.b.seal(on);
            cx.b.switch_to(out);
            self.leave(cx, n, exit, v)?;
            cx.b.unreachable();
            cx.b.switch_to(on);
        }
        Ok(v)
    }

    /// The optional parameter `v`, or nil if it was not given.
    fn given_or_nil(&mut self, cx: &mut Cx<'a>, v: Value) -> Value {
        let tmp = cx.temp();
        let nil = cx.nil();
        cx.b.def_var(tmp, nil);
        let missing = cx.ins(|d| Insn::ArgumentMissing(d, v));
        let (given, join) = (cx.b.new_block(), cx.b.new_block());
        cx.b.branch(missing, join, given);
        cx.b.seal(given);
        cx.b.switch_to(given);
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        cx.b.use_var(tmp)
    }

    /// The receiver of a call (`self` if there is none).
    fn opt_receiver(&mut self, cx: &mut Cx<'a>, r: Option<&'a Node>) -> Result<Value> {
        match r {
            Some(r) => self.expr(cx, r),
            None => Ok(cx.self_v),
        }
    }

    /// `name op= value` (`op`), else `name &&= value` (`and`) or `name ||= value`, of the constant
    /// `name` of the lexical scope or of `scope::`.  `||=` reads it only if it is defined.
    #[allow(clippy::too_many_arguments)]
    fn constant_op_write(&mut self, cx: &mut Cx<'a>, scope: Option<Value>, name: Cst, value: &'a Node, op: Option<Cst>, and: bool) -> Result<Value> {
        let name = intern(self.name(name));
        let read = |cx: &mut Cx<'a>| match scope {
            None => cx.ins(|d| Insn::GetConstant(d, name)),
            Some(s) => cx.ins(|d| Insn::GetConstantFrom(d, s, name)),
        };
        let write = |_: &mut Self, cx: &mut Cx<'a>, v: Value| match scope {
            None => cx.push(Insn::SetConstant(name, v)),
            Some(s) => cx.push(Insn::SetConstantIn(s, name, v)),
        };
        if let Some(op) = op {
            let cur = read(cx);
            let rhs = self.expr(cx, value)?;
            let v = self.send(cx, cur, intern(self.name(op)), &[rhs], true, false, BlockArg::None);
            write(self, cx, v);
            return Ok(v);
        }
        if and {
            let cur = read(cx);
            return self.logical_write(cx, cur, value, true, write);
        }
        let tmp = cx.temp();
        let (what, recv) = match scope {
            None => (DefinedType::Const, cx.self_v),
            Some(s) => (DefinedType::ConstFrom, s),
        };
        let defined = cx.ins(|dst| Insn::Defined { dst, what, name, recv });
        let (get, join) = (cx.b.new_block(), cx.b.new_block());
        let nil = cx.nil();
        cx.b.def_var(tmp, nil);
        cx.b.branch(defined, get, join);
        cx.b.seal(get);
        cx.b.switch_to(get);
        let cur = read(cx);
        cx.b.def_var(tmp, cur);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        let cur = cx.b.use_var(tmp);
        self.logical_write(cx, cur, value, false, write)
    }

    /// `||=` (`and` false) or `&&=` on a value `cur` already read: if it decides, `value` is
    /// evaluated and given to `write`.  The result is the value of the expression.
    fn logical_write(&mut self, cx: &mut Cx<'a>, cur: Value, value: &'a Node, and: bool, write: impl FnOnce(&mut Self, &mut Cx<'a>, Value)) -> Result<Value> {
        let tmp = cx.temp();
        cx.b.def_var(tmp, cur);
        let (assign, join) = (cx.b.new_block(), cx.b.new_block());
        if and { cx.b.branch(cur, assign, join) } else { cx.b.branch(cur, join, assign) }
        cx.b.seal(assign);
        cx.b.switch_to(assign);
        let v = self.expr(cx, value)?;
        write(self, cx, v);
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// `x &&= v` (`and`) or `x ||= v`.
    fn logical_assign(&mut self, cx: &mut Cx<'a>, loc: Loc, value: &'a Node, and: bool) -> Result<Value> {
        let tmp = cx.temp();
        let cur = self.read(cx, loc);
        cx.b.def_var(tmp, cur);
        let (assign, join) = (cx.b.new_block(), cx.b.new_block());
        if and { cx.b.branch(cur, assign, join) } else { cx.b.branch(cur, join, assign) }
        cx.b.seal(assign);
        cx.b.switch_to(assign);
        let v = self.expr(cx, value)?;
        self.write(cx, loc, v);
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    #[cold]
    #[inline(never)]
    fn too_deep<T>(&self, n: &Node) -> Result<T> {
        Err(CompileError { line: self.pr.line_of(n.loc.start), msg: "stack level too deep".into(), too_deep: true, syntax: false })
    }

    /// Compiles `n`; its instructions get its line.
    fn expr(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<Value> {
        if crate::vm::native_sp() < self.native_floor {
            return self.too_deep(n);
        }
        let outer = cx.b.set_line(self.pr.line_of(n.loc.start));
        let v = self.expr_at_line(cx, n);
        cx.b.set_line(outer);
        v
    }

    fn expr_at_line(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<Value> {
        match &n.kind {
            Kind::StatementsNode { body } => {
                let mut v = None;
                // `BEGIN { }` (only at the top level) runs before everything else.
                let is_begin = |s: &Node| matches!(s.kind, Kind::PreExecutionNode { .. });
                if self.begin_in_file && body.iter().any(is_begin) {
                    for s in body.iter().filter(|s| is_begin(s)) {
                        let Kind::PreExecutionNode { statements } = &s.kind else { unreachable!() };
                        self.opt(cx, statements.as_deref())?;
                    }
                    for s in body.iter() {
                        v = if is_begin(s) { None } else { Some(self.expr(cx, s)?) };
                    }
                    return Ok(v.unwrap_or_else(|| cx.nil()));
                }
                for s in body {
                    v = Some(self.expr(cx, s)?);
                }
                Ok(v.unwrap_or_else(|| cx.nil()))
            }
            Kind::ParenthesesNode { body } => self.opt(cx, body.as_deref()),
            Kind::ElseNode { statements } => self.opt(cx, statements.as_deref()),
            Kind::NilNode => Ok(cx.nil()),
            Kind::TrueNode => Ok(cx.lit(V::TRUE)),
            Kind::FalseNode => Ok(cx.lit(V::FALSE)),
            Kind::SelfNode => Ok(cx.self_v),
            Kind::IntegerNode { value } => Ok(self.int_lit(cx, value)),
            // `3r`, `1.5r`: a call of a private Kernel method (rational.rb), as `__float_bits`.
            Kind::RationalNode { numerator, denominator } => {
                let (num, den) = (self.int_lit(cx, numerator), self.int_lit(cx, denominator));
                let s = cx.self_v;
                Ok(self.send_fc(cx, s, intern("__rational"), &[num, den], true))
            }
            // `2i`, `1.5i`, `3ri`: `__imaginary(n)` (complex.rb), as `__rational`.
            Kind::ImaginaryNode { numeric } => {
                let v = self.expr(cx, numeric)?;
                let s = cx.self_v;
                Ok(self.send_fc(cx, s, intern("__imaginary"), &[v], true))
            }
            // A flonum is a `lit`; another Float is made at run time from its bits (docs/float.md).
            Kind::FloatNode { value } => match V::flonum(*value) {
                Some(v) => Ok(cx.lit(v)),
                None => {
                    let b = value.to_bits();
                    let (hi, lo) = (cx.lit(V::fixnum((b >> 32) as i64).unwrap()), cx.lit(V::fixnum((b & 0xffff_ffff) as i64).unwrap()));
                    let s = cx.self_v;
                    Ok(self.send_fc(cx, s, intern("__float_bits"), &[hi, lo], true))
                }
            },
            Kind::StringNode { unescaped } => Ok(self.string_lit(cx, unescaped, self.lit_enc(n.flags), n.flags & pa::STRING_FLAGS_FROZEN != 0)),
            // A method call on self, as CRuby: a user-defined Kernel#` is used.
            Kind::XStringNode { unescaped } => {
                let s = self.string_lit(cx, unescaped, self.lit_enc(n.flags), false);
                Ok(self.send_fc(cx, cx.self_v, intern("`"), &[s], true))
            }
            Kind::InterpolatedXStringNode { parts } => {
                let s = self.interpolation(cx, parts)?;
                Ok(self.send_fc(cx, cx.self_v, intern("`"), &[s], true))
            }
            Kind::RegularExpressionNode { .. } | Kind::InterpolatedRegularExpressionNode { .. } => self.regexp(cx, n),
            // `if /re/` is `/re/ =~ $_`
            Kind::MatchLastLineNode { .. } | Kind::InterpolatedMatchLastLineNode { .. } => {
                let re = self.regexp(cx, n)?;
                let line = cx.ins(|d| Insn::GetGlobal(d, intern("$_")));
                Ok(self.send(cx, re, intern("=~"), &[line], false, false, BlockArg::None))
            }
            // (a number too large for prism is 0)
            Kind::NumberedReferenceReadNode { number: 0 } => Ok(cx.nil()),
            Kind::NumberedReferenceReadNode { number } => Ok(cx.ins(|d| Insn::GetSpecial(d, *number))),
            Kind::BackReferenceReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetGlobal(d, name)))
            }
            Kind::SourceFileNode { filepath } => Ok(self.string_lit(cx, filepath, Enc::UTF8, false)),
            // `__ENCODING__`: `__encoding` (encoding.rb), as `__rational`, of the encoding's number.
            Kind::SourceEncodingNode => {
                let s = cx.self_v;
                let i = cx.lit(V::fixnum(self.enc.index() as i64).unwrap());
                Ok(self.send_fc(cx, s, intern("__encoding"), &[i], true))
            }
            Kind::SourceLineNode => Ok(cx.lit(V::fixnum(self.pr.line_of(n.loc.start) as i64).unwrap())),
            // `[a, k: v]`: the keywords of an Array literal are a Hash element.
            Kind::HashNode { elements } | Kind::KeywordHashNode { elements } => self.hash_of(cx, elements),
            Kind::LambdaNode { locals, parameters, body } => {
                let id = self.block_func(cx, locals, parameters.as_deref(), body.as_deref(), self.pr.line_of(n.loc.start))?;
                let env = cx.env;
                Ok(cx.ins(|d| Insn::NewLambda(d, id, env)))
            }
            // `r[args] op= v`, `r.x op= v`, and their `||=` / `&&=`: the receiver and the
            // arguments are evaluated once.
            Kind::IndexOperatorWriteNode { receiver, arguments, block: None, binary_operator, value } => {
                let fc = fcall(n, receiver.as_deref());
                let r = self.opt_receiver(cx, receiver.as_deref())?;
                let sp = has_splat(arguments.as_deref());
                let args = self.index_args(cx, arguments.as_deref())?;
                let cur = self.aref_i(cx, r, &args, sp, fc);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, cur, intern(self.name(*binary_operator)), &[rhs], true, false, BlockArg::None);
                self.aset_i(cx, r, &args, sp, v, fc);
                Ok(v)
            }
            Kind::IndexOrWriteNode { receiver, arguments, block: None, value } | Kind::IndexAndWriteNode { receiver, arguments, block: None, value } => {
                let and = matches!(n.kind, Kind::IndexAndWriteNode { .. });
                let fc = fcall(n, receiver.as_deref());
                let r = self.opt_receiver(cx, receiver.as_deref())?;
                let sp = has_splat(arguments.as_deref());
                let args = self.index_args(cx, arguments.as_deref())?;
                let cur = self.aref_i(cx, r, &args, sp, fc);
                self.logical_write(cx, cur, value, and, |this, cx, v| {
                    this.aset_i(cx, r, &args, sp, v, fc);
                })
            }
            // `r.x op= v` and the rest: `r&.x op= v` does nothing if `r` is nil.
            Kind::CallOperatorWriteNode { receiver, read_name, write_name, binary_operator, value } => {
                let fc = fcall(n, receiver.as_deref());
                let r = self.opt_receiver(cx, receiver.as_deref())?;
                let (read, op, write) = (intern(self.name(*read_name)), intern(self.name(*binary_operator)), intern(self.name(*write_name)));
                let rest = move |this: &mut Self, cx: &mut Cx<'a>| {
                    let cur = this.send_fc(cx, r, read, &[], fc);
                    let rhs = this.expr(cx, value)?;
                    let v = this.send(cx, cur, op, &[rhs], true, false, BlockArg::None);
                    this.send_fc(cx, r, write, &[v], fc);
                    Ok(v)
                };
                if n.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 { self.safe_navigation(cx, r, rest) } else { rest(self, cx) }
            }
            Kind::CallOrWriteNode { receiver, read_name, write_name, value } | Kind::CallAndWriteNode { receiver, read_name, write_name, value } => {
                let and = matches!(n.kind, Kind::CallAndWriteNode { .. });
                let fc = fcall(n, receiver.as_deref());
                let r = self.opt_receiver(cx, receiver.as_deref())?;
                let (read, write) = (intern(self.name(*read_name)), intern(self.name(*write_name)));
                let rest = move |this: &mut Self, cx: &mut Cx<'a>| {
                    let cur = this.send_fc(cx, r, read, &[], fc);
                    this.logical_write(cx, cur, value, and, |this, cx, v| {
                        this.send_fc(cx, r, write, &[v], fc);
                    })
                };
                if n.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 { self.safe_navigation(cx, r, rest) } else { rest(self, cx) }
            }
            Kind::ImplicitNode { value } => self.expr(cx, value),
            // `END { }`: `at_exit { }`, registered once per site (a global flag named by the block's FuncId).
            Kind::PostExecutionNode { statements } => {
                // CRuby: SyntaxError (`END { break }`); at_exit would loop (`redo`) or return oddly.
                if statements.as_deref().is_some_and(|s| end_bad_jump(s, false)) {
                    return self.unsupported(n, "break / next / redo directly in END { }");
                }
                // Prism gives END no scope of its own (as the block of a `for`): its variables are those around.
                let id = self.new_func();
                let f = self.function(id, &cx.name, Scope::Block, cx.block_level + 1, cx.definee, &[], &[], statements.as_deref(), true)?;
                self.put_func(id, f);
                let flag = intern(&format!("$__end_{}", id.0));
                let done = cx.ins(|d| Insn::GetGlobal(d, flag));
                let (reg, join) = (cx.b.new_block(), cx.b.new_block());
                cx.b.branch(done, join, reg);
                cx.b.seal(reg);
                cx.b.switch_to(reg);
                let t = cx.lit(V::TRUE);
                cx.push(Insn::SetGlobal(flag, t));
                let env = cx.env;
                let slf = cx.self_v;
                self.send_full(cx, slf, intern("at_exit"), &[], false, false, BlockArg::Literal(id, env), Splat::No, Keywords::None, true);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                Ok(cx.nil())
            }
            // `/(?<x>..)/ =~ s`: x = $~ ? $~[:x] : nil (`__match_capture` is nil's / MatchData's, prelude.rb).
            Kind::MatchWriteNode { call, targets } => {
                let r = self.expr(cx, call)?;
                for t in targets {
                    let Kind::LocalVariableTargetNode { name, .. } = &t.kind else { return self.unsupported(t, pa::kind_name(&t.kind)) };
                    let m = cx.ins(|d| Insn::GetGlobal(d, intern("$~")));
                    let key = cx.lit(V::symbol(intern(self.name(*name))));
                    let v = self.send(cx, m, intern("__match_capture"), &[key], false, false, BlockArg::None);
                    self.assign_target(cx, t, v)?;
                }
                Ok(r)
            }
            Kind::DefinedNode { value } => self.defined(cx, value),
            Kind::AliasMethodNode { new_name, old_name } => {
                let name = |s: &Node| match &s.kind {
                    Kind::SymbolNode { unescaped } => std::str::from_utf8(unescaped).ok().map(intern),
                    _ => None,
                };
                let (Some(new), Some(old)) = (name(new_name), name(old_name)) else {
                    // An interpolated Symbol: a hidden method resolves the class of the lexical scope.
                    let new = self.expr(cx, new_name)?;
                    let old = self.expr(cx, old_name)?;
                    let s = cx.self_v;
                    self.send_fc(cx, s, intern("__alias_method"), &[new, old], true);
                    return Ok(cx.nil());
                };
                cx.push(Insn::SetMethodAlias(new, old));
                Ok(cx.nil())
            }
            // `alias $new $old`: as YARV's `core#set_variable_alias`, a call of a hidden method.
            Kind::AliasGlobalVariableNode { new_name, old_name } => {
                let name = |this: &Self, g: &Node| match &g.kind {
                    Kind::GlobalVariableReadNode { name } | Kind::BackReferenceReadNode { name } => Ok(intern(this.name(*name))),
                    k => this.unsupported(g, pa::kind_name(k)),
                };
                let (new, old) = (name(self, new_name)?, name(self, old_name)?);
                let (new, old) = (cx.lit(V::symbol(new)), cx.lit(V::symbol(old)));
                let s = cx.self_v;
                self.send_fc(cx, s, intern("__alias_global"), &[new, old], true);
                Ok(cx.nil())
            }
            Kind::UndefNode { names } => {
                for name in names {
                    let v = self.expr(cx, name)?;
                    cx.push(Insn::UndefMethod(v));
                }
                Ok(cx.nil())
            }
            Kind::ArrayNode { elements } => {
                // `[1, **h]`: no element if `h` is empty
                if let Some((Node { kind: Kind::KeywordHashNode { elements: kw }, .. }, lead)) = elements.split_last()
                    && kw.iter().all(|e| matches!(e.kind, Kind::AssocSplatNode { .. }))
                {
                    let arr = self.array_of(cx, lead)?;
                    let h = self.hash_of(cx, kw)?;
                    let tmp = cx.temp();
                    cx.b.def_var(tmp, arr);
                    let empty = self.send(cx, h, intern("empty?"), &[], false, false, BlockArg::None);
                    let (some, join) = (cx.b.new_block(), cx.b.new_block());
                    cx.b.branch(empty, join, some);
                    cx.b.seal(some);
                    cx.b.switch_to(some);
                    let list = cx.b.list(&[h]);
                    let last = cx.ins(|d| Insn::NewArray(d, list));
                    let all = cx.ins(|d| Insn::ConcatArray(d, arr, last));
                    cx.b.def_var(tmp, all);
                    cx.b.jump(join);
                    cx.b.seal(join);
                    cx.b.switch_to(join);
                    return Ok(cx.b.use_var(tmp));
                }
                if n.flags & pa::ARRAY_NODE_FLAGS_CONTAINS_SPLAT != 0 {
                    return self.array_of(cx, elements);
                }
                if elements.len() >= LONG_LITERAL
                    && let Some(vals) = elements.iter().map(immediate).collect::<Option<Box<[V]>>>()
                {
                    self.arrays.push(vals);
                    let i = self.first_array + self.arrays.len() as u32 - 1;
                    return Ok(cx.ins(|d| Insn::DupArray(d, i)));
                }
                // (a very long one in pieces: not all its elements are in registers at once)
                let mut all = None;
                for part in elements.chunks(MAX_ELEMENTS).chain(elements.is_empty().then_some(elements.as_slice())) {
                    let mut vals = Vec::with_capacity(part.len());
                    for e in part {
                        vals.push(self.expr(cx, e)?);
                    }
                    let list = cx.b.list(&vals);
                    let arr = cx.ins(|d| Insn::NewArray(d, list));
                    all = Some(match all {
                        Some(a) => cx.ins(|d| Insn::ConcatArray(d, a, arr)),
                        None => arr,
                    });
                }
                Ok(all.expect("an Array of at least one part"))
            }
            Kind::RangeNode { left, right } => {
                let begin = self.opt(cx, left.as_deref())?;
                let end = self.opt(cx, right.as_deref())?;
                let exclusive = n.flags & pa::RANGE_FLAGS_EXCLUDE_END != 0;
                Ok(cx.ins(|dst| Insn::NewRange { dst, begin, end, exclusive }))
            }
            Kind::MultiWriteNode { lefts, rest, rights, value } => {
                self.pre_evaluate(cx, lefts, rest.as_deref(), rights)?;
                let v = self.expr(cx, value)?;
                let arr = cx.ins(|d| Insn::ToArray(d, v));
                self.destructure(cx, arr, lefts, rest.as_deref(), rights)?;
                Ok(v)
            }
            Kind::InterpolatedSymbolNode { parts } => {
                let s = self.interpolation(cx, parts)?;
                Ok(cx.ins(|d| Insn::Intern(d, s)))
            }
            Kind::InterpolatedStringNode { parts } => self.interpolation(cx, parts),
            Kind::InstanceVariableReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(self.read(cx, Loc::Ivar(name)))
            }
            Kind::InstanceVariableWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                self.write(cx, Loc::Ivar(intern(self.name(*name))), v);
                Ok(v)
            }
            Kind::InstanceVariableOperatorWriteNode { name, value, binary_operator } => {
                let loc = Loc::Ivar(intern(self.name(*name)));
                let lhs = self.read(cx, loc);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true, false, BlockArg::None);
                self.write(cx, loc, v);
                Ok(v)
            }
            Kind::InstanceVariableAndWriteNode { name, value } | Kind::InstanceVariableOrWriteNode { name, value } => {
                let loc = Loc::Ivar(intern(self.name(*name)));
                self.logical_assign(cx, loc, value, matches!(n.kind, Kind::InstanceVariableAndWriteNode { .. }))
            }
            Kind::ClassVariableReadNode { name } => Ok(self.read(cx, Loc::Cvar(intern(self.name(*name))))),
            Kind::ClassVariableWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                self.write(cx, Loc::Cvar(intern(self.name(*name))), v);
                Ok(v)
            }
            Kind::ClassVariableOperatorWriteNode { name, value, binary_operator } => {
                let loc = Loc::Cvar(intern(self.name(*name)));
                let lhs = self.read(cx, loc);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true, false, BlockArg::None);
                self.write(cx, loc, v);
                Ok(v)
            }
            Kind::GlobalVariableOperatorWriteNode { name, value, binary_operator } => {
                let loc = Loc::Gvar(intern(self.name(*name)));
                let lhs = self.read(cx, loc);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true, false, BlockArg::None);
                self.write(cx, loc, v);
                Ok(v)
            }
            Kind::GlobalVariableAndWriteNode { name, value } => {
                let loc = Loc::Gvar(intern(self.name(*name)));
                self.logical_assign(cx, loc, value, true)
            }
            // `$x ||= v` does not read `$x` if it is not defined (no -w "not initialized" warning).
            Kind::GlobalVariableOrWriteNode { name, value } => {
                let name = intern(self.name(*name));
                let tmp = cx.temp();
                let self_v = cx.self_v;
                let defined = cx.ins(|dst| Insn::Defined { dst, what: DefinedType::Gvar, name, recv: self_v });
                let (get, join) = (cx.b.new_block(), cx.b.new_block());
                let nil = cx.nil();
                cx.b.def_var(tmp, nil);
                cx.b.branch(defined, get, join);
                cx.b.seal(get);
                cx.b.switch_to(get);
                let cur = self.read(cx, Loc::Gvar(name));
                cx.b.def_var(tmp, cur);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                let cur = cx.b.use_var(tmp);
                self.logical_write(cx, cur, value, false, |this, cx, v| this.write(cx, Loc::Gvar(name), v))
            }
            Kind::ClassVariableAndWriteNode { name, value } => self.logical_assign(cx, Loc::Cvar(intern(self.name(*name))), value, true),
            // `@@x ||= v` does not read `@@x` if it is not defined (no NameError), as in CRuby.
            Kind::ClassVariableOrWriteNode { name, value } => {
                let name = intern(self.name(*name));
                let tmp = cx.temp();
                let self_v = cx.self_v;
                let defined = cx.ins(|dst| Insn::Defined { dst, what: DefinedType::Cvar, name, recv: self_v });
                let (get, join) = (cx.b.new_block(), cx.b.new_block());
                let nil = cx.nil();
                cx.b.def_var(tmp, nil);
                cx.b.branch(defined, get, join);
                cx.b.seal(get);
                cx.b.switch_to(get);
                let cur = self.read(cx, Loc::Cvar(name));
                cx.b.def_var(tmp, cur);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                let cur = cx.b.use_var(tmp);
                self.logical_write(cx, cur, value, false, |this, cx, v| this.write(cx, Loc::Cvar(name), v))
            }
            Kind::SymbolNode { unescaped } => match std::str::from_utf8(unescaped) {
                Ok(name) if name.is_ascii() || self.lit_enc(n.flags) == Enc::UTF8 => Ok(cx.lit(V::symbol(intern(name)))),
                _ if self.lit_enc(n.flags).scan(unescaped) != crate::enc::CR_BROKEN => Ok(cx.lit(V::symbol(crate::insn::intern_raw(unescaped, self.lit_enc(n.flags))))),
                _ => self.unsupported(n, "a broken Symbol"),
            },
            Kind::CaseNode { predicate, conditions, else_clause } => self.case(cx, predicate.as_deref(), conditions, else_clause.as_deref()),
            Kind::CaseMatchNode { predicate, conditions, else_clause } => match predicate.as_deref() {
                Some(subject) => self.case_match(cx, n, subject, conditions, else_clause.as_deref()),
                None => self.unsupported(n, "case/in without a subject"),
            },
            Kind::MatchRequiredNode { value, pattern } => {
                let err = self.pattern_error(cx);
                let cache = self.deconstruct_cache(cx);
                let v = self.expr(cx, value)?;
                let fail = cx.b.new_block();
                self.pattern(cx, pattern, v, fail, Some(err), Some(cache))?;
                let matched = cx.b.current();
                cx.b.seal(fail);
                cx.b.switch_to(fail);
                self.no_match(cx, n, v, Some(err));
                cx.b.switch_to(matched);
                Ok(cx.nil())
            }
            Kind::MatchPredicateNode { value, pattern } => {
                let tmp = cx.temp();
                let cache = self.deconstruct_cache(cx);
                let v = self.expr(cx, value)?;
                let (fail, join) = (cx.b.new_block(), cx.b.new_block());
                self.pattern(cx, pattern, v, fail, None, Some(cache))?;
                let t = cx.lit(V::TRUE);
                cx.b.def_var(tmp, t);
                cx.b.jump(join);
                cx.b.seal(fail);
                cx.b.switch_to(fail);
                let f = cx.lit(V::FALSE);
                cx.b.def_var(tmp, f);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                Ok(cx.b.use_var(tmp))
            }
            Kind::ConstantReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetConstant(d, name)))
            }
            Kind::ConstantWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                cx.push(Insn::SetConstant(intern(self.name(*name)), v));
                Ok(v)
            }
            Kind::ConstantPathNode { parent, name: Some(name) } => {
                let scope = self.constant_scope(cx, parent.as_deref())?;
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetConstantFrom(d, scope, name)))
            }
            Kind::ConstantPathWriteNode { target, value } => {
                let Kind::ConstantPathNode { parent, name: Some(name) } = &target.kind else { return self.unsupported(target, pa::kind_name(&target.kind)) };
                let scope = self.constant_scope(cx, parent.as_deref())?;
                let v = self.expr(cx, value)?;
                cx.push(Insn::SetConstantIn(scope, intern(self.name(*name)), v));
                Ok(v)
            }
            // `X op= v`, `X ||= v`, `X &&= v`, and the same of `A::X` (`A` evaluated once).
            Kind::ConstantOperatorWriteNode { name, value, binary_operator } => self.constant_op_write(cx, None, *name, value, Some(*binary_operator), false),
            Kind::ConstantOrWriteNode { name, value } | Kind::ConstantAndWriteNode { name, value } => {
                self.constant_op_write(cx, None, *name, value, None, matches!(n.kind, Kind::ConstantAndWriteNode { .. }))
            }
            Kind::ConstantPathOperatorWriteNode { target, value, .. } | Kind::ConstantPathOrWriteNode { target, value } | Kind::ConstantPathAndWriteNode { target, value } => {
                let Kind::ConstantPathNode { parent, name: Some(name) } = &target.kind else { return self.unsupported(target, pa::kind_name(&target.kind)) };
                let scope = self.constant_scope(cx, parent.as_deref())?;
                let op = match n.kind {
                    Kind::ConstantPathOperatorWriteNode { binary_operator, .. } => Some(binary_operator),
                    _ => None,
                };
                self.constant_op_write(cx, Some(scope), *name, value, op, matches!(n.kind, Kind::ConstantPathAndWriteNode { .. }))
            }
            // `# shareable_constant_value:`: the values are not made shareable (frozen) yet.
            Kind::ShareableConstantNode { write } => self.expr(cx, write),
            Kind::GlobalVariableReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetGlobal(d, name)))
            }
            Kind::GlobalVariableWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                self.write(cx, Loc::Gvar(intern(self.name(*name))), v);
                Ok(v)
            }
            Kind::ClassNode { locals, constant_path, superclass, body, name } => {
                let under = self.class_under(cx, constant_path)?;
                let superclass = if superclass.as_deref().is_some_and(|s| matches!(s.kind, Kind::NilNode)) {
                    // `class C < nil` is a TypeError, unlike no superclass: let `Class.new(nil)` raise it
                    let cls = cx.ins(|d| Insn::GetConstant(d, intern("Class")));
                    let nil = cx.nil();
                    self.send(cx, cls, intern("new"), &[nil], false, false, BlockArg::None)
                } else {
                    self.opt(cx, superclass.as_deref())?
                };
                let id = self.new_func();
                let f = self.function(id, &format!("<class:{}>", self.name(*name)), Scope::Method, 0, Definee::SelfClass, &[], locals, body.as_deref(), false)?;
                let exits = std::mem::take(&mut self.body_exits);
                self.put_func(id, f);
                let name = intern(self.name(*name));
                let v = cx.ins(|dst| Insn::DefineClass { dst, name, superclass, body: id, module: false, under });
                self.class_exits(cx, n, exits, v)
            }
            Kind::ModuleNode { locals, constant_path, body, name } => {
                let under = self.class_under(cx, constant_path)?;
                let superclass = cx.nil();
                let id = self.new_func();
                let f = self.function(id, &format!("<module:{}>", self.name(*name)), Scope::Method, 0, Definee::SelfClass, &[], locals, body.as_deref(), false)?;
                let exits = std::mem::take(&mut self.body_exits);
                self.put_func(id, f);
                let name = intern(self.name(*name));
                let v = cx.ins(|dst| Insn::DefineClass { dst, name, superclass, body: id, module: true, under });
                self.class_exits(cx, n, exits, v)
            }
            Kind::SingletonClassNode { locals, expression, body } => {
                let target = self.expr(cx, expression)?;
                let id = self.new_func();
                let f = self.function(id, "singleton class", Scope::Method, 0, Definee::SelfClass, &[], locals, body.as_deref(), false)?;
                let exits = std::mem::take(&mut self.body_exits);
                self.put_func(id, f);
                let v = cx.ins(|dst| Insn::SingletonClass { dst, target, body: id });
                self.class_exits(cx, n, exits, v)
            }
            Kind::SuperNode { arguments, block } => {
                let (args, splat, kw) = self.call_args(cx, arguments.as_deref(), true, block.as_deref())?;
                // `super(...)`: the method's block goes on, as without a block literal.
                self.super_(cx, &args, block.as_deref(), splat, kw)
            }
            Kind::ForwardingSuperNode { block } => {
                if let (true, Some(why)) = (self.method_params.is_empty(), self.eval_zsuper) {
                    return self.unsupported(n, why);
                }
                if self.method_params.is_empty() || cx.definee != Definee::Unknown {
                    // A RuntimeError when it runs (vm.rs, as CRuby's): no method's parameters to pass.
                    let s = cx.self_v;
                    return Ok(self.send_full(cx, s, intern("__zsuper_outside"), &[], false, false, BlockArg::None, Splat::No, Keywords::None, true));
                }
                // The current values of the method's parameters, `*rest` spread and the keywords
                // as keywords.
                let params = self.method_params.last().unwrap().clone();
                let (mut args, mut arr, mut kw, mut own) = (Vec::new(), None, false, false);
                // (`*rest` is the last but for keywords)
                let mut tail = false;
                let quiet = block.as_deref().is_none_or(changes_nothing);
                let concat = |cx: &mut Cx<'a>, arr: Option<Value>, x: Value| match arr {
                    None => x,
                    Some(a) => cx.ins(|d| Insn::ConcatArray(d, a, x)),
                };
                // `def m(a, k: 1)`: the names, as `super(a, k: k)`.
                let last = params.last().filter(|p| self.opt && p.kind == ParamKind::Keywords && p.keyword_rest.is_none());
                let named = last.filter(|p| p.keywords.len() <= MAX_NAMES && !params.iter().any(|q| q.kind == ParamKind::Rest));
                let names = named.map(|p| p.keyword_order().map(|k| k.0).collect::<Vec<_>>());
                for (i, p) in params.iter().enumerate() {
                    if p.kind == ParamKind::Keywords && let Some(names) = &names {
                        for &name in names {
                            let loc = self.zsuper_loc(cx, name)?;
                            args.push(self.read(cx, loc));
                        }
                        let names = names.iter().map(|&n| intern(self.name(n))).collect();
                        let list = self.kw_list(names);
                        return self.super_(cx, &args, block.as_deref(), Splat::No, Keywords::Names(list));
                    }
                    let v = match (p.kind, p.name) {
                        // The second `_` of `def m(_, _)` is not the variable `_`: as it was given.
                        (k, Some(name)) if k != ParamKind::Keywords && cx.scope == Scope::Method && params[..i].iter().any(|q| q.name == Some(name)) => {
                            let v = cx.b.param(1 + i);
                            if p.default.is_none() { v } else { self.given_or_nil(cx, v) }
                        }
                        (ParamKind::Keywords, _) => {
                            kw = true;
                            if p.keywords.is_empty() && let Some(Some(rest)) = p.keyword_rest && !params.iter().any(|q| q.kind == ParamKind::Post) {
                                let loc = self.zsuper_loc(cx, rest)?;
                                let r = self.read(cx, loc);
                                args.push(if HIDDEN.contains(&rest) { r } else { cx.ins(|d| Insn::SplatHash(d, r, if quiet { HashCopy::No } else { HashCopy::Pairs })) });
                                own = !HIDDEN.contains(&rest) && !quiet;
                                continue;
                            }
                            own = true;
                            let mut pairs = Vec::new();
                            for (name, _) in p.keyword_order() {
                                pairs.push(cx.lit(V::symbol(intern(self.name(name)))));
                                let loc = self.zsuper_loc(cx, name)?;
                                pairs.push(self.read(cx, loc));
                            }
                            let pairs = cx.b.list(&pairs);
                            let mut h = cx.ins(|d| Insn::NewHash(d, pairs));
                            if let Some(Some(rest)) = p.keyword_rest {
                                // CRuby's order: the `**rest` ones first.
                                let loc = self.zsuper_loc(cx, rest)?;
                                let r = self.read(cx, loc);
                                let all = cx.ins(|d| Insn::SplatHash(d, r, HashCopy::Super));
                                h = self.send(cx, all, intern("update"), &[h], false, false, BlockArg::None);
                            }
                            h
                        }
                        (_, None) => return self.unsupported(n, "super without arguments with `it` or a destructured parameter"),
                        (_, Some(name)) => {
                            let loc = self.zsuper_loc(cx, name)?;
                            self.read(cx, loc)
                        }
                    };
                    if p.kind == ParamKind::Rest && params[i + 1..].iter().all(|q| q.kind == ParamKind::Keywords) {
                        // As `f(x, *a, **k)` (`call_args`).
                        tail = true;
                        args.push(cx.ins(|d| Insn::SplatArray(d, v, quiet)));
                    } else if p.kind == ParamKind::Rest {
                        let list = cx.b.list(&std::mem::take(&mut args));
                        let lead = cx.ins(|d| Insn::NewArray(d, list));
                        let a = concat(cx, arr, lead);
                        let s = cx.ins(|d| Insn::SplatArray(d, v, false));
                        arr = Some(concat(cx, Some(a), s));
                    } else {
                        args.push(v);
                    }
                }
                let keywords = if kw { Keywords::Hash } else { Keywords::None };
                if arr.is_none() {
                    if kw && !tail {
                        let none = cx.nil();
                        args.insert(args.len() - 1, none);
                    }
                    let splat = if own { Splat::TailOwn } else if tail || kw { Splat::Tail } else { Splat::No };
                    return self.super_(cx, &args, block.as_deref(), splat, keywords);
                }
                // As one Array, so that an empty Hash of keywords passes nothing.
                let list = cx.b.list(&args);
                let tail = cx.ins(|d| Insn::NewArray(d, list));
                let a = concat(cx, arr, tail);
                self.super_(cx, &[a], block.as_deref(), Splat::Whole, keywords)
            }
            Kind::LocalVariableReadNode { name, depth } => {
                let loc = self.var(cx, n, *name, *depth)?;
                Ok(self.read(cx, loc))
            }
            Kind::ItLocalVariableReadNode => match cx.it {
                Some(var) => Ok(cx.b.use_var(var)),
                None => self.unsupported(n, "`it` outside of a block that has it"),
            },
            Kind::LocalVariableWriteNode { name, depth, value } => {
                let loc = self.var(cx, n, *name, *depth)?;
                let v = self.expr(cx, value)?;
                self.write(cx, loc, v);
                Ok(v)
            }
            Kind::LocalVariableOperatorWriteNode { value, name, binary_operator, depth } => {
                let loc = self.var(cx, n, *name, *depth)?;
                let lhs = self.read(cx, loc);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true, false, BlockArg::None);
                self.write(cx, loc, v);
                Ok(v)
            }
            Kind::LocalVariableAndWriteNode { value, name, depth } | Kind::LocalVariableOrWriteNode { value, name, depth } => {
                let loc = self.var(cx, n, *name, *depth)?;
                self.logical_assign(cx, loc, value, matches!(n.kind, Kind::LocalVariableAndWriteNode { .. }))
            }
            Kind::FlipFlopNode { left, right } => self.flip_flop(cx, n, left.as_deref(), right.as_deref()),
            Kind::AndNode { left, right } => self.and_or(cx, left, right, true),
            Kind::OrNode { left, right } => self.and_or(cx, left, right, false),
            Kind::IfNode { predicate, statements, subsequent } => self.if_(cx, predicate, statements.as_deref(), subsequent.as_deref(), true),
            Kind::UnlessNode { predicate, statements, else_clause } => self.if_(cx, predicate, statements.as_deref(), else_clause.as_deref(), false),
            Kind::WhileNode { predicate, statements } => self.while_(cx, n, predicate, statements.as_deref(), true),
            Kind::UntilNode { predicate, statements } => self.while_(cx, n, predicate, statements.as_deref(), false),
            Kind::BeginNode { statements, rescue_clause, else_clause, ensure_clause } => {
                self.begin(cx, statements.as_deref(), rescue_clause.as_deref(), else_clause.as_deref(), ensure_clause.as_deref())
            }
            Kind::RescueModifierNode { expression, rescue_expression } => {
                let tmp = cx.temp();
                let (handler, exc) = cx.b.new_handler_block();
                cx.handlers.push(handler);
                let v = self.expr(cx, expression)?;
                cx.handlers.pop();
                cx.b.def_var(tmp, v);
                let (hit, miss, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
                cx.b.jump(join);
                cx.b.seal(handler);
                cx.b.switch_to(handler);
                let class = cx.lit(V::class(ClassId::STANDARD_ERROR));
                let m = self.send_fc(cx, class, intern("==="), &[exc], true);
                cx.b.branch(m, hit, miss);
                cx.b.seal(hit);
                cx.b.seal(miss);
                cx.b.switch_to(miss);
                cx.reraise(exc);
                cx.b.switch_to(hit);
                let v = self.with_errinfo(cx, exc, |this, cx| this.expr(cx, rescue_expression))?;
                cx.push(Insn::CheckInts(false));
                cx.b.def_var(tmp, v);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                Ok(cx.b.use_var(tmp))
            }
            // `redo`: the body of the loop (without the condition), or of the block, again.
            Kind::RedoNode => {
                let nil = cx.nil();
                self.leave(cx, n, Exit::Redo, nil)
            }
            Kind::RetryNode => {
                let Some((body, ensures)) = cx.retry else {
                    return Err(CompileError { too_deep: false, syntax: true, line: self.pr.line_of(n.loc.start), msg: "Invalid retry without rescue".into() });
                };
                self.run_ensures(cx, ensures)?;
                cx.push(Insn::CheckInts(true));
                cx.b.jump(body);
                cx.dead_block();
                Ok(cx.nil())
            }
            Kind::ReturnNode { arguments } => {
                let v = self.jump_value(cx, arguments.as_deref())?;
                self.leave(cx, n, Exit::Return, v)
            }
            Kind::BreakNode { arguments } | Kind::NextNode { arguments } => {
                let v = self.jump_value(cx, arguments.as_deref())?;
                self.leave(cx, n, if matches!(n.kind, Kind::BreakNode { .. }) { Exit::Break } else { Exit::Next }, v)
            }
            // `for x in c; body; end`: `c.each { |x| body }` with `x` and the variables of `body`
            // those of this scope.  `for a, *b in c`: `c.each { |a, *b| }` (CRuby assigns
            // `a, *b = (v.size == 1 ? v[0] : v)` of `|*v|`, the same but for `for *b in c`).
            Kind::ForNode { index, collection, statements } => {
                let target = |kind: ParamKind, t: &'a Node| Param { kind, pattern: Some(t), ..Param::positional(None, None) };
                let params = match &index.kind {
                    Kind::MultiTargetNode { lefts, rest, rights } => {
                        let mut ps: Vec<Param<'a>> = lefts.iter().map(|t| target(ParamKind::Positional, t)).collect();
                        match rest.as_deref() {
                            Some(Node { kind: Kind::SplatNode { expression: Some(t) }, .. }) => ps.push(target(ParamKind::Rest, t)),
                            Some(_) => ps.push(Param::rest(None)),
                            None => {}
                        }
                        ps.extend(rights.iter().map(|t| target(ParamKind::Post, t)));
                        ps
                    }
                    _ => vec![target(ParamKind::Positional, index)],
                };
                let c = self.expr(cx, collection)?;
                let id = self.new_func();
                let f = self.function(id, &cx.name, Scope::Block, cx.block_level + 1, cx.definee, &params, &[], statements.as_deref(), true)?;
                self.put_func(id, f);
                let env = cx.env;
                Ok(self.send(cx, c, intern("each"), &[], false, false, BlockArg::Literal(id, env)))
            }
            Kind::YieldNode { arguments } => {
                // CRuby's check_yield_place (prism tells it, but not of an eval's code).
                if cx.definee != Definee::Unknown || self.method_params.is_empty() && self.eval_zsuper.is_none() {
                    return Err(CompileError { too_deep: false, syntax: true, line: self.pr.line_of(n.loc.start), msg: "Invalid yield".into() });
                }
                let (args, splat, kw) = self.call_args(cx, arguments.as_deref(), false, None)?;
                let args = cx.b.list(&args);
                Ok(cx.ins(|d| Insn::InvokeBlock(d, args, kw.any(), splat.any())))
            }
            Kind::DefNode { name, receiver, parameters, body, locals, deferred } => {
                let params = match parameters.as_deref() {
                    Some(p) => self.params(p)?,
                    None => Vec::new(),
                };
                let obj = match receiver.as_deref() {
                    Some(r) => Some(self.expr(cx, r)?),
                    None => None,
                };
                let id = self.new_func();
                if let Some(d) = deferred {
                    if d.regexps {
                        self.check_deferred(d.at)?;
                    }
                    self.deferring = true;
                    self.deferred.insert(id.0, DeferredDef { at: d.at, refined: self.refined });
                }
                let f = self.function(id, self.name(*name), Scope::Method, 0, Definee::Unknown, &params, locals, body.as_deref(), false)?;
                self.put_func(id, f);
                self.sigs.insert(id.0, (self.signature(&params), self.pr.line_of(n.loc.start)));
                let mid = intern(self.name(*name));
                cx.push(match obj {
                    Some(obj) => Insn::DefineSingletonMethod { obj, mid, func: id },
                    None => Insn::DefineMethod { mid, func: id },
                });
                Ok(cx.lit(V::symbol(mid)))
            }
            Kind::CallNode { receiver, .. } => {
                let recv = match receiver {
                    Some(r) => self.expr(cx, r)?,
                    None => cx.self_v,
                };
                if n.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 {
                    return self.safe_navigation(cx, recv, |this, cx| this.call(cx, n, recv));
                }
                self.call(cx, n, recv)
            }
            k => self.unsupported(n, pa::kind_name(k)),
        }
    }

    /// The call `n` (a `CallNode`) on `recv`, which is already evaluated.
    fn call(&mut self, cx: &mut Cx<'a>, n: &'a Node, recv: Value) -> Result<Value> {
        let Kind::CallNode { receiver, name, arguments, block, .. } = &n.kind else { unreachable!() };
        let (args, splat, kw) = self.call_args(cx, arguments.as_deref(), true, block.as_deref())?;
        let block = match block.as_deref() {
            // The block of `refine` sees the refinements of its module.
            Some(b) if self.name(*name) == "refine" && one_arg_of_self(receiver, arguments) => {
                let refined = std::mem::replace(&mut self.refined, true);
                let b = self.block_arg(cx, b);
                self.refined = refined;
                b?
            }
            Some(b) => self.block_arg(cx, b)?,
            // `g(...)` passes the method's block on.
            None if forwards(arguments.as_deref()) => {
                let b = cx.ins(Insn::BlockProc);
                // `def m(a, ...)`: a block argument in CRuby too.
                let alone = self.method_params.last().is_some_and(|p| matches!(p[..], [Param { kind: ParamKind::Rest, .. }, _]));
                if alone { BlockArg::Forward(b) } else { BlockArg::Pass(b) }
            }
            None => BlockArg::None,
        };
        let name = self.name(*name);
        let fc = fcall(n, receiver.as_deref());
        if splat.any() || kw.any() {
            let r = self.send_full(cx, recv, intern(name), &args, false, false, block, splat, kw, fc);
            if splat.any() && n.flags & pa::CALL_NODE_FLAGS_ATTRIBUTE_WRITE != 0 {
                assert!(splat == Splat::Whole, "the value of an assignment is after the splat");
                // `a[*i] = v`: the last element of the arguments.
                let post = cx.ins(|d| Insn::ArrayPost(d, args[0], 0, 1));
                return Ok(cx.ins(|d| Insn::ArrayElement(d, post, 0)));
            }
            return Ok(r);
        }
        if self.opt && block == BlockArg::None && args.is_empty() {
            if receiver.is_some() && name == "!" {
                let cache = self.new_cache();
                return Ok(cx.ins(|dst| Insn::Not { dst, recv, cache, fcall: fc }));
            }
            if receiver.is_none() && name == "block_given?" {
                let cache = self.new_cache();
                return Ok(cx.ins(|dst| Insn::BlockGiven { dst, recv, cache }));
            }
            // Not `self.size`: it may call a private `size`.
            if receiver.is_some() && !fc && (name == "size" || name == "length") {
                let cache = self.new_cache();
                return Ok(cx.ins(|dst| Insn::Size { dst, recv, cache, length: name == "length" }));
            }
        }
        if block == BlockArg::None && n.flags & pa::CALL_NODE_FLAGS_ATTRIBUTE_WRITE != 0 && name == "[]=" && args.len() == 2 {
            self.aset(cx, recv, &args, fc);
            return Ok(args[1]);
        }
        let vcall = n.flags & pa::CALL_NODE_FLAGS_VARIABLE_CALL != 0;
        let r = self.send_full(cx, recv, intern(name), &args, receiver.is_some(), vcall, block, Splat::No, Keywords::None, fc);
        // `a.x = v` and `a[i] = v` are `v`, whatever the setter returns.
        Ok(if n.flags & pa::CALL_NODE_FLAGS_ATTRIBUTE_WRITE != 0 { *args.last().unwrap_or(&r) } else { r })
    }

    /// A new String of the parts of an interpolation (`"a#{x}"`, `:"a#{x}"`).
    fn interpolation(&mut self, cx: &mut Cx<'a>, parts: &'a [Node]) -> Result<Value> {
        let (mut vals, mut lits, mut enc) = (Vec::with_capacity(parts.len()), vec![Vec::new()], None);
        self.interpolation_parts(cx, parts, &mut vals, &mut lits, &mut enc, true)?;
        Ok(self.concat_strings(cx, &vals, &lits, enc.unwrap_or(self.enc)))
    }

    /// `ConcatStrings` of `vals` between the literal parts `lits` (one more than `vals`) of the
    /// encoding `enc`.
    fn concat_strings(&mut self, cx: &mut Cx<'a>, vals: &[Value], lits: &[Vec<u8>], enc: Enc) -> Value {
        // (what is known of all the parts; a broken one is unknown)
        let cr = lits.iter().fold(crate::enc::CR_ASCII, |cr, l| cr & enc.scan(l));
        let cr = if cr & crate::enc::CR_VALID != 0 { cr } else { crate::enc::CR_UNKNOWN };
        let t = self.literal(&crate::insn::concat_template(lits), Tag::new(enc, cr));
        let list = cx.b.list(vals);
        cx.ins(|d| Insn::ConcatStrings(d, list, t))
    }

    /// The Strings of `parts`, in order, and the literal text before, between and after them
    /// (`lits`, each literal part appended to the last).  `"a#{x}" "b#{y}"` (literals next to
    /// each other) is one interpolation.  `outer`: not one in another.
    #[allow(clippy::too_many_arguments)]
    fn interpolation_parts(&mut self, cx: &mut Cx<'a>, parts: &'a [Node], vals: &mut Vec<Value>, lits: &mut Vec<Vec<u8>>, enc: &mut Option<Enc>, outer: bool) -> Result<()> {
        for (i, p) in parts.iter().enumerate() {
            // `#{"a"}`, and `#{"a#{x}"}` at the end, are parts of this one, as in CRuby (its two
            // concatstrings in a row become one): which ones are shows in the encoding.
            let part = p;
            let mut lone = false;
            let p = match &p.kind {
                Kind::EmbeddedStatementsNode { statements: Some(b) } => match &b.kind {
                    Kind::StatementsNode { body } if body.len() == 1 => match &body[0].kind {
                        Kind::StringNode { .. } => &body[0],
                        Kind::InterpolatedStringNode { .. } if outer && i + 1 == parts.len() => &body[0],
                        _ => p,
                    },
                    _ => p,
                },
                Kind::InterpolatedStringNode { parts } => {
                    lone = parts.len() == 1;
                    p
                }
                _ => p,
            };
            let v = match &p.kind {
                Kind::InterpolatedStringNode { parts } => {
                    // Its text at the start is apart from the one before it: an empty one makes a US-ASCII
                    // String before it one of this encoding, and one that is not ASCII comes after that.
                    let other = |p: &Node| text_of(p).is_some_and(|t| !t.is_ascii());
                    let apart = if lits.last().is_some_and(Vec::is_empty) { text_of(&parts[0]).is_none() } else { !std::ptr::eq(p, part) && parts.iter().take_while(|p| text_of(p).is_some()).any(other) };
                    if !lone && !vals.is_empty() && apart {
                        vals.push(self.string_lit(cx, b"", self.enc, true));
                        lits.push(Vec::new());
                    }
                    self.interpolation_parts(cx, parts, vals, lits, enc, false)?;
                    continue;
                }
                Kind::StringNode { unescaped } => {
                    // (`#{""}` is a text too: it makes a US-ASCII String before it one of this encoding)
                    if unescaped.is_empty() && !std::ptr::eq(p, part) && !vals.is_empty() && lits.last().is_some_and(Vec::is_empty) {
                        vals.push(self.string_lit(cx, b"", self.enc, true));
                        lits.push(Vec::new());
                        continue;
                    }
                    // The encoding of the literal parts is one: the first's that is not ASCII.
                    let e = self.lit_enc(p.flags);
                    if !unescaped.is_ascii() && enc.is_some_and(|x| x != e) {
                        vals.push(self.string_lit(cx, unescaped, e, true));
                        lits.push(Vec::new());
                        continue;
                    }
                    if !unescaped.is_ascii() {
                        *enc = Some(e);
                    }
                    lits.last_mut().expect("a literal part").extend_from_slice(unescaped);
                    continue;
                }
                Kind::EmbeddedStatementsNode { statements } => self.opt(cx, statements.as_deref())?,
                Kind::EmbeddedVariableNode { variable } => self.expr(cx, variable)?,
                k => return self.unsupported(p, pa::kind_name(k)),
            };
            vals.push(cx.ins(|d| Insn::ToS(d, v)));
            lits.push(Vec::new());
        }
        Ok(())
    }

    /// `defined?(n)`: a String naming what `n` is, or nil.  Nothing in `n` is evaluated but the
    /// receivers of calls and the scopes of `A::B` (after they are found defined themselves); an
    /// exception there makes it nil.
    fn defined(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<Value> {
        let tmp = cx.temp();
        let fail = cx.b.new_block();
        let (handler, exc) = cx.b.new_handler_block();
        cx.handlers.push(handler);
        let what = self.defined_check(cx, n, fail);
        cx.handlers.pop();
        let what = what?;
        let s = self.string_lit(cx, what.as_bytes(), Enc::US_ASCII, true);
        cx.b.def_var(tmp, s);
        let join = cx.b.new_block();
        cx.b.jump(join);
        // A `break` or `return` that leaves through here is not an exception: it goes on.
        cx.b.seal(handler);
        cx.b.switch_to(handler);
        let class = cx.lit(V::class(ClassId::EXCEPTION));
        let m = self.send_fc(cx, class, intern("==="), &[exc], true);
        let jump = cx.b.new_block();
        cx.b.branch(m, fail, jump);
        cx.b.seal(jump);
        cx.b.switch_to(jump);
        cx.reraise(exc);
        cx.b.seal(fail);
        cx.b.switch_to(fail);
        let nil = cx.nil();
        cx.b.def_var(tmp, nil);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// Goes on if `cond`, else to `fail`.
    fn defined_test(&mut self, cx: &mut Cx<'a>, cond: Value, fail: Block) {
        let ok = cx.b.new_block();
        cx.b.branch(cond, ok, fail);
        cx.b.seal(ok);
        cx.b.switch_to(ok);
    }

    fn defined_insn(&mut self, cx: &mut Cx<'a>, what: DefinedType, name: Sym, recv: Value, fail: Block) {
        let d = cx.ins(|dst| Insn::Defined { dst, what, name, recv });
        self.defined_test(cx, d, fail);
    }

    /// The checks of `defined?(n)`, which go to `fail` if it is not defined; what it is (as in
    /// CRuby's prism_compile.c).
    fn defined_check(&mut self, cx: &mut Cx<'a>, n: &'a Node, fail: Block) -> Result<&'static str> {
        let sym = |this: &Self, c: Cst| intern(this.name(c));
        Ok(match &n.kind {
            Kind::NilNode => "nil",
            Kind::SelfNode => "self",
            Kind::TrueNode => "true",
            Kind::FalseNode => "false",
            Kind::LocalVariableReadNode { .. } | Kind::ItLocalVariableReadNode => "local-variable",
            Kind::InstanceVariableReadNode { name } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Ivar, sym(self, *name), self_v, fail);
                "instance-variable"
            }
            Kind::GlobalVariableReadNode { name } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Gvar, sym(self, *name), self_v, fail);
                "global-variable"
            }
            Kind::ConstantReadNode { name } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Const, sym(self, *name), self_v, fail);
                "constant"
            }
            Kind::ConstantPathNode { parent, name: Some(name) } => {
                let scope = match parent.as_deref() {
                    Some(p) => {
                        self.defined_check(cx, p, fail)?;
                        self.expr(cx, p)?
                    }
                    None => cx.lit(V::class(ClassId::OBJECT)),
                };
                self.defined_insn(cx, DefinedType::ConstFrom, sym(self, *name), scope, fail);
                "constant"
            }
            Kind::YieldNode { .. } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Yield, Sym(0), self_v, fail);
                "yield"
            }
            Kind::SuperNode { block, .. } if block_literal(block) => "expression",
            Kind::ForwardingSuperNode { block: Some(_) } => "expression",
            Kind::SuperNode { .. } | Kind::ForwardingSuperNode { .. } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Super, Sym(0), self_v, fail);
                "super"
            }
            Kind::LocalVariableWriteNode { .. }
            | Kind::LocalVariableOperatorWriteNode { .. }
            | Kind::LocalVariableAndWriteNode { .. }
            | Kind::LocalVariableOrWriteNode { .. }
            | Kind::InstanceVariableWriteNode { .. }
            | Kind::InstanceVariableOperatorWriteNode { .. }
            | Kind::InstanceVariableAndWriteNode { .. }
            | Kind::InstanceVariableOrWriteNode { .. }
            | Kind::GlobalVariableWriteNode { .. }
            | Kind::GlobalVariableOperatorWriteNode { .. }
            | Kind::GlobalVariableAndWriteNode { .. }
            | Kind::GlobalVariableOrWriteNode { .. }
            | Kind::ClassVariableWriteNode { .. }
            | Kind::ClassVariableOperatorWriteNode { .. }
            | Kind::ClassVariableAndWriteNode { .. }
            | Kind::ClassVariableOrWriteNode { .. }
            | Kind::ConstantWriteNode { .. }
            | Kind::ConstantOperatorWriteNode { .. }
            | Kind::ConstantAndWriteNode { .. }
            | Kind::ConstantOrWriteNode { .. }
            | Kind::ConstantPathWriteNode { .. }
            | Kind::ConstantPathOperatorWriteNode { .. }
            | Kind::ConstantPathAndWriteNode { .. }
            | Kind::ConstantPathOrWriteNode { .. }
            | Kind::CallOperatorWriteNode { .. }
            | Kind::CallAndWriteNode { .. }
            | Kind::CallOrWriteNode { .. }
            | Kind::IndexOperatorWriteNode { .. }
            | Kind::IndexAndWriteNode { .. }
            | Kind::IndexOrWriteNode { .. }
            | Kind::MultiWriteNode { .. } => "assignment",
            Kind::BeginNode { statements, rescue_clause: None, else_clause: None, ensure_clause: None } => match statements.as_deref() {
                None => "nil",
                Some(Node { kind: Kind::StatementsNode { body }, .. }) if body.len() == 1 => return self.defined_check(cx, &body[0], fail),
                Some(_) => "expression",
            },
            Kind::ParenthesesNode { body } => match body.as_deref() {
                None => "nil",
                Some(Node { kind: Kind::StatementsNode { body }, .. }) if n.flags & pa::PARENTHESES_NODE_FLAGS_MULTIPLE_STATEMENTS == 0 => return self.defined_check(cx, &body[0], fail),
                Some(_) => "expression",
            },
            Kind::ArrayNode { elements } | Kind::HashNode { elements } | Kind::KeywordHashNode { elements } => {
                for e in elements {
                    self.defined_check(cx, e, fail)?;
                }
                "expression"
            }
            Kind::AssocNode { key, value } => {
                self.defined_check(cx, key, fail)?;
                self.defined_check(cx, value, fail)?
            }
            Kind::AssocSplatNode { value: Some(v) } | Kind::SplatNode { expression: Some(v) } => {
                self.defined_check(cx, v, fail)?;
                "expression"
            }
            Kind::ImplicitNode { value } => return self.defined_check(cx, value, fail),
            Kind::CallNode { block, .. } if block_literal(block) => "expression",
            Kind::CallNode { .. } => {
                self.defined_call(cx, n, fail)?;
                "method"
            }
            Kind::ClassVariableReadNode { name } => {
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Cvar, sym(self, *name), self_v, fail);
                "class variable"
            }
            Kind::BackReferenceReadNode { .. } | Kind::NumberedReferenceReadNode { .. } => {
                let name = match &n.kind {
                    Kind::BackReferenceReadNode { name } => intern(self.name(*name)),
                    Kind::NumberedReferenceReadNode { number } => intern(&format!("${number}")),
                    _ => unreachable!(),
                };
                let self_v = cx.self_v;
                self.defined_insn(cx, DefinedType::Gvar, name, self_v, fail);
                "global-variable"
            }
            _ => "expression",
        })
    }

    /// `defined?` of the call `n` (without a block literal): the arguments are checked, the
    /// receiver is checked and evaluated, and the method looked up on it.  The receiver.
    fn defined_call(&mut self, cx: &mut Cx<'a>, n: &'a Node, fail: Block) -> Result<Value> {
        let Kind::CallNode { receiver, name, arguments, .. } = &n.kind else { unreachable!() };
        if let Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) = arguments.as_deref() {
            for a in arguments {
                self.defined_check(cx, a, fail)?;
            }
        }
        let name = intern(self.name(*name));
        let Some(r) = receiver.as_deref() else {
            let self_v = cx.self_v;
            self.defined_insn(cx, DefinedType::Func, name, self_v, fail);
            return Ok(self_v);
        };
        let recv = match &r.kind {
            // `a.b.c`: `a.b` is checked, then called.
            Kind::CallNode { block, .. } if !block_literal(block) => {
                let rr = self.defined_call(cx, r, fail)?;
                if r.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 { self.safe_navigation(cx, rr, |this, cx| this.call(cx, r, rr))? } else { self.call(cx, r, rr)? }
            }
            _ => {
                self.defined_check(cx, r, fail)?;
                self.expr(cx, r)?
            }
        };
        self.defined_insn(cx, DefinedType::Method, name, recv, fail);
        Ok(recv)
    }

    /// `recv&.…`: nil if `recv` is nil, else `rest` (compiled where `recv` is not nil).
    fn safe_navigation(&mut self, cx: &mut Cx<'a>, recv: Value, rest: impl FnOnce(&mut Self, &mut Cx<'a>) -> Result<Value>) -> Result<Value> {
        let tmp = cx.temp();
        cx.b.def_var(tmp, recv);
        let (call, join) = (cx.b.new_block(), cx.b.new_block());
        cx.b.branch_nil(recv, join, call);
        cx.b.seal(call);
        cx.b.switch_to(call);
        let v = rest(self, cx)?;
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// `recv.mid(args) { block }`; `binop`: an operator with its own instruction may use it.
    #[allow(clippy::too_many_arguments)]
    fn send(&mut self, cx: &mut Cx, recv: Value, mid: Sym, args: &[Value], binop: bool, vcall: bool, block: BlockArg) -> Value {
        self.send_full(cx, recv, mid, args, binop, vcall, block, Splat::No, Keywords::None, false)
    }

    /// A send without a block; `fcall`: as `Insn::Send`'s.
    fn send_fc(&mut self, cx: &mut Cx, recv: Value, mid: Sym, args: &[Value], fcall: bool) -> Value { self.send_full(cx, recv, mid, args, false, false, BlockArg::None, Splat::No, Keywords::None, fcall) }

    /// An Integer literal: a `lit` if it is a Fixnum, else `__bignum(neg, words...)` (docs/bignum.md).
    fn int_lit(&mut self, cx: &mut Cx, value: &crate::prism::PInt) -> Value {
        if let Some(v) = pint_fixnum(value) {
            return cx.lit(v);
        }
        let mut args = vec![cx.lit(V::bool(value.neg))];
        args.extend(value.words.iter().map(|&w| cx.lit(V::fixnum(w as i64).unwrap())));
        let s = cx.self_v;
        self.send_fc(cx, s, intern("__bignum"), &args, true)
    }

    /// `send`; `splat`, `kw`, `fcall`: as `Insn::Send`'s.
    #[allow(clippy::too_many_arguments)]
    fn send_full(&mut self, cx: &mut Cx, recv: Value, mid: Sym, args: &[Value], binop: bool, vcall: bool, block: BlockArg, splat: Splat, kw: Keywords, fcall: bool) -> Value {
        if binop && block == BlockArg::None && !splat.any() && !kw.any() && args.len() == 1 && let Some(op) = BinaryOp::from_sym(mid) {
            return self.binop(cx, op, recv, args[0], fcall);
        }
        let args = cx.b.list(args);
        let cache = self.new_cache();
        let fcall = fcall || vcall;
        cx.ins(|dst| Insn::Send { dst, recv, mid, args, cache, vcall, fcall, block, splat, kw, refined: false })
    }

    /// `recv <op> arg`.
    fn binop(&mut self, cx: &mut Cx, op: BinaryOp, recv: Value, arg: Value, fcall: bool) -> Value {
        if !self.opt {
            return self.send_full(cx, recv, op.sym(), &[arg], false, false, BlockArg::None, Splat::No, Keywords::None, fcall);
        }
        let cache = self.new_cache();
        cx.ins(|dst| Insn::Binary { op, dst, recv, arg, cache, fcall })
    }

    /// `recv[args] = v` (`v` the last of `args`), its value unused: `opt_aset` for one index.
    fn aset(&mut self, cx: &mut Cx, recv: Value, args: &[Value], fcall: bool) {
        if !self.opt || args.len() != 2 {
            self.send_fc(cx, recv, intern("[]="), args, fcall);
            return;
        }
        let cache = self.new_cache();
        cx.push(Insn::Aset { recv, idx: args[0], val: args[1], cache, fcall });
    }

    /// `recv[args]`: `opt_aref` for one index.
    fn aref(&mut self, cx: &mut Cx, recv: Value, args: &[Value], fcall: bool) -> Value { self.send_full(cx, recv, BinaryOp::Aref.sym(), args, true, false, BlockArg::None, Splat::No, Keywords::None, fcall) }

    /// The index of a new send site (and its inline cache).
    fn new_cache(&mut self) -> u32 {
        self.ncaches += 1;
        self.ncaches - 1
    }

    fn and_or(&mut self, cx: &mut Cx<'a>, left: &'a Node, right: &'a Node, and: bool) -> Result<Value> {
        let tmp = cx.temp();
        let l = self.expr(cx, left)?;
        cx.b.def_var(tmp, l);
        let (rhs, join) = (cx.b.new_block(), cx.b.new_block());
        if and { cx.b.branch(l, rhs, join) } else { cx.b.branch(l, join, rhs) }
        cx.b.seal(rhs);
        cx.b.switch_to(rhs);
        let r = self.expr(cx, right)?;
        cx.b.def_var(tmp, r);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// The condition `a` or `b` of a flip-flop: an Integer literal is compared with `$.`.
    fn flip_flop_cond(&mut self, cx: &mut Cx<'a>, c: Option<&'a Node>) -> Result<Value> {
        match c {
            Some(c @ Node { kind: Kind::IntegerNode { .. }, .. }) => {
                let n = self.expr(cx, c)?;
                let line = cx.ins(|d| Insn::GetGlobal(d, intern("$.")));
                Ok(self.send(cx, line, intern("=="), &[n], false, false, BlockArg::None))
            }
            c => self.opt(cx, c),
        }
    }

    /// `a..b` / `a...b` as a condition: true from when `a` is true until `b` is (the state is a
    /// hidden local of the method, so it lives across the calls of a block).
    fn flip_flop(&mut self, cx: &mut Cx<'a>, n: &'a Node, left: Option<&'a Node>, right: Option<&'a Node>) -> Result<Value> {
        let name = flip_flop_name(n.id);
        let loc = if cx.vars.contains_key(&name) || self.envs.last().unwrap().contains_key(&name) {
            self.local(cx, name)
        } else {
            match self.envs.iter().rposition(|e| e.contains_key(&name)) {
                Some(scope) => self.var_in(cx, scope, name),
                None => return self.unsupported(n, "a flip-flop outside of the body of a method"),
            }
        };
        let exclusive = n.flags & pa::RANGE_FLAGS_EXCLUDE_END != 0;
        let (t, f) = (cx.lit(V::TRUE), cx.lit(V::FALSE));
        let res = cx.temp();
        let (off, on, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        let state = self.read(cx, loc);
        cx.b.branch(state, on, off);
        cx.b.seal(on);
        cx.b.seal(off);
        // Off: starts when `a` is true; `a..b` looks at `b` at once, `a...b` at the next time.
        cx.b.switch_to(off);
        let a = self.flip_flop_cond(cx, left)?;
        let (start, no) = (cx.b.new_block(), cx.b.new_block());
        cx.b.branch(a, start, no);
        cx.b.seal(start);
        cx.b.seal(no);
        cx.b.switch_to(no);
        cx.b.def_var(res, f);
        cx.b.jump(join);
        cx.b.switch_to(start);
        cx.b.def_var(res, t);
        if exclusive {
            self.write(cx, loc, t);
            cx.b.jump(join);
        } else {
            // (written first: `b` may leave with a jump or an exception)
            self.write(cx, loc, t);
            let b = self.flip_flop_cond(cx, right)?;
            let stop = cx.b.new_block();
            cx.b.branch(b, stop, join);
            cx.b.seal(stop);
            cx.b.switch_to(stop);
            self.write(cx, loc, f);
            cx.b.jump(join);
        }
        // On: true, and ends when `b` is true.
        cx.b.switch_to(on);
        cx.b.def_var(res, t);
        let b = self.flip_flop_cond(cx, right)?;
        let (keep, end) = (cx.b.new_block(), cx.b.new_block());
        cx.b.branch(b, end, keep);
        cx.b.seal(keep);
        cx.b.seal(end);
        cx.b.switch_to(end);
        self.write(cx, loc, f);
        cx.b.jump(join);
        cx.b.switch_to(keep);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(res))
    }

    /// Branches to `t` if `pred` is true, else to `f`.  `a && b`, `a || b` and `(x)` branch on
    /// their parts: the value of the whole is not made (render_pixel's `if @sp_active && (sprite =
    /// @sp_map[@hclk])` lost a `move` and a second `branch` on the false path).  The blocks
    /// `t` and `f` are left for the caller to seal.
    fn cond(&mut self, cx: &mut Cx<'a>, pred: &'a Node, t: Block, f: Block) -> Result<()> {
        match &pred.kind {
            Kind::AndNode { left, right } | Kind::OrNode { left, right } => {
                let rhs = cx.b.new_block();
                if matches!(pred.kind, Kind::AndNode { .. }) { self.cond(cx, left, rhs, f)? } else { self.cond(cx, left, t, rhs)? }
                cx.b.seal(rhs);
                cx.b.switch_to(rhs);
                self.cond(cx, right, t, f)
            }
            Kind::ParenthesesNode { body: Some(body) } if let Kind::StatementsNode { body } = &body.kind && let [x] = &body[..] => self.cond(cx, x, t, f),
            _ => {
                let c = self.expr(cx, pred)?;
                cx.b.branch(c, t, f);
                Ok(())
            }
        }
    }

    /// `if` (`positive`) or `unless`.
    fn if_(&mut self, cx: &mut Cx<'a>, pred: &'a Node, then: Option<&'a Node>, els: Option<&'a Node>, positive: bool) -> Result<Value> {
        let tmp = cx.temp();
        let (then_b, else_b, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        if positive { self.cond(cx, pred, then_b, else_b)? } else { self.cond(cx, pred, else_b, then_b)? }
        cx.b.seal(then_b);
        cx.b.seal(else_b);
        // The branch that a literal condition never takes is not compiled, as in CRuby
        // (`yield if false` is no error outside of a method).
        let known = literal_truth(pred).map(|t| t == positive);
        for (blk, body, side) in [(then_b, then, true), (else_b, els, false)] {
            cx.b.switch_to(blk);
            let v = if known == Some(!side) { cx.nil() } else { self.opt(cx, body)? };
            cx.b.def_var(tmp, v);
            cx.b.jump(join);
        }
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    fn super_(&mut self, cx: &mut Cx<'a>, args: &[Value], block: Option<&'a Node>, splat: Splat, kw: Keywords) -> Result<Value> {
        let block = match block {
            Some(b) => self.block_arg(cx, b)?,
            None => BlockArg::None,
        };
        let args = cx.b.list(args);
        let cache = self.new_cache();
        Ok(cx.ins(|dst| Insn::Super { dst, args, cache, block, splat, kw }))
    }

    /// `when *list` / `rescue *list`: `target` matches an element of `list` (`splat`, a SplatNode).
    fn check_match(&mut self, cx: &mut Cx<'a>, splat: &'a Node, target: Value, kind: CheckMatchType) -> Result<Value> {
        let Kind::SplatNode { expression: Some(x) } = &splat.kind else { return self.unsupported(splat, "an anonymous *") };
        let v = self.expr(cx, x)?;
        let pattern = cx.ins(|d| Insn::SplatArray(d, v, false));
        Ok(cx.ins(|dst| Insn::CheckMatch { dst, target, pattern, kind }))
    }

    /// `case subject; when a, b then ...; else ...; end` (without a subject: the first true `when`).
    fn case(&mut self, cx: &mut Cx<'a>, subject: Option<&'a Node>, whens: &'a [Node], els: Option<&'a Node>) -> Result<Value> {
        let tmp = cx.temp();
        let subject = match subject {
            Some(s) => Some(self.expr(cx, s)?),
            None => None,
        };
        let join = cx.b.new_block();
        for w in whens {
            let Kind::WhenNode { conditions, statements } = &w.kind else { return self.unsupported(w, pa::kind_name(&w.kind)) };
            let body = cx.b.new_block();
            for c in conditions {
                let test = match (&c.kind, subject) {
                    (Kind::SplatNode { .. }, _) => {
                        let (kind, target) = match subject {
                            Some(s) => (CheckMatchType::Case, s),
                            None => (CheckMatchType::When, cx.nil()),
                        };
                        self.check_match(cx, c, target, kind)?
                    }
                    (_, Some(s)) => {
                        // (a String literal is a frozen one, as in CRuby)
                        let v = match &c.kind {
                            Kind::StringNode { unescaped } => self.string_lit(cx, unescaped, self.lit_enc(c.flags), true),
                            _ => self.expr(cx, c)?,
                        };
                        // (as a function call: a private one too)
                        self.binop(cx, BinaryOp::Eqq, v, s, true)
                    }
                    (_, None) => self.expr(cx, c)?,
                };
                let next = cx.b.new_block();
                cx.b.branch(test, body, next);
                cx.b.seal(next);
                cx.b.switch_to(next);
            }
            let no_match = cx.b.current();
            cx.b.seal(body);
            cx.b.switch_to(body);
            let v = self.opt(cx, statements.as_deref())?;
            cx.b.def_var(tmp, v);
            cx.b.jump(join);
            cx.b.switch_to(no_match);
        }
        let v = self.opt(cx, els)?;
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// `case subject; in pattern then ...; else ...; end`.  Without `else`, no match is a
    /// NoMatchingPatternError; with one clause and no `else` it tells why, as `=>` does.
    fn case_match(&mut self, cx: &mut Cx<'a>, n: &'a Node, subject: &'a Node, clauses: &'a [Node], els: Option<&'a Node>) -> Result<Value> {
        let tmp = cx.temp();
        let err = if els.is_none() && clauses.len() == 1 { Some(self.pattern_error(cx)) } else { None };
        let cache = self.deconstruct_cache(cx);
        let v = self.expr(cx, subject)?;
        let join = cx.b.new_block();
        for c in clauses {
            let Kind::InNode { pattern, statements } = &c.kind else { return self.unsupported(c, pa::kind_name(&c.kind)) };
            let fail = cx.b.new_block();
            self.pattern(cx, pattern, v, fail, err, Some(cache))?;
            let body = self.opt(cx, statements.as_deref())?;
            cx.b.def_var(tmp, body);
            cx.b.jump(join);
            cx.b.seal(fail);
            cx.b.switch_to(fail);
        }
        match els {
            Some(e) => {
                let v = self.expr(cx, e)?;
                cx.b.def_var(tmp, v);
                cx.b.jump(join);
            }
            None => self.no_match(cx, n, v, err),
        }
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// The variables of a pattern that tells why it did not match (CRuby keeps them on the stack).
    fn pattern_error(&mut self, cx: &mut Cx<'a>) -> PatternError {
        let e = PatternError { msg: cx.temp(), key_error: cx.temp(), matchee: cx.temp(), key: cx.temp() };
        let (nil, f) = (cx.nil(), cx.lit(V::FALSE));
        for (var, v) in [(e.msg, nil), (e.key_error, f), (e.matchee, nil), (e.key, nil)] {
            cx.b.def_var(var, v);
        }
        e
    }

    /// The variable of the deconstructed subject, nil until it is deconstructed.
    fn deconstruct_cache(&mut self, cx: &mut Cx<'a>) -> Var {
        let cache = cx.temp();
        let nil = cx.nil();
        cx.b.def_var(cache, nil);
        cache
    }

    /// Raises for a subject `v` that no pattern of `n` matched (on the line of `n`).
    fn no_match(&mut self, cx: &mut Cx<'a>, n: &Node, v: Value, err: Option<PatternError>) {
        let outer = cx.b.set_line(self.pr.line_of(n.loc.start));
        match err {
            None => self.raise_new(cx, ClassId::NO_MATCHING_PATTERN_ERROR, &[v]),
            Some(e) => {
                // "%p: %s" of the subject and the reason.
                let why = cx.b.use_var(e.msg);
                let why = cx.ins(|d| Insn::ToS(d, why));
                let msg = self.message(cx, &[Part::Inspect(v), Part::Text(": ".into())]);
                let msg = self.concat_strings(cx, &[msg, why], &[Vec::new(), Vec::new(), Vec::new()], Enc::UTF8);
                let key_error = cx.b.use_var(e.key_error);
                let (key_b, plain) = (cx.b.new_block(), cx.b.new_block());
                cx.b.branch(key_error, key_b, plain);
                cx.b.seal(key_b);
                cx.b.seal(plain);
                cx.b.switch_to(plain);
                self.raise_new(cx, ClassId::NO_MATCHING_PATTERN_ERROR, &[msg]);
                cx.b.switch_to(key_b);
                let (matchee, key) = (cx.b.use_var(e.matchee), cx.b.use_var(e.key));
                let (k0, k1) = (cx.lit(V::symbol(intern("matchee"))), cx.lit(V::symbol(intern("key"))));
                let pairs = cx.b.list(&[k0, matchee, k1, key]);
                let kw = cx.ins(|d| Insn::NewHash(d, pairs));
                let class = cx.lit(V::class(ClassId::NO_MATCHING_PATTERN_KEY_ERROR));
                let exc = self.send_full(cx, class, intern("new"), &[msg, kw], false, false, BlockArg::None, Splat::No, Keywords::Hash, false);
                cx.reraise(exc);
            }
        }
        cx.b.set_line(outer);
    }

    /// Raises `class.new(*args)`.
    fn raise_new(&mut self, cx: &mut Cx<'a>, class: ClassId, args: &[Value]) {
        let c = cx.lit(V::class(class));
        let exc = self.send(cx, c, intern("new"), args, false, false, BlockArg::None);
        cx.reraise(exc);
    }

    /// A new String of the parts.
    fn message(&mut self, cx: &mut Cx<'a>, parts: &[Part]) -> Value {
        let (mut vals, mut lits) = (Vec::new(), vec![Vec::new()]);
        for p in parts {
            match p {
                Part::Text(t) => lits.last_mut().expect("a literal part").extend_from_slice(t.as_bytes()),
                Part::Inspect(v) => {
                    let nil = cx.nil();
                    vals.push(self.send_fc(cx, nil, intern("__inspected"), &[*v], true));
                    lits.push(Vec::new());
                }
            }
        }
        self.concat_strings(cx, &vals, &lits, Enc::UTF8)
    }

    /// Goes on if `cond` (is false, `!positive`), else to `fail`; on the way there a pattern
    /// that tells why it did not match keeps `msg` as the reason.
    #[allow(clippy::too_many_arguments)]
    fn pattern_test(&mut self, cx: &mut Cx<'a>, cond: Value, positive: bool, fail: Block, err: Option<PatternError>, msg: &[Part]) {
        let ok = cx.b.new_block();
        let no = match err {
            Some(_) => cx.b.new_block(),
            None => fail,
        };
        if positive { cx.b.branch(cond, ok, no) } else { cx.b.branch(cond, no, ok) }
        if let Some(e) = err {
            cx.b.seal(no);
            cx.b.switch_to(no);
            let m = self.message(cx, msg);
            cx.b.def_var(e.msg, m);
            let f = cx.lit(V::FALSE);
            cx.b.def_var(e.key_error, f);
            cx.b.jump(fail);
        }
        cx.b.seal(ok);
        cx.b.switch_to(ok);
    }

    /// A TypeError unless `class === v`.
    fn pattern_type_check(&mut self, cx: &mut Cx<'a>, class: ClassId, v: Value, msg: &str) {
        let c = cx.lit(V::class(class));
        let t = self.send(cx, c, intern("==="), &[v], false, false, BlockArg::None);
        let (ok, bad) = (cx.b.new_block(), cx.b.new_block());
        cx.b.branch(t, ok, bad);
        cx.b.seal(ok);
        cx.b.seal(bad);
        cx.b.switch_to(bad);
        let s = self.string(cx, msg.as_bytes());
        self.raise_new(cx, ClassId::TYPE_ERROR, &[s]);
        cx.b.switch_to(ok);
    }

    /// A value pattern (and the constant of `Const(...)`): `pattern === v`.
    fn value_pattern(&mut self, cx: &mut Cx<'a>, p: &'a Node, v: Value, fail: Block, err: Option<PatternError>) -> Result<()> {
        let pv = self.expr(cx, p)?;
        let r = self.binop(cx, BinaryOp::Eqq, pv, v, true);
        self.pattern_test(cx, r, true, fail, err, &[Part::Inspect(pv), Part::Text(" === ".into()), Part::Inspect(v), Part::Text(" does not return true".into())]);
        Ok(())
    }

    /// `v.deconstruct` (an Array) of an array or find pattern, or `fail` if `v` has no such method.
    /// With `cache`, the first pattern that deconstructs the subject keeps the result there.
    fn deconstruct(&mut self, cx: &mut Cx<'a>, v: Value, fail: Block, err: Option<PatternError>, cache: Option<Var>) -> Value {
        let Some(cache) = cache else { return self.deconstruct_now(cx, v, fail, err, None) };
        let tmp = cx.temp();
        let cur = cx.b.use_var(cache);
        let (fresh, cached, hit, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        cx.b.branch_nil(cur, fresh, cached);
        cx.b.seal(fresh);
        cx.b.seal(cached);
        // false: it does not respond to #deconstruct.
        cx.b.switch_to(cached);
        cx.b.branch(cur, hit, fail);
        cx.b.seal(hit);
        cx.b.switch_to(hit);
        cx.b.def_var(tmp, cur);
        cx.b.jump(join);
        cx.b.switch_to(fresh);
        let d = self.deconstruct_now(cx, v, fail, err, Some(cache));
        cx.b.def_var(tmp, d);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        cx.b.use_var(tmp)
    }

    fn deconstruct_now(&mut self, cx: &mut Cx<'a>, v: Value, fail: Block, err: Option<PatternError>, cache: Option<Var>) -> Value {
        let name = cx.lit(V::symbol(intern("deconstruct")));
        let rt = self.send(cx, v, intern("respond_to?"), &[name], false, false, BlockArg::None);
        if let Some(c) = cache {
            cx.b.def_var(c, rt);
        }
        self.pattern_test(cx, rt, true, fail, err, &[Part::Inspect(v), Part::Text(" does not respond to #deconstruct".into())]);
        let d = self.send(cx, v, intern("deconstruct"), &[], false, false, BlockArg::None);
        if let Some(c) = cache {
            cx.b.def_var(c, d);
        }
        self.pattern_type_check(cx, ClassId::ARRAY, d, "deconstruct must return Array");
        d
    }

    /// The length check of an array or find pattern on the deconstructed `d`: `min` elements,
    /// or at least that many (`rest`).
    fn pattern_length(&mut self, cx: &mut Cx<'a>, d: Value, min: usize, rest: bool, fail: Block, err: Option<PatternError>) -> Value {
        let len = self.send(cx, d, intern("length"), &[], false, false, BlockArg::None);
        let m = cx.lit(V::fixnum(min as i64).unwrap());
        let ok = self.binop(cx, if rest { BinaryOp::Ge } else { BinaryOp::Eq }, len, m, false);
        let expected = format!(", expected {min}{})", if rest { "+" } else { "" });
        self.pattern_test(cx, ok, true, fail, err, &[Part::Inspect(d), Part::Text(" length mismatch (given ".into()), Part::Inspect(len), Part::Text(expected)]);
        len
    }

    /// Matches `v` against the pattern `p`: goes on if it matches, else jumps to `fail` (the
    /// variables bound so far keep their values).  `cache`: see `deconstruct` (only at the top).
    #[allow(clippy::too_many_arguments)]
    fn pattern(&mut self, cx: &mut Cx<'a>, p: &'a Node, v: Value, fail: Block, err: Option<PatternError>, cache: Option<Var>) -> Result<()> {
        let outer = cx.b.set_line(self.pr.line_of(p.loc.start));
        let r = self.pattern_at_line(cx, p, v, fail, err, cache);
        cx.b.set_line(outer);
        r
    }

    fn pattern_at_line(&mut self, cx: &mut Cx<'a>, p: &'a Node, v: Value, fail: Block, err: Option<PatternError>, cache: Option<Var>) -> Result<()> {
        match &p.kind {
            Kind::ArrayPatternNode { constant, requireds, rest, posts } => {
                if let Some(c) = constant {
                    self.value_pattern(cx, c, v, fail, err)?;
                }
                let d = self.deconstruct(cx, v, fail, err, cache);
                self.pattern_length(cx, d, requireds.len() + posts.len(), rest.is_some(), fail, err);
                for (i, r) in requireds.iter().enumerate() {
                    let e = cx.ins(|dst| Insn::ArrayElement(dst, d, i as u32));
                    self.pattern(cx, r, e, fail, err, None)?;
                }
                let (n, npost) = (requireds.len() as u32, posts.len() as u32);
                match rest.as_deref() {
                    Some(Node { kind: Kind::SplatNode { expression: Some(t) }, .. }) => {
                        let r = cx.ins(|dst| Insn::ArrayRest(dst, d, n, npost));
                        self.pattern(cx, t, r, fail, err, None)?;
                    }
                    Some(Node { kind: Kind::SplatNode { expression: None } | Kind::ImplicitRestNode, .. }) | None => {}
                    Some(r) => return self.unsupported(r, pa::kind_name(&r.kind)),
                }
                if !posts.is_empty() {
                    let post = cx.ins(|dst| Insn::ArrayPost(dst, d, n, npost));
                    for (i, t) in posts.iter().enumerate() {
                        let e = cx.ins(|dst| Insn::ArrayElement(dst, post, i as u32));
                        self.pattern(cx, t, e, fail, err, None)?;
                    }
                }
            }
            Kind::FindPatternNode { constant, left, requireds, right } => {
                if let Some(c) = constant {
                    self.value_pattern(cx, c, v, fail, err)?;
                }
                let d = self.deconstruct(cx, v, fail, err, cache);
                let len = self.pattern_length(cx, d, requireds.len(), true, fail, err);
                let n = cx.lit(V::fixnum(requireds.len() as i64).unwrap());
                let limit = self.binop(cx, BinaryOp::Minus, len, n, false);
                // for i in 0..=limit: the requireds at d[i..], then the two rests.
                let iv = cx.temp();
                let zero = cx.lit(V::fixnum(0).unwrap());
                cx.b.def_var(iv, zero);
                let (head, body, next, failed, found) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
                cx.b.jump(head);
                cx.b.switch_to(head);
                let i = cx.b.use_var(iv);
                let more = self.binop(cx, BinaryOp::Le, i, limit, false);
                cx.b.branch(more, body, failed);
                cx.b.seal(body);
                cx.b.switch_to(body);
                let aref = intern("[]");
                for (j, r) in requireds.iter().enumerate() {
                    let idx = if j == 0 {
                        i
                    } else {
                        let jv = cx.lit(V::fixnum(j as i64).unwrap());
                        self.binop(cx, BinaryOp::Plus, i, jv, false)
                    };
                    let e = self.send(cx, d, aref, &[idx], false, false, BlockArg::None);
                    self.pattern(cx, r, e, next, err, None)?;
                }
                for (side, s) in [(0, left), (1, right)] {
                    match &s.kind {
                        Kind::SplatNode { expression: Some(t) } => {
                            let args = if side == 0 {
                                [zero, i]
                            } else {
                                let start = self.binop(cx, BinaryOp::Plus, i, n, false);
                                [start, len]
                            };
                            let part = self.send(cx, d, aref, &args, false, false, BlockArg::None);
                            self.pattern(cx, t, part, failed, err, None)?;
                        }
                        Kind::SplatNode { expression: None } => {}
                        k => return self.unsupported(s, pa::kind_name(k)),
                    }
                }
                cx.b.jump(found);
                cx.b.seal(next);
                cx.b.switch_to(next);
                let one = cx.lit(V::fixnum(1).unwrap());
                let i1 = self.binop(cx, BinaryOp::Plus, i, one, false);
                cx.b.def_var(iv, i1);
                cx.b.jump(head);
                cx.b.seal(head);
                cx.b.seal(failed);
                cx.b.switch_to(failed);
                if let Some(e) = err {
                    let m = self.message(cx, &[Part::Inspect(d), Part::Text(" does not match to find pattern".into())]);
                    cx.b.def_var(e.msg, m);
                    let f = cx.lit(V::FALSE);
                    cx.b.def_var(e.key_error, f);
                }
                cx.b.jump(fail);
                cx.b.seal(found);
                cx.b.switch_to(found);
            }
            Kind::HashPatternNode { constant, elements, rest } => self.hash_pattern(cx, constant.as_deref(), elements, rest.as_deref(), v, fail, err)?,
            Kind::CapturePatternNode { value, target } => {
                self.pattern(cx, value, v, fail, err, cache)?;
                self.pattern(cx, target, v, fail, err, None)?;
            }
            Kind::LocalVariableTargetNode { name, depth } => {
                let loc = self.var(cx, p, *name, *depth)?;
                self.write(cx, loc, v);
            }
            Kind::AlternationPatternNode { left, right } => {
                let (matched, other) = (cx.b.new_block(), cx.b.new_block());
                self.pattern(cx, left, v, other, err, cache)?;
                cx.b.jump(matched);
                cx.b.seal(other);
                cx.b.switch_to(other);
                self.pattern(cx, right, v, fail, err, cache)?;
                cx.b.jump(matched);
                cx.b.seal(matched);
                cx.b.switch_to(matched);
            }
            Kind::ParenthesesNode { body: Some(body) } => match &body.kind {
                Kind::StatementsNode { body } if body.len() == 1 => self.pattern(cx, &body[0], v, fail, err, cache)?,
                _ => self.pattern(cx, body, v, fail, err, cache)?,
            },
            Kind::PinnedVariableNode { variable: x } | Kind::PinnedExpressionNode { expression: x } => self.value_pattern(cx, x, v, fail, err)?,
            // A guard: `in pattern if cond`.
            Kind::IfNode { predicate, statements: Some(s), subsequent: None } | Kind::UnlessNode { predicate, statements: Some(s), else_clause: None } => {
                let Kind::StatementsNode { body } = &s.kind else { return self.unsupported(s, pa::kind_name(&s.kind)) };
                let [pat] = &body[..] else { return self.unsupported(s, "a guard of several statements") };
                self.pattern(cx, pat, v, fail, err, cache)?;
                let c = self.expr(cx, predicate)?;
                let positive = matches!(p.kind, Kind::IfNode { .. });
                self.pattern_test(cx, c, positive, fail, err, &[Part::Text("guard clause does not return true".into())]);
            }
            _ => self.value_pattern(cx, p, v, fail, err)?,
        }
        Ok(())
    }

    /// `{k: pattern, **rest}` (as prism_compile.c): `deconstruct_keys` with the keys (nil with a
    /// rest), every key there (`key?`), then the patterns of the values.
    #[allow(clippy::too_many_arguments)]
    fn hash_pattern(&mut self, cx: &mut Cx<'a>, constant: Option<&'a Node>, elements: &'a [Node], rest: Option<&'a Node>, v: Value, fail: Block, err: Option<PatternError>) -> Result<()> {
        // `**` without a name is no rest.
        let has_rest = !matches!(rest, None | Some(Node { kind: Kind::AssocSplatNode { value: None }, .. }));
        let has_keys = !elements.is_empty() || rest.is_some();
        let mut pairs = Vec::new();
        for e in elements {
            let Kind::AssocNode { key, value } = &e.kind else { return self.unsupported(e, pa::kind_name(&e.kind)) };
            let Kind::SymbolNode { unescaped } = &key.kind else { return self.unsupported(key, pa::kind_name(&key.kind)) };
            let Ok(name) = std::str::from_utf8(unescaped) else { return self.unsupported(key, "a Symbol that is not UTF-8") };
            let value: &'a Node = match &value.kind {
                Kind::ImplicitNode { value } => value,
                _ => value,
            };
            pairs.push((intern(name), value));
        }
        if let Some(c) = constant {
            self.value_pattern(cx, c, v, fail, err)?;
        }
        let name = cx.lit(V::symbol(intern("deconstruct_keys")));
        let rt = self.send(cx, v, intern("respond_to?"), &[name], false, false, BlockArg::None);
        self.pattern_test(cx, rt, true, fail, err, &[Part::Inspect(v), Part::Text(" does not respond to #deconstruct_keys".into())]);
        let keys = if has_keys && !has_rest {
            let syms: Vec<Value> = pairs.iter().map(|&(k, _)| cx.lit(V::symbol(k))).collect();
            let list = cx.b.list(&syms);
            cx.ins(|d| Insn::NewArray(d, list))
        } else {
            cx.nil()
        };
        let mut d = self.send(cx, v, intern("deconstruct_keys"), &[keys], false, false, BlockArg::None);
        self.pattern_type_check(cx, ClassId::HASH, d, "deconstruct_keys must return Hash");
        if has_rest {
            d = self.send(cx, d, intern("dup"), &[], false, false, BlockArg::None);
        }
        if has_keys {
            for &(k, _) in &pairs {
                let key = cx.lit(V::symbol(k));
                let has = self.send(cx, d, intern("key?"), &[key], false, false, BlockArg::None);
                let ok = cx.b.new_block();
                match err {
                    None => cx.b.branch(has, ok, fail),
                    Some(e) => {
                        let no = cx.b.new_block();
                        cx.b.branch(has, ok, no);
                        cx.b.seal(no);
                        cx.b.switch_to(no);
                        let m = self.message(cx, &[Part::Text("key not found: ".into()), Part::Inspect(key)]);
                        cx.b.def_var(e.msg, m);
                        let t = cx.lit(V::TRUE);
                        cx.b.def_var(e.key_error, t);
                        cx.b.def_var(e.matchee, d);
                        cx.b.def_var(e.key, key);
                        cx.b.jump(fail);
                    }
                }
                cx.b.seal(ok);
                cx.b.switch_to(ok);
            }
            let get = intern(if has_rest { "delete" } else { "[]" });
            for &(k, pat) in &pairs {
                let key = cx.lit(V::symbol(k));
                let e = self.send(cx, d, get, &[key], false, false, BlockArg::None);
                self.pattern(cx, pat, e, fail, err, None)?;
            }
        } else {
            let empty = self.send(cx, d, intern("empty?"), &[], false, false, BlockArg::None);
            self.pattern_test(cx, empty, true, fail, err, &[Part::Inspect(d), Part::Text(" is not empty".into())]);
        }
        match rest {
            Some(Node { kind: Kind::NoKeywordsParameterNode, .. }) => {
                let empty = self.send(cx, d, intern("empty?"), &[], false, false, BlockArg::None);
                self.pattern_test(cx, empty, true, fail, err, &[Part::Text("rest of ".into()), Part::Inspect(d), Part::Text(" is not empty".into())]);
            }
            Some(Node { kind: Kind::AssocSplatNode { value: Some(t) }, .. }) => self.pattern(cx, t, d, fail, err, None)?,
            Some(Node { kind: Kind::AssocSplatNode { value: None }, .. }) | None => {}
            Some(r) => return self.unsupported(r, pa::kind_name(&r.kind)),
        }
        Ok(())
    }

    /// `while` (`positive`) or `until`; `begin ... end while` runs the body first.
    /// Its value is nil, or `v` of a `break v`; `redo` goes to the body.
    fn while_(&mut self, cx: &mut Cx<'a>, n: &Node, pred: &'a Node, body: Option<&'a Node>, positive: bool) -> Result<Value> {
        let value = cx.temp();
        // Made before the loop: the value when the condition ends it costs no instruction in it.
        let nil = cx.nil();
        if n.flags & pa::LOOP_FLAGS_BEGIN_MODIFIER != 0 {
            let (body_b, head, exit) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
            cx.b.jump(body_b);
            cx.b.switch_to(body_b);
            cx.push(Insn::CheckInts(true));
            cx.loops.push(Loop { next: head, brk: exit, redo: body_b, value });
            let r = self.opt(cx, body);
            cx.loops.pop();
            r?;
            cx.b.jump(head);
            cx.b.switch_to(head);
            // (a `break` or `next` in the condition is this loop's too)
            cx.loops.push(Loop { next: head, brk: exit, redo: body_b, value });
            let c = self.expr(cx, pred);
            cx.loops.pop();
            let c = c?;
            cx.b.def_var(value, nil);
            if positive { cx.b.branch(c, body_b, exit) } else { cx.b.branch(c, exit, body_b) }
            cx.b.seal(head);
            cx.b.seal(body_b);
            cx.b.seal(exit);
            cx.b.switch_to(exit);
            return Ok(cx.b.use_var(value));
        }
        let (head, body_b, exit) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        cx.b.jump(head);
        cx.b.switch_to(head);
        cx.push(Insn::CheckInts(true));
        cx.loops.push(Loop { next: head, brk: exit, redo: body_b, value });
        let c = self.expr(cx, pred);
        cx.loops.pop();
        let c = c?;
        cx.b.def_var(value, nil);
        if positive { cx.b.branch(c, body_b, exit) } else { cx.b.branch(c, exit, body_b) }
        cx.b.switch_to(body_b);
        cx.loops.push(Loop { next: head, brk: exit, redo: body_b, value });
        let r = self.opt(cx, body);
        cx.loops.pop();
        r?;
        cx.b.jump(head);
        cx.b.seal(head);
        cx.b.seal(body_b);
        cx.b.seal(exit);
        cx.b.switch_to(exit);
        Ok(cx.b.use_var(value))
    }

    /// Compiles the bodies of `ensures[keep..]`, innermost first, for a jump that leaves them.
    /// Each runs in the context outside of its `begin`.
    fn run_ensures(&mut self, cx: &mut Cx<'a>, keep: usize) -> Result<()> {
        let left = cx.ensures.split_off(keep);
        for (i, e) in left.iter().enumerate().rev() {
            cx.ensures.extend_from_slice(&left[..i]);
            let handlers = cx.handlers.split_off(e.handlers);
            let loops = cx.loops.split_off(e.loops);
            let r = match e.body {
                EnsureBody::Clause(body) => self.without_retry(cx, |this, cx| this.opt(cx, body)).map(|_| ()),
                EnsureBody::Errinfo(old) => {
                    cx.push(Insn::SetGlobal(errinfo_sym(), old));
                    Ok(())
                }
            };
            cx.handlers.extend(handlers);
            cx.loops.extend(loops);
            cx.ensures.truncate(keep);
            r?;
        }
        cx.ensures.extend(left);
        Ok(())
    }

    /// `begin body rescue ... else ... ensure ... end`
    fn begin(&mut self, cx: &mut Cx<'a>, body: Option<&'a Node>, rescue: Option<&'a Node>, els: Option<&'a Node>, ensure: Option<&'a Node>) -> Result<Value> {
        let Some(ensure) = ensure else { return self.begin_rescue(cx, body, rescue, els) };
        let Kind::EnsureNode { statements } = &ensure.kind else { return self.unsupported(ensure, pa::kind_name(&ensure.kind)) };
        let ensure_body = statements.as_deref();
        let (handler, exc) = cx.b.new_handler_block();
        cx.ensures.push(Ensure { body: EnsureBody::Clause(ensure_body), handlers: cx.handlers.len(), loops: cx.loops.len() });
        cx.handlers.push(handler);
        let v = self.begin_rescue(cx, body, rescue, els);
        cx.handlers.pop();
        cx.ensures.pop();
        let v = v?;
        // No exception: the clause, then on with the value of the body.
        self.without_retry(cx, |this, cx| this.opt(cx, ensure_body))?;
        let after = cx.b.current();
        // An exception: the clause, with the exception as `$!`, then the exception again.
        cx.b.seal(handler);
        cx.b.switch_to(handler);
        self.without_retry(cx, |this, cx| this.with_errinfo(cx, exc, |this, cx| this.opt(cx, ensure_body)))?;
        cx.reraise(exc);
        cx.b.switch_to(after);
        Ok(v)
    }

    /// An `ensure` clause, where the `retry` of a `rescue` around it is a SyntaxError.
    fn without_retry(&mut self, cx: &mut Cx<'a>, body: impl FnOnce(&mut Self, &mut Cx<'a>) -> Result<Value>) -> Result<Value> {
        let retry = cx.retry.take();
        let v = body(self, cx);
        cx.retry = retry;
        v
    }

    /// `body`, a `rescue` clause of `exc` (or an `ensure` clause run for it), with `exc` as `$!`.
    /// `$!` is set back on every way out: at the end, by a jump (as an `ensure` clause) or by an
    /// exception (a handler that raises it again).  So `$!` is the exception of the innermost
    /// clause running, as CRuby finds it on the control frames (`errinfo_place`).
    fn with_errinfo(&mut self, cx: &mut Cx<'a>, exc: Value, body: impl FnOnce(&mut Self, &mut Cx<'a>) -> Result<Value>) -> Result<Value> {
        let name = errinfo_sym();
        let old = cx.ins(|d| Insn::GetGlobal(d, name));
        cx.push(Insn::SetGlobal(name, exc));
        let (handler, raised) = cx.b.new_handler_block();
        cx.ensures.push(Ensure { body: EnsureBody::Errinfo(old), handlers: cx.handlers.len(), loops: cx.loops.len() });
        cx.handlers.push(handler);
        let v = body(self, cx);
        cx.handlers.pop();
        cx.ensures.pop();
        let v = v?;
        cx.push(Insn::SetGlobal(name, old));
        let after = cx.b.current();
        cx.b.seal(handler);
        cx.b.switch_to(handler);
        cx.push(Insn::SetGlobal(name, old));
        cx.reraise(raised);
        cx.b.switch_to(after);
        Ok(v)
    }

    /// The `rescue` clauses for `exc`: the value of the one that takes it; if none does, `exc`
    /// goes on (in the `with_errinfo` of `begin_rescue`, which it leaves first).
    fn rescue_clauses(&mut self, cx: &mut Cx<'a>, rescue: &'a Node, exc: Value) -> Result<Value> {
        let (tmp, join) = (cx.temp(), cx.b.new_block());
        let mut clause = Some(rescue);
        while let Some(c) = clause {
            let Kind::RescueNode { exceptions, reference, statements, subsequent } = &c.kind else { return self.unsupported(c, pa::kind_name(&c.kind)) };
            // The clause takes the exception if `class === exc` for one of its classes.
            let (hit, miss) = (cx.b.new_block(), cx.b.new_block());
            let eqq = intern("===");
            if exceptions.is_empty() {
                let class = cx.lit(V::class(ClassId::STANDARD_ERROR));
                let m = self.send_fc(cx, class, eqq, &[exc], true);
                cx.b.branch(m, hit, miss);
            }
            for (i, e) in exceptions.iter().enumerate() {
                let m = match &e.kind {
                    Kind::SplatNode { .. } => self.check_match(cx, e, exc, CheckMatchType::Rescue)?,
                    // (a constant that is no class is not checked: it would cost every `rescue Foo`)
                    Kind::ConstantReadNode { .. } | Kind::ConstantPathNode { .. } => {
                        let class = self.expr(cx, e)?;
                        self.send_fc(cx, class, eqq, &[exc], true)
                    }
                    _ => {
                        let class = self.expr(cx, e)?;
                        let list = cx.b.list(&[class]);
                        let pattern = cx.ins(|d| Insn::NewArray(d, list));
                        cx.ins(|dst| Insn::CheckMatch { dst, target: exc, pattern, kind: CheckMatchType::Rescue })
                    }
                };
                if i + 1 == exceptions.len() {
                    cx.b.branch(m, hit, miss);
                } else {
                    let next = cx.b.new_block();
                    cx.b.branch(m, hit, next);
                    cx.b.seal(next);
                    cx.b.switch_to(next);
                }
            }
            cx.b.seal(hit);
            cx.b.seal(miss);
            cx.b.switch_to(hit);
            if let Some(r) = reference.as_deref() {
                self.assign_target(cx, r, exc)?;
            }
            let v = self.opt(cx, statements.as_deref())?;
            cx.b.def_var(tmp, v);
            cx.b.jump(join);
            cx.b.switch_to(miss);
            clause = subsequent.as_deref();
        }
        // No clause took it: out of the `with_errinfo`, and on.
        let keep = cx.ensures.len() - 1;
        let handlers = cx.ensures[keep].handlers;
        self.run_ensures(cx, keep)?;
        let inner = cx.handlers.split_off(handlers);
        cx.reraise(exc);
        cx.handlers.extend(inner);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    fn begin_rescue(&mut self, cx: &mut Cx<'a>, body: Option<&'a Node>, rescue: Option<&'a Node>, els: Option<&'a Node>) -> Result<Value> {
        let Some(rescue) = rescue else { return self.opt(cx, body) };
        let tmp = cx.temp();
        // `retry` jumps here, so the block is sealed only after the clauses.
        let start = cx.b.new_block();
        cx.b.jump(start);
        cx.b.switch_to(start);
        let (handler, exc) = cx.b.new_handler_block();
        cx.handlers.push(handler);
        let v = self.opt(cx, body);
        cx.handlers.pop();
        let mut v = v?;
        if let Some(els) = els {
            v = self.expr(cx, els)?; // not protected by the rescue clauses
        }
        cx.b.def_var(tmp, v);
        let join = cx.b.new_block();
        cx.b.jump(join);

        cx.b.seal(handler);
        cx.b.switch_to(handler);
        let outer_retry = cx.retry.replace((start, cx.ensures.len()));
        // A `break`, `return` or `throw` that passes is no exception: the classes are not
        // evaluated for it, nor asked.
        let mut listed = Some(rescue);
        while let Some(c) = listed {
            let Kind::RescueNode { exceptions, subsequent, .. } = &c.kind else { break };
            if !exceptions.is_empty() {
                let is_jump = cx.ins(|dst| Insn::CheckMatch { dst, target: exc, pattern: exc, kind: CheckMatchType::Jump });
                let (pass, exception) = (cx.b.new_block(), cx.b.new_block());
                cx.b.branch(is_jump, pass, exception);
                cx.b.seal(pass);
                cx.b.seal(exception);
                cx.b.switch_to(pass);
                cx.reraise(exc);
                cx.b.switch_to(exception);
                break;
            }
            listed = subsequent.as_deref();
        }
        // `$!` is the exception from here: the expressions and the `===` of the classes see it too.
        let v = self.with_errinfo(cx, exc, |this, cx| this.rescue_clauses(cx, rescue, exc))?;
        // (CRuby's clause is a frame, and looks for signals as it returns)
        cx.push(Insn::CheckInts(false));
        cx.b.def_var(tmp, v);
        cx.b.jump(join);
        cx.retry = outer_retry;
        cx.b.seal(start);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }
}

/// `$!`: a global variable the compiler sets around `rescue` clauses (`Compiler::with_errinfo`).
pub fn errinfo_sym() -> Sym { intern("$!") }

/// The Fixnum of an Integer literal, or None (a Bignum).
/// An Array literal of so many immediates is a `dup_array`, not a `new_array` of a `lit` for each.  Shorter ones stay
/// `new_array`: machine code makes them in line.
const LONG_LITERAL: usize = 32;
/// The most elements of a `new_array` of an Array literal.
const MAX_ELEMENTS: usize = 1024;

/// The value of a literal that is no object of the heap.
fn immediate(n: &Node) -> Option<V> {
    match &n.kind {
        Kind::IntegerNode { value } => pint_fixnum(value),
        Kind::FloatNode { value } => V::flonum(*value),
        Kind::SymbolNode { unescaped } => std::str::from_utf8(unescaped).ok().filter(|s| s.is_ascii()).map(|s| V::symbol(intern(s))),
        Kind::NilNode => Some(V::NIL),
        Kind::TrueNode => Some(V::TRUE),
        Kind::FalseNode => Some(V::FALSE),
        _ => None,
    }
}

fn pint_fixnum(value: &crate::prism::PInt) -> Option<V> {
    match value.words[..] {
        [] => Some(0),
        [lo] => Some(lo as i64),
        [lo, hi] => i64::try_from((hi as u64) << 32 | lo as u64).ok(),
        _ => None,
    }
    .and_then(|m| V::fixnum(if value.neg { -m } else { m }))
}

/// A call (`n`, of receiver `receiver`) that may call private methods: without a receiver, or
/// with `self` (prism's IGNORE_VISIBILITY).
fn fcall(n: &Node, receiver: Option<&Node>) -> bool { receiver.is_none() || n.flags & pa::CALL_NODE_FLAGS_IGNORE_VISIBILITY != 0 }

/// The most names of a call that are not made a Hash.
const MAX_NAMES: usize = 64;

/// A default that no variable shows in, and that sees none.
fn plain_default(n: &Node) -> bool { matches!(n.kind, Kind::NilNode | Kind::IntegerNode { .. } | Kind::StringNode { .. } | Kind::SymbolNode { .. } | Kind::TrueNode | Kind::FalseNode) }

/// A default of a keyword that CRuby has in the call's table: it is there before the first default that is code.
fn static_default(n: &Node) -> bool { matches!(n.kind, Kind::NilNode | Kind::IntegerNode { .. } | Kind::FloatNode { .. } | Kind::RationalNode { .. } | Kind::ImaginaryNode { .. } | Kind::SymbolNode { .. } | Kind::RegularExpressionNode { .. } | Kind::SourceLineNode | Kind::SourceEncodingNode | Kind::TrueNode | Kind::FalseNode) }

/// The arguments end with `...`.
fn forwards(a: Option<&Node>) -> bool { matches!(a, Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) if matches!(arguments.last(), Some(Node { kind: Kind::ForwardingArgumentsNode, .. }))) }

/// The block of a call or `super` is a block literal (not `&b`).
fn block_literal(b: &Option<Box<Node>>) -> bool { matches!(b.as_deref(), Some(Node { kind: Kind::BlockNode { .. }, .. })) }

/// The names of the parameters (but `&b`) that `super` without arguments passes.
fn param_names(params: &[Param]) -> Vec<Cst> {
    let mut out = Vec::new();
    for p in params.iter().filter(|p| p.kind != ParamKind::Block) {
        out.extend(p.name);
        out.extend(p.keywords.iter().map(|k| k.0));
        if let Some(Some(r)) = p.keyword_rest {
            out.push(r);
        }
    }
    out
}

/// Whether the condition `n` is true, if it is a literal (CRuby's pm_static_literal_p).
fn literal_truth(n: &Node) -> Option<bool> {
    match &n.kind {
        Kind::FalseNode | Kind::NilNode => Some(false),
        Kind::TrueNode | Kind::IntegerNode { .. } | Kind::FloatNode { .. } | Kind::StringNode { .. } | Kind::SymbolNode { .. } => Some(true),
        Kind::ArrayNode { elements } if elements.iter().all(|e| literal_truth(e).is_some()) => Some(true),
        Kind::ParenthesesNode { body: Some(b) } => literal_truth(b),
        Kind::StatementsNode { body } => literal_truth(body.last()?),
        _ => None,
    }
}

/// `n` has a `redo` anywhere.
fn any_redo(n: &Node) -> bool { matches!(n.kind, Kind::RedoNode) || n.any_child(&mut any_redo) }

/// `n` has a `redo`, or a `break` / `next` outside of a loop (`in_loop`), of its own scope.
fn end_bad_jump(n: &Node, in_loop: bool) -> bool {
    match &n.kind {
        Kind::RedoNode => true,
        Kind::BreakNode { .. } | Kind::NextNode { .. } if !in_loop => true,
        Kind::DefNode { receiver, .. } => receiver.as_deref().is_some_and(|r| end_bad_jump(r, in_loop)),
        Kind::BlockNode { .. } | Kind::LambdaNode { .. } => false,
        Kind::WhileNode { .. } | Kind::UntilNode { .. } | Kind::ForNode { .. } => n.any_child(&mut |c| end_bad_jump(c, true)),
        _ => n.any_child(&mut |c| end_bad_jump(c, in_loop)),
    }
}

/// `n` has a flip-flop anywhere.
fn any_flip_flop(n: &Node) -> bool { matches!(n.kind, Kind::FlipFlopNode { .. }) || n.any_child(&mut any_flip_flop) }


/// `n` has a `redo` of its own scope or of a class body in it (not in a block or method in it).
fn has_redo(n: &Node) -> bool {
    match &n.kind {
        Kind::RedoNode => true,
        Kind::DefNode { receiver, .. } => receiver.as_deref().is_some_and(has_redo),
        Kind::BlockNode { .. } | Kind::LambdaNode { .. } => false,
        _ => n.any_child(&mut has_redo),
    }
}

/// The hidden locals of the flip-flops in `body`, in the scope (blocks in it too, not a method or class body).
fn flip_flops(body: Option<&Node>) -> Vec<Cst> {
    fn walk(n: &Node, out: &mut Vec<Cst>) {
        match &n.kind {
            Kind::DefNode { .. } | Kind::ClassNode { .. } | Kind::ModuleNode { .. } | Kind::SingletonClassNode { .. } => return,
            Kind::FlipFlopNode { .. } => out.push(flip_flop_name(n.id)),
            _ => {}
        }
        n.each_child(&mut |c| walk(c, out));
    }
    let mut out = Vec::new();
    if let Some(b) = body {
        walk(b, &mut out);
    }
    out
}

/// The local variables of the scope of `body` that a block in it uses, in order of appearance;
/// `zsuper`: those that `super` without arguments in a block uses.
fn captured(params: &[Param], body: Option<&Node>, zsuper: &[Cst]) -> Vec<Cst> {
    // `level`: how many blocks deep `n` is in the scope; `scopes`: those of them that are scopes
    // (not the block of a `for`), prism's depth of the scope's variables there.
    fn walk(n: &Node, level: u32, scopes: u32, zsuper: &[Cst], out: &mut Vec<Cst>) {
        match &n.kind {
            // A new scope: only what is evaluated outside of it belongs to this one.
            Kind::ModuleNode { constant_path, .. } => return walk(constant_path, level, scopes, zsuper, out),
            // `def o.x`: `o` is evaluated in this scope.
            Kind::DefNode { receiver, .. } => {
                if let Some(r) = receiver {
                    walk(r, level, scopes, zsuper, out);
                }
                return;
            }
            Kind::ClassNode { constant_path, superclass, .. } => {
                walk(constant_path, level, scopes, zsuper, out);
                if let Some(s) = superclass {
                    walk(s, level, scopes, zsuper, out);
                }
                return;
            }
            Kind::SingletonClassNode { expression, .. } => return walk(expression, level, scopes, zsuper, out),
            Kind::BlockNode { .. } | Kind::LambdaNode { .. } => {
                return n.each_child(&mut |c| walk(c, level + 1, scopes + 1, zsuper, out));
            }
            Kind::PostExecutionNode { statements } => {
                if let Some(s) = statements {
                    walk(s, level + 1, scopes, zsuper, out);
                }
                return;
            }
            Kind::ForNode { index, collection, statements } => {
                walk(collection, level, scopes, zsuper, out);
                walk(index, level + 1, scopes, zsuper, out);
                if let Some(s) = statements {
                    walk(s, level + 1, scopes, zsuper, out);
                }
                return;
            }
            Kind::LocalVariableReadNode { name, depth }
            | Kind::LocalVariableWriteNode { name, depth, .. }
            | Kind::LocalVariableTargetNode { name, depth }
            | Kind::LocalVariableOperatorWriteNode { name, depth, .. }
            | Kind::LocalVariableAndWriteNode { name, depth, .. }
            | Kind::LocalVariableOrWriteNode { name, depth, .. }
                if level > 0 && *depth == scopes && !out.contains(name) =>
            {
                out.push(*name);
            }
            Kind::ForwardingSuperNode { .. } if level > 0 => {
                for &c in zsuper {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
            // `g(...)`, `g(*)`, `g(**)` in a block: the hidden locals of the method.
            Kind::ForwardingArgumentsNode | Kind::SplatNode { expression: None } | Kind::AssocSplatNode { value: None } if level > 0 => {
                let names: &[Cst] = match n.kind {
                    Kind::ForwardingArgumentsNode => &[DOTS_REST, DOTS_KWREST],
                    Kind::SplatNode { .. } => &[ANON_REST],
                    _ => &[ANON_KWREST],
                };
                for &c in names {
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
            _ => {}
        }
        n.each_child(&mut |c| walk(c, level, scopes, zsuper, out));
    }
    let mut out = Vec::new();
    // The defaults of the parameters are evaluated in the function itself.
    for p in params {
        for d in p.default.into_iter().chain(p.keywords.iter().filter_map(|k| k.1)) {
            walk(d, 0, 0, zsuper, &mut out);
        }
    }
    if let Some(b) = body {
        walk(b, 0, 0, zsuper, &mut out);
    }
    out
}

/// Whether the arguments (an ArgumentsNode) have a `*x`.
fn has_splat(a: Option<&Node>) -> bool {
    matches!(a, Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) if arguments.iter().any(|x| matches!(x.kind, Kind::SplatNode { .. })))
}

/// `f(x, *a, k: 1)`: the values, the one `*a` (or nothing) and the elements of the keywords, if that is the form of the
/// arguments and it is no plain call (`Splat::Tail`).  Not `f(*a)`: its Array is all of them.
type TailForm<'a> = (&'a [Node], Option<&'a Node>, Option<&'a [Node]>);
fn tail_form(arguments: &[Node]) -> Option<TailForm<'_>> {
    let (kws, args) = match arguments.split_last()? {
        (Node { kind: Kind::KeywordHashNode { elements }, .. }, lead) => (Some(&elements[..]), lead),
        _ => (None, arguments),
    };
    let splat = |x: &Node| matches!(x.kind, Kind::SplatNode { .. });
    let (rest, lead) = match args.split_last() {
        Some((r, lead)) if splat(r) => (Some(r), lead),
        _ => (None, args),
    };
    let spread = kws.is_some_and(|k| k.iter().any(|e| matches!(e.kind, Kind::AssocSplatNode { .. })));
    let whole = rest.is_some() && lead.is_empty() && kws.is_none();
    ((rest.is_some() || spread) && !whole && !lead.iter().any(splat)).then_some((lead, rest, kws))
}

/// Evaluating `n`, after the arguments of the same call before it, cannot change them: a variable or a literal.
fn changes_nothing(n: &Node) -> bool {
    match &n.kind {
        Kind::BlockNode { .. } | Kind::LocalVariableReadNode { .. } | Kind::InstanceVariableReadNode { .. } | Kind::SelfNode | Kind::NilNode | Kind::TrueNode | Kind::FalseNode
        | Kind::IntegerNode { .. } | Kind::FloatNode { .. } | Kind::SymbolNode { .. } | Kind::StringNode { .. } => true,
        Kind::BlockArgumentNode { expression } => expression.as_deref().is_none_or(changes_nothing),
        Kind::AssocNode { key, value } => matches!(key.kind, Kind::SymbolNode { .. }) && changes_nothing(value),
        Kind::AssocSplatNode { value } => value.as_deref().is_none_or(changes_nothing),
        _ => false,
    }
}

/// A part of an interpolation that is a literal text: `a` or `#{"a"}`.
fn text_of<'b>(p: &'b Node) -> Option<&'b [u8]> {
    match &p.kind {
        Kind::StringNode { unescaped } => Some(unescaped),
        Kind::EmbeddedStatementsNode { statements: Some(b) } => match &b.kind {
            Kind::StatementsNode { body } if body.len() == 1 => match &body[0].kind {
                Kind::StringNode { unescaped } => Some(unescaped),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}
