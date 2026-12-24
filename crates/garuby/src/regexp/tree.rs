//! What is done to the tree before it is compiled, after Onigmo's regcomp.c: groups without a name
//! where there are names, calls, foldings of strings, look-behinds, repeats of what may be empty.

use super::parse::*;
use super::uni::{self, Codes};
use crate::enc::{Enc, RAW};

const NUMBERED: &str = "numbered backref/call is not allowed. (use name)";
const BACKREF: &str = "invalid backref number/name";
const LOOK_BEHIND: &str = "invalid pattern in look-behind";

/// The groups that need an entry on the stack for their start, and those for their end.
#[derive(Clone, Default)]
pub struct Mem {
    pub start: Vec<bool>,
    pub end: Vec<bool>,
}

const IN_ALT: u32 = 1;
const IN_NOT: u32 = 2;
const IN_REPEAT: u32 = 4;
const IN_VAR_REPEAT: u32 = 8;
const IN_CALL: u32 = 16;
/// In a group that is recursive.
const IN_REC_CALL: u32 = 32;
const IN_LOOK_BEHIND: u32 = 64;
const IN_ATOMIC: u32 = 128;

pub fn setup(t: &mut Tree, flags: u8) -> PResult<Mem> {
    let root = t.root;
    if t.num_named > 0 {
        if t.num_named != t.groups() { unname(t)? } else { numbered(t, root)? }
    }
    if t.num_call > 0 {
        let mut starts = vec![false; t.mem.len()];
        calls(t, root, &mut starts)?;
        mark_recursion(t, root);
        endless(t, root)?;
        let mut m = Mem { start: starts, end: vec![false; t.mem.len()] };
        pass(t, root, (flags & 7) as u32, 0, &mut m)?;
        return Ok(m);
    }
    let mut m = Mem { start: vec![false; t.mem.len()], end: vec![false; t.mem.len()] };
    pass(t, root, (flags & 7) as u32, 0, &mut m)?;
    Ok(m)
}

