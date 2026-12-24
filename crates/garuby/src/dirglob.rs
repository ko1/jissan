//! `File.fnmatch` and `Dir.glob` (docs/io.md 8), after CRuby's dir.c: `*` goes back to the last one only, so no pattern
//! takes exponential time, and what a `?` or `[` stands for is a character.  dirext.rb and fileext.rb call them.

use crate::enc::Enc;
use crate::value::{ClassId, Value};
use crate::vm::{Result, Vm, err};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;

pub const NOESCAPE: i64 = 1;
pub const PATHNAME: i64 = 2;
pub const DOTMATCH: i64 = 4;
pub const CASEFOLD: i64 = 8;
pub const EXTGLOB: i64 = 16;
/// (ours) `Dir.glob(sort: false)`; `.` was given already (CRuby's FNM_GLOB_SKIPDOT).
const NOSORT: i64 = 1 << 20;
const SKIPDOT: i64 = 1 << 21;

/// The character at the start of `s`: its number, in upper case; its bytes.
fn upper(enc: Enc, s: &[u8]) -> Option<u64> {
    let (c, _) = enc.char_at(s)?;
    let c = c as u64;
    Some(if (97..=122).contains(&c) { c - 32 } else { c })
}

fn width(enc: Enc, s: &[u8]) -> usize { if s.is_empty() { 0 } else { enc.step(s).max(1) } }

/// `p` past a backslash that quotes.
fn unescape(p: &[u8], flags: i64) -> &[u8] { if flags & NOESCAPE == 0 && p.first() == Some(&b'\\') { &p[1..] } else { p } }

/// The rest of the pattern after the `[..]` whose inside is `p`, if the character at `s` is one of it.
fn bracket<'p>(mut p: &'p [u8], s: &[u8], flags: i64, enc: Enc) -> Option<&'p [u8]> {
    let nocase = flags & CASEFOLD != 0;
    let (mut ok, mut not) = (false, false);
    if matches!(p.first()?, b'!' | b'^') {
        not = true;
        p = &p[1..];
    }
    if p.first() == Some(&b']') {
        ok = s.first() == Some(&b']');
        p = &p[1..];
    }
    let quote = |t: &'p [u8]| if flags & NOESCAPE == 0 && t.first() == Some(&b'\\') { &t[1..] } else { t };
    while *p.first()? != b']' {
        let t1 = quote(p);
        let r = width(enc, t1);
        if r == 0 {
            return None;
        }
        p = &t1[r..];
        if p.is_empty() {
            return None;
        }
        let num = |t: &[u8]| if nocase { upper(enc, t) } else { enc.char_at(t).map(|c| c.0 as u64) };
        if p[0] == b'-' && p.get(1).is_none_or(|&c| c != b']') {
            let t2 = quote(&p[1..]);
            let r2 = width(enc, t2);
            if r2 == 0 {
                return None;
            }
            p = &t2[r2..];
            if ok {
                continue;
            }
            if s.starts_with(&t1[..r]) || s.starts_with(&t2[..r2]) {
                ok = true;
                continue;
            }
            let c = num(s);
            ok = c.is_some() && num(t1) <= c && c <= num(t2);
        } else if !ok {
            ok = s.starts_with(&t1[..r]) || nocase && num(s).is_some() && num(s) == num(t1);
        }
    }
    (ok != not).then(|| &p[1..])
}

/// One part of a path (or, without `PATHNAME`, all of it): the rest of the pattern and of the string where it ended.
fn part<'p, 's>(mut p: &'p [u8], mut s: &'s [u8], flags: i64, enc: Enc) -> (bool, &'p [u8], &'s [u8]) {
    let pathname = flags & PATHNAME != 0;
    let end = |x: &[u8]| x.is_empty() || pathname && x[0] == b'/';
    let mut back: Option<(&'p [u8], &'s [u8])> = None;
    if flags & DOTMATCH == 0 && s.first() == Some(&b'.') && unescape(p, flags).first() != Some(&b'.') {
        return (false, p, s);
    }
    loop {
        let went = match p.first() {
            Some(b'*') => {
                while p.first() == Some(&b'*') {
                    p = &p[1..];
                }
                if end(unescape(p, flags)) {
                    return (true, unescape(p, flags), s);
                }
                if end(s) {
                    return (false, p, s);
                }
                back = Some((p, s));
                continue;
            }
            Some(b'?') => {
                if end(s) {
                    return (false, p, s);
                }
                p = &p[1..];
                s = &s[width(enc, s)..];
                true
            }
            Some(b'[') => {
                if end(s) {
                    return (false, p, s);
                }
                match bracket(&p[1..], s, flags, enc) {
                    Some(t) => {
                        p = t;
                        s = &s[width(enc, s)..];
                        true
                    }
                    None => false,
                }
            }
            _ => {
                p = unescape(p, flags);
                if end(s) {
                    return (end(p), p, s);
                }
                match if end(p) { None } else { enc.precise_len(p) } {
                    Some(r) if s.starts_with(&p[..r]) => {
                        p = &p[r..];
                        s = &s[r..];
                        true
                    }
                    Some(r) if flags & CASEFOLD != 0 && upper(enc, p).is_some() && upper(enc, p) == upper(enc, s) => {
                        p = &p[r..];
                        s = &s[width(enc, s)..];
                        true
                    }
                    _ => false,
                }
            }
        };
        if !went {
            // The last `*` takes a character more.
            let Some((bp, bs)) = back else { return (false, p, s) };
            let bs = &bs[width(enc, bs)..];
            back = Some((bp, bs));
            (p, s) = (bp, bs);
        }
    }
}

fn matches(pat: &[u8], string: &[u8], flags: i64, enc: Enc) -> bool {
    if flags & PATHNAME == 0 {
        return part(pat, string, flags, enc).0;
    }
    let (mut p, mut s) = (pat, string);
    let mut back: Option<(&[u8], &[u8])> = None;
    let slash = |x: &[u8]| x.iter().position(|&c| c == b'/').unwrap_or(x.len());
    loop {
        if p.starts_with(b"**/") {
            while p.starts_with(b"**/") {
                p = &p[3..];
            }
            back = Some((p, s));
        }
        let (ok, rp, rs) = part(p, s, flags, enc);
        if ok {
            (p, s) = (rp, &rs[slash(rs)..]);
            if !p.is_empty() && !s.is_empty() {
                (p, s) = (&p[1..], &s[1..]);
                continue;
            }
            if p.is_empty() && s.is_empty() {
                return true;
            }
        }
        // The last `**/` takes a directory more.
        match back {
            Some((bp, bs)) if flags & DOTMATCH != 0 || bs.first() != Some(&b'.') => {
                let i = slash(bs);
                if i == bs.len() {
                    return false;
                }
                back = Some((bp, &bs[i + 1..]));
                (p, s) = (bp, &bs[i + 1..]);
            }
            _ => return false,
        }
    }
}

/// `File.fnmatch(pat, s, flags)`.
pub fn fnmatch(pat: &[u8], s: &[u8], flags: i64, enc: Enc) -> bool {
    if flags & EXTGLOB == 0 {
        return matches(pat, s, flags, enc);
    }
    let mut hit = false;
    braces(pat, flags, enc, &mut |p| {
        hit = hit || matches(p, s, flags, enc);
        !hit
    });
    hit
}