/// The nodes right below.
pub fn kids(n: &Node) -> Vec<Id> {
    match n {
        Node::List(v) | Node::Alt(v) => v.clone(),
        Node::Quant { of, .. } | Node::Enclose { of, .. } => vec![*of],
        Node::Anchor { of, .. } => of.iter().copied().collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------- names

/// A numbered reference where groups have names.
fn numbered(t: &Tree, i: Id) -> PResult<()> {
    if matches!(t.at(i), Node::Backref { named: false, .. }) {
        return fail(NUMBERED);
    }
    kids(t.at(i)).into_iter().try_for_each(|k| numbered(t, k))
}

/// `disable_noname_group_capture`
fn unname(t: &mut Tree) -> PResult<()> {
    let mut map = vec![0; t.mem.len()];
    let mut n = 0;
    let mut root = t.root;
    remove_unnamed(t, &mut root, &mut map, &mut n);
    t.root = root;
    renumber(t, root, &map)?;
    let old = std::mem::replace(&mut t.mem, vec![None]);
    t.mem[0] = old[0];
    t.mem.extend((1..old.len()).filter(|&i| map[i] > 0).map(|i| old[i]));
    for (_, v) in &mut t.names {
        v.iter_mut().for_each(|x| *x = map[*x]);
    }
    Ok(())
}

fn remove_unnamed(t: &mut Tree, link: &mut Id, map: &mut [usize], n: &mut usize) {
    let id = *link;
    match t.at(id).clone() {
        Node::List(mut v) => {
            v.iter_mut().for_each(|k| remove_unnamed(t, k, map, n));
            *t.at_mut(id) = Node::List(v);
        }
        Node::Alt(mut v) => {
            v.iter_mut().for_each(|k| remove_unnamed(t, k, map, n));
            *t.at_mut(id) = Node::Alt(v);
        }
        Node::Quant { of, .. } => {
            let mut k = of;
            remove_unnamed(t, &mut k, map, n);
            if let Node::Quant { of, .. } = t.at_mut(id) {
                *of = k;
            }
            if k != of && matches!(t.at(k), Node::Quant { .. }) {
                t.reduce(id, k);
            }
        }
        Node::Enclose { of, kind, st } => {
            if let Enclose::Memory(g) = kind {
                if st.named {
                    *n += 1;
                    map[g] = *n;
                    if let Node::Enclose { kind, .. } = t.at_mut(id) {
                        *kind = Enclose::Memory(*n);
                    }
                } else if g != 0 {
                    *link = of;
                    return remove_unnamed(t, link, map, n);
                }
            }
            let mut k = of;
            remove_unnamed(t, &mut k, map, n);
            if let Node::Enclose { of, .. } = t.at_mut(id) {
                *of = k;
            }
        }
        Node::Anchor { of: Some(of), .. } => {
            let mut k = of;
            remove_unnamed(t, &mut k, map, n);
            if let Node::Anchor { of, .. } = t.at_mut(id) {
                *of = Some(k);
            }
        }
        _ => {}
    }
}

fn renumber(t: &mut Tree, i: Id, map: &[usize]) -> PResult<()> {
    match t.at_mut(i) {
        Node::Backref { nums, named, .. } => {
            if !*named {
                return fail(NUMBERED);
            }
            if nums.iter().any(|&n| n >= map.len()) {
                return fail(BACKREF);
            }
            *nums = nums.iter().map(|&n| map[n]).filter(|&n| n > 0).collect();
        }
        Node::Enclose { kind: Enclose::Condition(n, _), .. } => {
            if *n >= map.len() {
                return fail(BACKREF);
            }
            *n = map[*n];
        }
        _ => {}
    }
    kids(t.at(i)).into_iter().try_for_each(|k| renumber(t, k, map))
}

// ---------------------------------------------------------------- calls

fn calls(t: &mut Tree, i: Id, starts: &mut [bool]) -> PResult<()> {
    if let Node::Call { name, num, .. } = t.at(i).clone() {
        let shown = String::from_utf8_lossy(&name).into_owned();
        let g = if num != 0 {
            if t.num_named > 0 {
                return fail(NUMBERED);
            }
            if num > t.groups() {
                return Err(format!("undefined group <{shown}> reference"));
            }
            num
        } else if name.is_empty() {
            0
        } else {
            match t.names.iter().find(|n| n.0 == name).map(|n| &n.1[..]) {
                None => return Err(format!("undefined name <{shown}> reference")),
                Some([g]) => *g,
                Some(_) => return Err(format!("multiplex definition name <{shown}> call")),
            }
        };
        let Some(to) = t.mem[g] else { return Err(format!("undefined name <{shown}> reference")) };
        if let Node::Enclose { st, .. } = t.at_mut(to) {
            st.called = true;
        }
        starts[g] = true;
        if let Node::Call { num, .. } = t.at_mut(i) {
            *num = g;
        }
        return Ok(());
    }
    kids(t.at(i)).into_iter().try_for_each(|k| calls(t, k, starts))
}

fn state(t: &mut Tree, i: Id) -> &mut State {
    match t.at_mut(i) {
        Node::Enclose { st, .. } => st,
        _ => unreachable!(),
    }
}

pub fn called(t: &Tree, num: usize) -> Id { t.mem[num].expect("the group that is called") }

/// Does it come back to the group with `mark1` (`subexp_recursive_check`)?
fn recurs(t: &mut Tree, i: Id) -> bool {
    match t.at(i).clone() {
        Node::Call { num, .. } => {
            let r = recurs(t, called(t, num));
            if r && let Node::Call { recursion, .. } = t.at_mut(i) {
                *recursion = true;
            }
            r
        }
        Node::Enclose { of, st, .. } => {
            if st.mark2 {
                return false;
            }
            if st.mark1 {
                return true;
            }
            state(t, i).mark2 = true;
            let r = recurs(t, of);
            state(t, i).mark2 = false;
            r
        }
        n => kids(&n).into_iter().fold(false, |r, k| recurs(t, k) | r),
    }
}

/// `subexp_recursive_check_trav`: marks the groups that are recursive; is one in it called?
fn mark_recursion(t: &mut Tree, i: Id) -> bool {
    match t.at(i).clone() {
        Node::Enclose { of, st, .. } => {
            if !st.recursion && st.called {
                state(t, i).mark1 = true;
                if recurs(t, of) {
                    state(t, i).recursion = true;
                }
                state(t, i).mark1 = false;
            }
            mark_recursion(t, of) | st.called
        }
        Node::Quant { of, up, .. } => {
            let r = mark_recursion(t, of);
            if up == 0 && r && let Node::Quant { referred, .. } = t.at_mut(i) {
                *referred = true;
            }
            r
        }
        n => kids(&n).into_iter().fold(false, |r, k| mark_recursion(t, k) | r),
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Rec {
    None,
    Exists,
    Endless,
}

/// `subexp_inf_recursive_check`.  `head`: nothing was matched yet.
fn endless_at(t: &mut Tree, i: Id, mut head: bool) -> PResult<Rec> {
    Ok(match t.at(i).clone() {
        Node::List(v) => {
            let mut r = Rec::None;
            for k in v {
                match endless_at(t, k, head)? {
                    Rec::Endless => return Ok(Rec::Endless),
                    Rec::Exists => r = Rec::Exists,
                    Rec::None => {}
                }
                if head && min_len(t, k)? != 0 {
                    head = false;
                }
            }
            r
        }
        Node::Alt(v) => {
            let mut r = Rec::Exists;
            for k in v {
                match endless_at(t, k, head)? {
                    Rec::Endless => return Ok(Rec::Endless),
                    Rec::None => r = Rec::None,
                    Rec::Exists => {}
                }
            }
            r
        }
        Node::Quant { of, lo, .. } => {
            let r = endless_at(t, of, head)?;
            if r == Rec::Exists && lo == 0 { Rec::None } else { r }
        }
        Node::Anchor { of: Some(of), .. } => endless_at(t, of, head)?,
        Node::Call { num, .. } => endless_at(t, called(t, num), head)?,
        Node::Enclose { of, st, .. } => {
            if st.mark2 {
                Rec::None
            } else if st.mark1 {
                if head { Rec::Endless } else { Rec::Exists }
            } else {
                state(t, i).mark2 = true;
                let r = endless_at(t, of, head);
                state(t, i).mark2 = false;
                r?
            }
        }
        _ => Rec::None,
    })
}

fn endless(t: &mut Tree, i: Id) -> PResult<()> {
    if let Node::Enclose { of, st, .. } = *t.at(i) && st.recursion {
        state(t, i).mark1 = true;
        if endless_at(t, of, true)? != Rec::None {
            return fail("never ending recursion");
        }
        state(t, i).mark1 = false;
    }
    kids(t.at(i)).into_iter().try_for_each(|k| endless(t, k))
}

// ---------------------------------------------------------------- lengths

/// The fewest bytes it matches (`get_min_match_length`).
pub fn min_len(t: &mut Tree, i: Id) -> PResult<usize> {
    Ok(match t.at(i).clone() {
        Node::Backref { nums, recursion, varlen, .. } => {
            if recursion {
                return Ok(0);
            }
            let mut m = usize::MAX;
            for n in nums {
                if n >= t.mem.len() {
                    return fail(BACKREF);
                }
                let Some(g) = t.mem[n] else { return Ok(0) };
                m = m.min(min_len(t, g)?);
            }
            let m = if m == usize::MAX { 0 } else { m };
            if varlen { m.min(t.enc.min_len()) } else { m }
        }
        Node::Call { num, recursion, .. } => {
            let g = called(t, num);
            if recursion { state(t, g).min.unwrap_or(0) } else { min_len(t, g)? }
        }
        Node::List(v) => {
            let mut n: usize = 0;
            for k in v {
                n = n.saturating_add(min_len(t, k)?);
            }
            n
        }
        Node::Alt(v) => {
            let mut m = usize::MAX;
            for k in v {
                m = m.min(min_len(t, k)?);
            }
            m
        }
        Node::Str { s, .. } => s.len(),
        Node::Word { .. } | Node::Class(_) | Node::Any => 1,
        Node::Quant { of, lo, .. } if lo > 0 => min_len(t, of)?.saturating_mul(lo as usize),
        Node::Enclose { kind: Enclose::Absent, .. } => 0,
        Node::Enclose { of, kind: Enclose::Memory(_), st } => {
            if let Some(n) = st.min {
                return Ok(n);
            }
            if st.mark1 {
                return Ok(0);
            }
            state(t, i).mark1 = true;
            let n = min_len(t, of);
            state(t, i).mark1 = false;
            let n = n?;
            state(t, i).min = Some(n);
            n
        }
        Node::Enclose { of, .. } => min_len(t, of)?,
        _ => 0,
    })
}

enum Chars {
    Fixed(usize),
    Var,
    /// The alternatives at the top differ.
    TopAlt,
}

/// `get_char_length_tree1`
fn char_len(t: &mut Tree, i: Id, level: u32) -> Chars {
    use Chars::*;
    let level = level + 1;
    match t.at(i).clone() {
        Node::List(v) => {
            let mut n = 0usize;
            for k in v {
                match char_len(t, k, level) {
                    Fixed(x) => n = n.saturating_add(x),
                    o => return o,
                }
            }
            if n > i32::MAX as usize { Var } else { Fixed(n) }
        }
        Node::Alt(v) => {
            let mut first = None;
            let mut same = true;
            for k in v {
                match char_len(t, k, level) {
                    Fixed(x) => same &= *first.get_or_insert(x) == x,
                    o => return o,
                }
            }
            if same { Fixed(first.unwrap_or(0)) } else if level == 1 { TopAlt } else { Var }
        }
        Node::Str { s, .. } => Fixed(t.enc.count(&s)),
        Node::Quant { of, lo, up, .. } if lo == up => match char_len(t, of, level) {
            Fixed(x) if x.saturating_mul(lo as usize) <= i32::MAX as usize => Fixed(x * lo as usize),
            Fixed(_) => Var,
            o => o,
        },
        Node::Quant { .. } => Var,
        Node::Call { num, recursion, .. } => if recursion { Var } else { char_len(t, called(t, num), level) },
        Node::Word { .. } | Node::Class(_) | Node::Any => Fixed(1),
        Node::Enclose { kind: Enclose::Absent, .. } => Fixed(0),
        Node::Enclose { of, kind, st } => {
            if let Enclose::Memory(_) = kind {
                if let Some(n) = st.chars {
                    return Fixed(n);
                }
                let r = char_len(t, of, level);
                if let Fixed(n) = r {
                    state(t, i).chars = Some(n);
                }
                return r;
            }
            char_len(t, of, level)
        }
        Node::Anchor { .. } => Fixed(0),
        Node::Backref { .. } => Var,
    }
}

// ---------------------------------------------------------------- foldings

/// `ONIGENC_MBC_CASE_FOLD`: what the character at the start of `s` folds to, appended; its bytes.
pub fn fold_char(e: Enc, s: &[u8], out: &mut Vec<u8>) -> usize {
    if s[0] < 0x80 && e.ascii_compat() {
        out.push(s[0].to_ascii_lowercase());
        return 1;
    }
    let (c, n) = e.char_at(s).unwrap_or((0, 1));
    if c & RAW == 0 {
        if e.unicode() && let Some(f) = uni::folds().fold(c as u32) {
            f.all().iter().for_each(|&c| { let _ = e.encode(c, out); });
            return n;
        }
        if e.min_len() > 1 && c < 0x80 {
            let _ = e.encode((c as u8).to_ascii_lowercase() as u32, out);
            return n;
        }
    }
    out.extend_from_slice(&s[..n]);
    n
}

fn fold_str(e: Enc, s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        i += fold_char(e, &s[i..], &mut out);
    }
    out
}

/// Another writing of what is at some place: how many bytes it stands for, its characters.
struct Item {
    bytes: usize,
    codes: Codes,
}

/// `ONIGENC_GET_CASE_FOLD_CODES_BY_STR`
fn fold_items(e: Enc, s: &[u8]) -> Vec<Item> {
    let at = |i: usize| e.char_at(&s[i..]).map_or((0, 1), |(c, n)| ((c & !RAW) as u32, n));
    let (orig, len) = at(0);
    if !e.unicode() {
        let b = u8::try_from(orig).unwrap_or(0);
        let other = if b.is_ascii_alphabetic() { b ^ 0x20 } else { return Vec::new() };
        return vec![Item { bytes: len, codes: Codes::one(other as u32) }];
    }
    let t = uni::folds();
    let mut out = Vec::new();
    let mut one = |bytes: usize, c: u32| out.push(Item { bytes, codes: Codes::one(c) });
    let mut code = orig;
    match t.fold(orig) {
        Some(f) if f.n == 1 => {
            code = f.c[0];
            one(len, code);
            t.unfold(code).iter().filter(|&&c| c != orig).for_each(|&c| one(len, c));
        }
        Some(f) => {
            let cs: Vec<Vec<u32>> = f.all().iter().map(|&c| std::iter::once(c).chain(t.unfold(c).iter().copied()).collect()).collect();
            let mut items = Vec::new();
            for &a in &cs[0] {
                for &b in &cs[1] {
                    if cs.len() == 2 {
                        items.push(Codes { n: 2, c: [a, b, 0] });
                    } else {
                        items.extend(cs[2].iter().map(|&c| Codes { n: 3, c: [a, b, c] }));
                    }
                }
            }
            let same = if cs.len() == 2 { t.unfold2(f.all()) } else { t.unfold3(f.all()) };
            items.extend(same.iter().filter(|&&c| c != orig).map(|&c| Codes::one(c)));
            out.extend(items.into_iter().map(|codes| Item { bytes: len, codes }));
            // (no character that folds to several starts another such)
            return out;
        }
        None => t.unfold(orig).iter().for_each(|&c| one(len, c)),
    }
    let mut codes = [code, 0, 0];
    let mut end = len;
    for k in 1..3 {
        if end >= s.len() {
            break;
        }
        let (c, n) = at(end);
        codes[k] = t.fold(c).filter(|f| f.n == 1).map_or(c, |f| f.c[0]);
        end += n;
        let to = if k == 1 { t.unfold2(&codes[..2]) } else { t.unfold3(&codes) };
        to.iter().for_each(|&c| one(end, c));
    }
    out
}

/// `expand_case_fold_string`: the string `i`, in any case.
fn expand_str(t: &mut Tree, i: Id, in_behind: bool) {
    let Node::Str { s, fold: false, .. } = t.at(i).clone() else { return };
    if s.is_empty() {
        return;
    }
    let e = t.enc;
    // The nodes so far; where the next go: `None` is the string itself, or the last list opened.
    let mut lists: Vec<Vec<Id>> = vec![Vec::new()];
    // What closes each inner list: the alternatives after it.
    let mut rest_alts: Vec<Vec<Id>> = Vec::new();
    let mut run: Vec<u8> = Vec::new();
    let mut alts = 1;
    let mut p = 0;
    let folded = |t: &mut Tree, s: &[u8]| { let s = fold_str(e, s); t.add_node(Node::Str { s, raw: false, fold: true }) };
    let text = |t: &mut Tree, s: Vec<u8>| t.add_node(Node::Str { s, raw: false, fold: false });
    while p < s.len() {
        let items = fold_items(e, &s[p..]);
        let len = e.step(&s[p..]);
        let bytes_of = |c: &Codes| { let mut b = Vec::new(); c.all().iter().for_each(|&c| { let _ = e.encode(c, &mut b); }); b };
        let var = items.iter().any(|x| x.bytes != len || x.codes.n != 1 || bytes_of(&x.codes).len() != len);
        if !var || in_behind {
            run.extend_from_slice(&s[p..p + len]);
            p += len;
            continue;
        }
        alts *= items.len() + 1;
        if alts > 8 {
            break;
        }
        if !run.is_empty() {
            let n = folded(t, &std::mem::take(&mut run));
            lists.last_mut().unwrap().push(n);
        }
        let mut same = vec![text(t, s[p..p + len].to_vec())];
        let mut other = Vec::new();
        for x in &items {
            let n = text(t, bytes_of(&x.codes));
            if x.bytes == len {
                same.push(n);
            } else if p + x.bytes < s.len() {
                let rem = folded(t, &s[p + x.bytes..]);
                other.push(t.add_node(Node::List(vec![n, rem])));
            } else {
                other.push(n);
            }
        }
        let alt = t.add_node(Node::Alt(same));
        if other.is_empty() {
            lists.last_mut().unwrap().push(alt);
        } else {
            // One of them takes characters after this: what follows is in the other alternative.
            lists.push(vec![alt]);
            rest_alts.push(other);
        }
        p += len;
    }
    if !run.is_empty() {
        let n = folded(t, &run);
        lists.last_mut().unwrap().push(n);
    }
    if p < s.len() {
        let n = folded(t, &s[p..]);
        lists.last_mut().unwrap().push(n);
    }
    while let Some(other) = rest_alts.pop() {
        let inner = lists.pop().unwrap();
        let first = t.add_node(Node::List(inner));
        let mut v = vec![first];
        v.extend(other);
        let alt = t.add_node(Node::Alt(v));
        lists.last_mut().unwrap().push(alt);
    }
    let top = lists.pop().unwrap();
    let n = if top.len() == 1 { t.at(top[0]).clone() } else { Node::List(top) };
    *t.at_mut(i) = n;
}

// ---------------------------------------------------------------- the pass over it all

/// What a repeat of it has to look at (`quantifiers_memory_node_info`).
fn empty_info(t: &Tree, i: Id) -> Empty {
    match t.at(i) {
        Node::Call { recursion: true, .. } => Empty::Rec,
        Node::Call { num, .. } => empty_info(t, called(t, *num)),
        Node::Quant { up: 0, .. } | Node::Anchor { .. } => Empty::Yes,
        Node::Enclose { kind: Enclose::Memory(_), .. } => Empty::Mem,
        n => kids(n).into_iter().fold(Empty::Yes, |r, k| { let x = empty_info(t, k); if x > r { x } else { r } }),
    }
}

/// Only what a look-behind may have (`check_type_tree`).
fn behind_ok(t: &Tree, i: Id, not: bool) -> bool {
    let ok = match t.at(i) {
        Node::Backref { .. } => false,
        Node::Enclose { kind, .. } => match kind {
            Enclose::Option(_) => true,
            Enclose::Memory(_) => !not,
            _ => false,
        },
        Node::Anchor { kind, .. } => !matches!(kind, Anchor::EndBuf | Anchor::SemiEndBuf | Anchor::Ahead | Anchor::AheadNot),
        _ => true,
    };
    ok && kids(t.at(i)).into_iter().all(|k| behind_ok(t, k, not))
}

/// `setup_tree`.  `opt`: the options here; `st`: what it is in (`IN_*`).
fn pass(t: &mut Tree, i: Id, opt: u32, st: u32, m: &mut Mem) -> PResult<()> {
    match t.at(i).clone() {
        Node::List(v) => {
            for (n, &k) in v.iter().enumerate() {
                pass(t, k, opt, st, m)?;
                if n > 0 {
                    next_setup(t, v[n - 1], k, opt, st);
                }
            }
        }
        Node::Alt(v) => {
            for k in v {
                pass(t, k, opt, st | IN_ALT, m)?;
            }
        }
        Node::Str { raw: false, .. } if opt & IGNORECASE != 0 => expand_str(t, i, st & IN_LOOK_BEHIND != 0),
        Node::Backref { nums, level, .. } => {
            for n in nums {
                if n >= t.mem.len() {
                    return fail(BACKREF);
                }
                m.start[n] = true;
                m.end[n] |= level.is_some();
            }
        }
        Node::Quant { of, lo, up, .. } => {
            let mut info = Empty::No;
            if up >= 1 && min_len(t, of)? == 0 {
                info = empty_info(t, of);
            }
            if let Node::Quant { empty, in_repeat, .. } = t.at_mut(i) {
                *empty = info;
                *in_repeat |= st & IN_REPEAT != 0;
            }
            pass(t, of, opt, st | IN_REPEAT | if lo != up { IN_VAR_REPEAT } else { 0 }, m)?;
            // A string that is repeated is written out, up to 100 bytes.
            if let Node::Str { s, raw, fold } = t.at(of).clone() && lo > 1 {
                let mut n = 1;
                while n < lo as usize && (n + 1) * s.len() <= 100 {
                    n += 1;
                }
                let long = Node::Str { s: s.repeat(n), raw, fold };
                if up == INF || n < up as usize {
                    let Node::Quant { lo, up, .. } = t.at_mut(i) else { unreachable!() };
                    *lo -= n as u32;
                    if *up != INF {
                        *up -= n as u32;
                    }
                    let q = t.at(i).clone();
                    let (a, b) = (t.add_node(long), t.add_node(q));
                    *t.at_mut(i) = Node::List(vec![a, b]);
                } else {
                    *t.at_mut(i) = long;
                }
            }
        }
        Node::Enclose { of, kind, st: s } => match kind {
            Enclose::Option(o) => pass(t, of, o, st, m)?,
            Enclose::Memory(g) => {
                if st & (IN_ALT | IN_NOT | IN_VAR_REPEAT | IN_CALL) != 0 {
                    m.start[g] = true;
                }
                if st & IN_REC_CALL != 0 {
                    state(t, i).recursion = true;
                }
                pass(t, of, opt, st | if s.called { IN_CALL } else { 0 } | if s.recursion { IN_REC_CALL } else { 0 }, m)?;
            }
            Enclose::Atomic => pass(t, of, opt, st | IN_ATOMIC, m)?,
            Enclose::Condition(n, named) => {
                if !named && t.num_named > 0 {
                    return fail(NUMBERED);
                }
                if n >= t.mem.len() {
                    return fail(BACKREF);
                }
                pass(t, of, opt, st, m)?;
            }
            Enclose::Absent => pass(t, of, opt, st, m)?,
        },
        Node::Anchor { kind, of: Some(of), .. } => match kind {
            Anchor::Ahead => pass(t, of, opt, st | IN_ATOMIC, m)?,
            Anchor::AheadNot => pass(t, of, opt, st | IN_NOT | IN_ATOMIC, m)?,
            _ => {
                let not = kind == Anchor::BehindNot;
                if !behind_ok(t, of, not) {
                    return fail(LOOK_BEHIND);
                }
                pass(t, of, opt, st | IN_LOOK_BEHIND | if not { IN_NOT } else { 0 }, m)?;
                match char_len(t, of, 0) {
                    Chars::Fixed(n) => {
                        if let Node::Anchor { chars, .. } = t.at_mut(i) {
                            *chars = n as i32;
                        }
                    }
                    Chars::Var => return fail(LOOK_BEHIND),
                    // (?<=A|B) is (?<=A)|(?<=B), (?<!A|B) is (?<!A)(?<!B)
                    Chars::TopAlt => {
                        let Node::Alt(v) = t.at(of).clone() else { unreachable!() };
                        let mut out = Vec::new();
                        for k in v {
                            // (Onigmo gets the length when it compiles)
                            let Chars::Fixed(n) = char_len(t, k, 0) else { return fail(LOOK_BEHIND) };
                            out.push(t.add_node(Node::Anchor { kind, of: Some(k), chars: n as i32 }));
                        }
                        *t.at_mut(i) = if not { Node::List(out) } else { Node::Alt(out) };
                    }
                }
            }
        },
        _ => {}
    }
    Ok(())
}

/// `next_setup`: `i` is followed by `next`.
fn next_setup(t: &mut Tree, mut i: Id, next: Id, opt: u32, st: u32) {
    while let Node::Enclose { of, kind: Enclose::Memory(_), st } = t.at(i) && !st.called {
        i = *of;
    }
    let Node::Quant { of, lo, up: INF, greedy: true, .. } = *t.at(i) else { return };
    if let Some(n) = head(t, next, true, opt) && let Node::Str { s, .. } = t.at(n) && s[0] != 0 {
        let b = s[0];
        if let Node::Quant { next, .. } = t.at_mut(i) {
            *next = Some(b);
        }
    }
    // a*b is (?>a*)b
    if lo <= 1 && st & IN_ATOMIC == 0 && matches!(t.at(of), Node::Str { .. } | Node::Class(_) | Node::Word { .. } | Node::Any | Node::Backref { .. })
        && let (Some(x), Some(y)) = (head(t, of, false, opt), head(t, next, false, opt))
        && excludes(t, x, y)
    {
        let q = t.at(i).clone();
        let q = t.add_node(q);
        *t.at_mut(i) = Node::Enclose { of: q, kind: Enclose::Atomic, st: State::default() };
    }
}

/// The node of the character it starts with (`get_head_value_node`).  `exact`: a string only.
fn head(t: &Tree, i: Id, exact: bool, opt: u32) -> Option<Id> {
    match t.at(i) {
        Node::Word { .. } | Node::Class(_) => (!exact).then_some(i),
        Node::List(v) => head(t, v[0], exact, opt),
        Node::Str { s, raw, .. } => (!s.is_empty() && (!exact || *raw || opt & IGNORECASE == 0)).then_some(i),
        Node::Quant { of, lo, .. } if *lo > 0 => head(t, *of, exact, opt),
        Node::Enclose { kind: Enclose::Option(o), of, .. } => head(t, *of, exact, *o),
        // (what a condition has is two alternatives)
        Node::Enclose { kind: Enclose::Memory(_) | Enclose::Atomic, of, .. } => head(t, *of, exact, opt),
        Node::Anchor { kind: Anchor::Ahead, of: Some(of), .. } => head(t, *of, exact, opt),
        _ => None,
    }
}

/// No character is matched by both (`is_not_included`): false if that is not seen.
fn excludes(t: &Tree, x: Id, y: Id) -> bool {
    use super::class::is_ctype;
    let e = t.enc;
    let first = |s: &[u8]| e.char_at(s).map_or(0, |c| (c.0 & !RAW) as u32);
    let word = |c: u32, ascii: bool| if ascii { c < 0x80 && is_ctype(e, c, uni::WORD) } else { is_ctype(e, c, uni::WORD) };
    match (t.at(x), t.at(y)) {
        (Node::Word { not: a, ascii: b }, Node::Word { not: c, ascii: d }) => a != c && b == d,
        (Node::Word { not, ascii }, Node::Class(c)) | (Node::Class(c), Node::Word { not, ascii }) => {
            if !not {
                return c.mb.is_none() && !c.not && (0..256).all(|i| !c.at(i) || !word(i, *ascii));
            }
            c.mb.is_none() && (0..256).all(|i| word(i, *ascii) || c.at(i) == c.not)
        }
        (Node::Class(a), Node::Class(b)) => (0..256).all(|i| a.at(i) == a.not || b.at(i) == b.not) && (a.mb.is_none() && !a.not || b.mb.is_none() && !b.not),
        // (a string in any case: Onigmo compares the folded one with a `\w` or a class as it is)
        (Node::Str { s, fold: false, .. }, Node::Word { not, ascii }) | (Node::Word { not, ascii }, Node::Str { s, fold: false, .. }) => !s.is_empty() && word(first(s), *ascii) == *not,
        (Node::Str { s, fold: false, .. }, Node::Class(c)) | (Node::Class(c), Node::Str { s, fold: false, .. }) => !s.is_empty() && !c.has(e, first(s)),
        (Node::Str { s: a, fold: false, .. }, Node::Str { s: b, fold: false, .. }) => a.iter().zip(b).any(|(x, y)| x != y),
        _ => false,
    }
}