/// Each of what `{a,b}` in `p` stands for (nested too), until `f` says false.  A brace without the other: nothing.
fn braces(p: &[u8], flags: i64, enc: Enc, f: &mut dyn FnMut(&[u8]) -> bool) -> bool {
    let escape = flags & NOESCAPE == 0;
    let (mut left, mut right, mut nest) = (None, None, 0);
    let mut i = 0;
    while i < p.len() {
        match p[i] {
            b'{' => {
                if nest == 0 {
                    left = Some(i);
                }
                nest += 1;
            }
            b'}' if left.is_some() => {
                nest -= 1;
                if nest == 0 {
                    right = Some(i);
                    break;
                }
            }
            b'\\' if escape => i += 1,
            _ => {}
        }
        if i < p.len() {
            i += width(enc, &p[i..]);
        }
    }
    match (left, right) {
        (None, _) => f(p),
        (Some(l), Some(r)) => {
            let mut at = l;
            while at < r {
                let from = at + 1;
                (at, nest) = (from, 0);
                while at < r && !(p[at] == b',' && nest == 0) {
                    match p[at] {
                        b'{' => nest += 1,
                        b'}' => nest -= 1,
                        b'\\' if escape => at += 1,
                        _ => {}
                    }
                    if at < r {
                        at += width(enc, &p[at..]);
                    }
                }
                let at_end = at.min(r);
                if !braces(&[&p[..l], &p[from..at_end], &p[r + 1..]].concat(), flags, enc, f) {
                    return false;
                }
            }
            true
        }
        _ => true,
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Piece {
    /// No magic in it.
    Plain(Vec<u8>),
    /// It has a `{`.
    Brace(Vec<u8>),
    Magic(Vec<u8>),
    /// `**/` (true: `***/`, through symbolic links too).
    Recursive(bool),
    /// The end: anything, or a directory only.
    All,
    Dir,
}

/// Where the part of the pattern ends: a slash not in `[..]` or `{..}`.
fn part_end(p: &[u8], flags: i64, enc: Enc) -> usize {
    let escape = flags & NOESCAPE == 0;
    let (mut open, mut i) = (false, 0);
    while i < p.len() {
        match p[i] {
            b'[' => {
                open = true;
                if p.get(i + 1) == Some(&b']') {
                    i += 1;
                }
            }
            b']' => open = false,
            b'{' => open = true,
            b'}' => open = false,
            b'/' if !open => return i,
            b'\\' if escape => i += 1,
            _ => {}
        }
        if i < p.len() {
            i += width(enc, &p[i..]);
        }
    }
    p.len()
}

fn recursive_len(p: &[u8]) -> usize { if p.starts_with(b"***/") { 4 } else if p.starts_with(b"**/") { 3 } else { 0 } }

fn pieces(mut p: &[u8], flags: i64, enc: Enc) -> Vec<Piece> {
    let mut v = Vec::new();
    let mut slash = false;
    while !p.is_empty() {
        let (start, mut follow) = (p.len(), false);
        while let n @ 1.. = recursive_len(p) {
            follow |= n == 4;
            p = &p[n..];
            while p.first() == Some(&b'/') {
                p = &p[1..];
            }
        }
        if p.len() != start {
            v.push(Piece::Recursive(follow));
            slash = true;
            continue;
        }
        let n = part_end(p, flags, enc);
        v.push(piece(&p[..n], flags, enc));
        slash = n < p.len();
        p = &p[(n + 1).min(p.len())..];
    }
    v.push(if slash { Piece::Dir } else { Piece::All });
    v
}

fn piece(p: &[u8], flags: i64, enc: Enc) -> Piece {
    let (mut magic, mut i) = (false, 0);
    while i < p.len() {
        match p[i] {
            b'{' => return Piece::Brace(p.to_vec()),
            b'*' | b'?' | b'[' => magic = true,
            b'\\' if flags & NOESCAPE == 0 => i += 1,
            _ => {}
        }
        if i < p.len() {
            i += width(enc, &p[i..]);
        }
    }
    if magic { Piece::Magic(p.to_vec()) } else { Piece::Plain(p.to_vec()) }
}

fn without_backslashes(p: &[u8], flags: i64) -> Vec<u8> {
    let (mut v, mut i) = (Vec::new(), 0);
    while i < p.len() {
        if p[i] == b'\\' && flags & NOESCAPE == 0 {
            i += 1;
            if i == p.len() {
                break;
            }
        }
        v.push(p[i]);
        i += 1;
    }
    v
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Unknown,
    None,
    Dir,
    Link,
    Other,
}

fn kind_of(m: std::io::Result<std::fs::FileType>) -> Kind {
    match m {
        Ok(t) if t.is_dir() => Kind::Dir,
        Ok(t) if t.is_symlink() => Kind::Link,
        Ok(_) => Kind::Other,
        Err(_) => Kind::None,
    }
}

/// The directories on the way, by device and inode: `***/` stops at one that it is in.
struct Above<'a> {
    id: (u64, u64),
    up: Option<&'a Above<'a>>,
}

struct Glob<'a> {
    enc: Enc,
    /// The length of `base` in the paths.
    base: usize,
    out: &'a mut Vec<Vec<u8>>,
}

fn os(p: &[u8]) -> &std::ffi::OsStr { std::ffi::OsStr::from_bytes(if p.is_empty() { b"." } else { p }) }

fn join(path: &[u8], slash: bool, name: &[u8]) -> Vec<u8> { [path, if slash { &b"/"[..] } else { b"" }, name].concat() }

/// A pattern where it goes on: its pieces from an index on.
type Rest<'p> = &'p [Piece];

impl Glob<'_> {
    /// What is given for a path: what comes after the base.
    fn shown<'p>(&self, path: &'p [u8]) -> &'p [u8] {
        let p = &path[self.base..];
        if self.base > 0 && p.first() == Some(&b'/') { &p[1..] } else { p }
    }

    /// CRuby's glob_helper: the patterns `beg` go on at `path`; `slash`: one goes between it and a name.
    fn walk(&mut self, path: &[u8], slash: bool, kind: Kind, beg: &[Rest], above: Option<&Above>, flags: i64) {
        let (mut plain, mut magical, mut recursive, mut all, mut dir, mut follow) = (false, false, false, false, false, false);
        let mut brace = false;
        for p in beg {
            let mut p = *p;
            let mut rec = false;
            if let Piece::Recursive(f) = p[0] {
                (recursive, rec) = (true, true);
                follow |= f;
                p = &p[1..];
            }
            match &p[0] {
                Piece::Plain(_) => plain = true,
                Piece::Brace(s) if !rec || s.contains(&b'/') => brace = true,
                Piece::Brace(_) => {}
                Piece::Magic(_) => magical = true,
                Piece::All => all = true,
                Piece::Dir => dir = true,
                Piece::Recursive(_) => unreachable!("they are folded"),
            }
        }
        if brace {
            // The first pattern's text again, for each of what its braces stand for.
            for p in beg {
                let (text, enc) = (text_of(p), self.enc);
                let mut lists = Vec::new();
                braces(&text, flags, enc, &mut |t| {
                    lists.push(pieces(t, flags, enc));
                    true
                });
                for l in &lists {
                    self.walk(path, slash, kind, &[l], above, flags);
                }
            }
            return;
        }
        let mut kind = kind;
        if !path.is_empty() {
            if all && kind == Kind::Unknown {
                kind = kind_of(std::fs::symlink_metadata(os(path)).map(|m| m.file_type()));
            }
            if dir && matches!(kind, Kind::Unknown | Kind::Link) {
                kind = kind_of(std::fs::metadata(os(path)).map(|m| m.file_type()));
            }
            if all && kind != Kind::None {
                self.out.push(self.shown(path).to_vec());
            }
            if dir && kind == Kind::Dir {
                self.out.push(join(self.shown(path), slash, b""));
            }
        }
        if kind == Kind::None {
            return;
        }
        let here;
        let mut above = above;
        if (follow || above.is_some()) && (magical || recursive || plain) {
            match std::fs::metadata(os(path)) {
                Ok(m) if m.is_dir() => here = Above { id: (m.dev(), m.ino()), up: above },
                _ => return,
            }
            above = Some(&here);
        }
        if magical || recursive {
            let Ok(d) = std::fs::read_dir(os(path)) else { return };
            let mut names: Vec<(Vec<u8>, Kind)> = d.flatten().map(|e| (e.file_name().as_bytes().to_vec(), kind_of(e.file_type()))).collect();
            names.push((b".".to_vec(), Kind::Dir));
            if flags & NOSORT == 0 {
                names.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            }
            let skip = flags & SKIPDOT != 0;
            let flags = flags | SKIPDOT;
            for (name, kind) in names {
                let mut dots = (name[0] == b'.') as u32;
                if name == b"." {
                    if recursive && flags & DOTMATCH == 0 || skip {
                        continue;
                    }
                    dots = 2;
                }
                let to = join(path, slash, &name);
                let seen = dots < if flags & DOTMATCH != 0 { 2 } else { 1 };
                let (mut link_dir, mut cycle) = (false, false);
                if follow && kind == Kind::Link && seen && let Ok(m) = std::fs::metadata(os(&to)) && m.is_dir() {
                    link_dir = true;
                    let mut a = above;
                    while let Some(x) = a {
                        cycle |= x.id == (m.dev(), m.ino());
                        a = x.up;
                    }
                }
                let mut next: Vec<Rest> = Vec::new();
                for p in beg {
                    let mut p = *p;
                    if let Piece::Recursive(f) = p[0] {
                        if kind == Kind::Dir {
                            if seen {
                                next.push(p);
                            }
                        } else if f && link_dir {
                            if !cycle {
                                next.push(p);
                            } else if p[1] == Piece::Dir {
                                next.push(&p[1..]);
                            }
                        }
                        p = &p[1..];
                    }
                    let hit = match &p[0] {
                        Piece::Brace(s) => fnmatch(s, &name, flags & (NOESCAPE | DOTMATCH | CASEFOLD) | EXTGLOB, self.enc),
                        Piece::Plain(s) | Piece::Magic(s) => matches(s, &name, flags & (NOESCAPE | DOTMATCH | CASEFOLD), self.enc),
                        _ => false,
                    };
                    if hit {
                        next.push(&p[1..]);
                    }
                }
                // (CRuby goes on with no pattern as well, which gives nothing)
                if !next.is_empty() {
                    self.walk(&to, true, kind, &next, above, flags);
                }
            }
        } else if plain {
            let mut left: Vec<Option<Rest>> = beg.iter().map(|p| matches!(p[0], Piece::Plain(_)).then_some(*p)).collect();
            for i in 0..left.len() {
                let Some(p) = left[i].take() else { continue };
                let Piece::Plain(s) = &p[0] else { unreachable!("filtered") };
                let name = without_backslashes(s, flags);
                let mut next = vec![&p[1..]];
                for o in &mut left[i + 1..] {
                    if let Some(q) = o
                        && let Piece::Plain(t) = &q[0]
                        && matches(t, &name, flags & (NOESCAPE | DOTMATCH | CASEFOLD), self.enc)
                    {
                        next.push(&q[1..]);
                        *o = None;
                    }
                }
                self.walk(&join(path, slash, &name), true, Kind::Unknown, &next, above, flags);
            }
        }
    }
}

/// The pattern that the pieces are of.
fn text_of(p: &[Piece]) -> Vec<u8> {
    let mut t: Vec<u8> = Vec::new();
    for (i, x) in p.iter().enumerate() {
        match x {
            Piece::Recursive(f) => t.extend_from_slice(if *f { b"***/" } else { b"**/" }),
            Piece::Plain(s) | Piece::Brace(s) | Piece::Magic(s) => {
                t.extend_from_slice(s);
                if p[i + 1] != Piece::All {
                    t.push(b'/');
                }
            }
            Piece::All | Piece::Dir => {}
        }
    }
    t
}

/// `Dir.glob(pattern, flags, base:)` of one pattern.
pub fn glob(pattern: &[u8], flags: i64, base: &[u8], enc: Enc, out: &mut Vec<Vec<u8>>) {
    if pattern.first() == Some(&b'{') {
        braces(pattern, flags, enc, &mut |p| {
            if p != pattern {
                glob(p, flags, base, enc, out);
            }
            true
        });
        return;
    }
    let root = pattern.first() == Some(&b'/');
    let list = pieces(&pattern[root as usize..], flags, enc);
    if root {
        Glob { enc, base: 0, out }.walk(b"/", false, Kind::Unknown, &[&list], None, flags);
    } else {
        Glob { enc, base: base.len(), out }.walk(base, !base.is_empty(), Kind::Unknown, &[&list], None, flags);
    }
}

pub fn define(vm: &mut Vm) {
    // __fnmatch(pattern, string, flags)
    vm.def_private(ClassId::KERNEL, "__fnmatch", 3, |vm, a| {
        let (p, s) = (vm.bytes_arg(&a, 0)?, vm.bytes_arg(&a, 1)?);
        let f = vm.arg(&a, 2);
        if !f.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        // (of strings to NUL, as in C)
        let cut = |b: &[u8]| b.iter().position(|&c| c == 0).unwrap_or(b.len());
        let e = vm.str(vm.arg(&a, 0)).map_or(Enc::UTF8, |s| s.enc());
        Ok(Value::bool(fnmatch(&p[..cut(&p)], &s[..cut(&s)], f.as_fixnum(), e)))
    });
    // __dir_glob(pattern, flags, base, sort): the matches (not yet joined across patterns).
    vm.def_private(ClassId::KERNEL, "__dir_glob", 4, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        let f = vm.arg(&a, 1);
        let base = if vm.arg(&a, 2) == Value::NIL { Vec::new() } else { vm.bytes_arg(&a, 2)? };
        if !f.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        let e = vm.str(vm.arg(&a, 0)).map_or(Enc::UTF8, |s| s.enc());
        let e = if e == Enc::US_ASCII { vm.default_external() } else { e };
        let flags = f.as_fixnum() & (NOESCAPE | DOTMATCH) | if vm.arg(&a, 3).truthy() { 0 } else { NOSORT };
        let mut found = Vec::new();
        glob(&p, flags, &base, e, &mut found);
        build_strings(vm, found, e)
    });
}

/// An Array of Strings; each String is a root while the next is allocated.
pub(crate) fn build_strings(vm: &mut Vm, items: Vec<Vec<u8>>, e: Enc) -> Result {
    let mark = vm.ec.roots.len();
    for n in items {
        let v = vm.new_str(n, e);
        vm.push_root(v);
    }
    let elems: Vec<Value> = vm.ec.roots[mark..].to_vec();
    let arr = vm.new_array(elems);
    vm.ec.roots.truncate(mark);
    Ok(arr)
}
