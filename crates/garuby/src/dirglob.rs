//! `File.fnmatch` and `Dir.glob` (docs/io.md): pure Rust over bytes; dirext.rb and fileext.rb call
//! them through `__fnmatch` and `__dir_glob`.

use crate::value::{ClassId, Value};
use crate::vm::{Result, Vm, err};
use std::os::unix::ffi::OsStrExt;

pub const NOESCAPE: i64 = 1;
pub const PATHNAME: i64 = 2;
pub const DOTMATCH: i64 = 4;
pub const CASEFOLD: i64 = 8;
pub const EXTGLOB: i64 = 16;

fn fold(c: u8, flags: i64) -> u8 { if flags & CASEFOLD != 0 { c.to_ascii_lowercase() } else { c } }

/// `[...]` at `p[0] == '['`: Some((matched, length of the class)) or None if it is not closed (then `[` is a plain byte).
fn class(p: &[u8], c: u8, flags: i64) -> Option<(bool, usize)> {
    let mut i = 1;
    let neg = matches!(p.get(i), Some(b'!' | b'^'));
    if neg {
        i += 1;
    }
    let mut hit = false;
    let mut first = true;
    loop {
        let &b = p.get(i)?;
        if b == b']' && !first {
            return Some((hit != neg, i + 1));
        }
        first = false;
        let mut lo = b;
        i += 1;
        if lo == b'\\' && flags & NOESCAPE == 0 {
            lo = *p.get(i)?;
            i += 1;
        }
        let mut hi = lo;
        if p.get(i) == Some(&b'-') && p.get(i + 1).is_some_and(|&x| x != b']') {
            hi = p[i + 1];
            i += 2;
            if hi == b'\\' && flags & NOESCAPE == 0 {
                hi = *p.get(i)?;
                i += 1;
            }
        }
        let (cl, lo, hi) = (fold(c, flags), fold(lo, flags), fold(hi, flags));
        if lo <= cl && cl <= hi {
            hit = true;
        }
    }
}

/// `File.fnmatch(pat, s, flags)`.
pub fn fnmatch(pat: &[u8], s: &[u8], flags: i64) -> bool {
    if flags & EXTGLOB != 0 {
        return expand_braces(pat).iter().any(|p| fnmatch(p, s, flags & !EXTGLOB));
    }
    m(pat, s, flags, true)
}

fn m(p: &[u8], s: &[u8], flags: i64, seg_start: bool) -> bool {
    let pathname = flags & PATHNAME != 0;
    // `**/` matches zero or more directories.
    if pathname && seg_start && p.starts_with(b"**/") {
        let rest = &p[3..];
        if m(rest, s, flags, true) {
            return true;
        }
        let mut i = 0;
        // Skip one directory of `s` (not a hidden one, unless DOTMATCH) and try again.
        if s.first() == Some(&b'.') && flags & DOTMATCH == 0 {
            return false;
        }
        while i < s.len() && s[i] != b'/' {
            i += 1;
        }
        return i < s.len() && m(p, &s[i + 1..], flags, true);
    }
    let Some(&pc) = p.first() else { return s.is_empty() };
    // A leading period is matched only by an explicit one.
    if seg_start && s.first() == Some(&b'.') && flags & DOTMATCH == 0 && pc != b'.' && !(pc == b'\\' && p.get(1) == Some(&b'.') && flags & NOESCAPE == 0) {
        return false;
    }
    match pc {
        b'*' => {
            let mut rest = p;
            while rest.first() == Some(&b'*') {
                rest = &rest[1..];
            }
            let mut i = 0;
            loop {
                if m(rest, &s[i..], flags, false) {
                    return true;
                }
                if i >= s.len() || (pathname && s[i] == b'/') {
                    return false;
                }
                i += 1;
            }
        }
        b'?' => !s.is_empty() && !(pathname && s[0] == b'/') && m(&p[1..], &s[1..], flags, false),
        b'[' => {
            let Some(&c) = s.first() else { return false };
            if pathname && c == b'/' {
                return false;
            }
            match class(p, c, flags) {
                Some((true, n)) => m(&p[n..], &s[1..], flags, false),
                Some((false, _)) => false,
                None => c == b'[' && m(&p[1..], &s[1..], flags, false),
            }
        }
        b'\\' if flags & NOESCAPE == 0 && p.len() > 1 => !s.is_empty() && fold(s[0], flags) == fold(p[1], flags) && m(&p[2..], &s[1..], flags, false),
        _ => {
            let Some(&c) = s.first() else { return false };
            fold(c, flags) == fold(pc, flags) && m(&p[1..], &s[1..], flags, pathname && c == b'/')
        }
    }
}

/// `{a,b}` expanded (nested too; a backslash escapes).
pub fn expand_braces(p: &[u8]) -> Vec<Vec<u8>> {
    let mut depth = 0;
    let mut start = None;
    let mut i = 0;
    while i < p.len() {
        match p[i] {
            b'\\' => i += 1,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let st = start.unwrap();
                    let (head, body, tail) = (&p[..st], &p[st + 1..i], &p[i + 1..]);
                    let mut parts = Vec::new();
                    let (mut d, mut last, mut j) = (0, 0, 0);
                    while j < body.len() {
                        match body[j] {
                            b'\\' => j += 1,
                            b'{' => d += 1,
                            b'}' => d -= 1,
                            b',' if d == 0 => {
                                parts.push(&body[last..j]);
                                last = j + 1;
                            }
                            _ => {}
                        }
                        j += 1;
                    }
                    parts.push(&body[last..]);
                    let mut out = Vec::new();
                    for part in parts {
                        let mut s = head.to_vec();
                        s.extend_from_slice(part);
                        s.extend_from_slice(tail);
                        out.extend(expand_braces(&s));
                    }
                    return out;
                }
            }
            _ => {}
        }
        i += 1;
    }
    vec![p.to_vec()]
}

fn magic(seg: &[u8]) -> bool { seg.iter().any(|c| matches!(c, b'*' | b'?' | b'[' | b'\\')) }

fn unescape(seg: &[u8]) -> Vec<u8> {
    let mut o = Vec::new();
    let mut i = 0;
    while i < seg.len() {
        if seg[i] == b'\\' && i + 1 < seg.len() {
            i += 1;
        }
        o.push(seg[i]);
        i += 1;
    }
    o
}

fn join(prefix: &[u8], name: &[u8]) -> Vec<u8> {
    if prefix.is_empty() {
        name.to_vec()
    } else if prefix == b"/" {
        [b"/", name].concat()
    } else {
        [prefix, b"/", name].concat()
    }
}

struct Glob<'a> {
    base: &'a [u8],
    flags: i64,
    out: Vec<Vec<u8>>,
    /// Inside `**/`: no `.` entries.
    rec: u32,
}

impl Glob<'_> {
    fn real(&self, prefix: &[u8]) -> Vec<u8> {
        if self.base.is_empty() {
            if prefix.is_empty() { b".".to_vec() } else { prefix.to_vec() }
        } else if prefix.is_empty() {
            self.base.to_vec()
        } else if prefix.starts_with(b"/") {
            prefix.to_vec()
        } else {
            [self.base, b"/", prefix].concat()
        }
    }

    fn is_dir(&self, prefix: &[u8], follow: bool) -> bool {
        let p = self.real(prefix);
        let path = std::ffi::OsStr::from_bytes(&p);
        (if follow { std::fs::metadata(path) } else { std::fs::symlink_metadata(path) }).is_ok_and(|m| m.is_dir())
    }

    fn exists(&self, prefix: &[u8]) -> bool { std::fs::symlink_metadata(std::ffi::OsStr::from_bytes(&self.real(prefix))).is_ok() }

    fn names(&self, prefix: &[u8]) -> Vec<Vec<u8>> {
        let p = self.real(prefix);
        let Ok(rd) = std::fs::read_dir(std::ffi::OsStr::from_bytes(&p)) else { return Vec::new() };
        let mut v: Vec<Vec<u8>> = rd.flatten().map(|e| e.file_name().as_bytes().to_vec()).collect();
        v.sort();
        v
    }

    fn walk(&mut self, prefix: &[u8], segs: &[&[u8]]) {
        let Some((&seg, rest)) = segs.split_first() else { return };
        if seg == b"**" && !rest.is_empty() {
            // Entry by entry, in name order: what `rest` matches in the entry, then what is below it.
            let saved = std::mem::take(&mut self.out);
            self.walk(prefix, rest);
            let here = std::mem::take(&mut self.out);
            let names = self.names(prefix);
            let skip = prefix.len() + usize::from(!prefix.is_empty() && !prefix.ends_with(b"/"));
            let mut keyed: Vec<(usize, u8, Vec<u8>)> = Vec::new();
            for item in here {
                let comp = item.get(skip..).unwrap_or(b"").split(|&c| c == b'/').next().unwrap_or(b"");
                let pos = names.iter().position(|n| n == comp).map_or(0, |i| i + 1);
                keyed.push((pos, 0, item));
            }
            for (i, n) in names.iter().enumerate() {
                if n[0] == b'.' && self.flags & DOTMATCH == 0 {
                    continue;
                }
                let p = join(prefix, n);
                // Symbolic links are not followed by `**/`.
                if self.is_dir(&p, false) {
                    self.rec += 1;
                    self.walk(&p, segs);
                    self.rec -= 1;
                    for item in std::mem::take(&mut self.out) {
                        keyed.push((i + 1, 1, item));
                    }
                }
            }
            keyed.sort_by_key(|k| (k.0, k.1));
            self.out = saved;
            self.out.extend(keyed.into_iter().map(|k| k.2));
            return;
        }
        if seg.is_empty() && !rest.is_empty() {
            // `a//b` keeps both slashes.
            let mut p = prefix.to_vec();
            p.push(b'/');
            self.walk(&p, rest);
            return;
        }
        if seg.is_empty() {
            // A trailing slash: only directories.
            if rest.is_empty() && self.is_dir(prefix, true) {
                let mut r = prefix.to_vec();
                if prefix.is_empty() || !prefix.ends_with(b"/") {
                    r.push(b'/');
                }
                self.out.push(r);
            }
            return;
        }
        if !magic(seg) {
            let p = join(prefix, &unescape(seg));
            if rest.is_empty() {
                if self.exists(&p) {
                    self.out.push(p);
                }
            } else if self.is_dir(&p, true) {
                self.walk(&p, rest);
            }
            return;
        }
        let mut names = self.names(prefix);
        if self.flags & DOTMATCH != 0 && rest.is_empty() && self.rec == 0 {
            names.insert(0, b".".to_vec());
        }
        for n in names {
            if !m(seg, &n, self.flags & !PATHNAME, true) {
                continue;
            }
            let p = join(prefix, &n);
            if rest.is_empty() {
                self.out.push(p);
            } else if self.is_dir(&p, true) {
                self.walk(&p, rest);
            }
        }
    }

}

/// `Dir.glob(pattern, flags, base:)` of one pattern (braces already expanded by the caller or here).
pub fn glob(pattern: &[u8], flags: i64, base: &[u8]) -> Vec<Vec<u8>> {
    let mut g = Glob { base, flags, out: Vec::new(), rec: 0 };
    for mut p in expand_braces(pattern) {
        // An empty alternative (`x/{y,}`) leaves no trailing slash (as CRuby).
        if !pattern.ends_with(b"/") && p.len() > 1 && p.ends_with(b"/") {
            p.pop();
        }
        let (prefix, body): (&[u8], &[u8]) = if p.starts_with(b"/") {
            let n = p.iter().take_while(|&&c| c == b'/').count();
            (b"/", &p[n..])
        } else {
            (b"", &p[..])
        };
        let segs: Vec<&[u8]> = body.split(|&c| c == b'/').collect();
        // "a/b/" has a last empty segment (directories only); "a//b" empty ones in the middle are dropped.
        let n = segs.len();
        let _ = n;
        if segs.len() == 1 && segs[0].is_empty() {
            if prefix == b"/" {
                g.out.push(b"/".to_vec());
            }
            continue;
        }
        g.walk(prefix, &segs);
    }
    g.out
}

pub fn define(vm: &mut Vm) {
    // __fnmatch(pattern, string, flags)
    vm.def_private(ClassId::KERNEL, "__fnmatch", 3, |vm, a| {
        let (p, s) = (vm.bytes_arg(&a, 0)?, vm.bytes_arg(&a, 1)?);
        let f = vm.arg(&a, 2);
        if !f.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        Ok(Value::bool(fnmatch(&p, &s, f.as_fixnum())))
    });
    // __dir_glob(pattern, flags, base): the matches (not yet joined across patterns).
    vm.def_private(ClassId::KERNEL, "__dir_glob", 3, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        let f = vm.arg(&a, 1);
        let base = if vm.arg(&a, 2) == Value::NIL { Vec::new() } else { vm.bytes_arg(&a, 2)? };
        if !f.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        let found = glob(&p, f.as_fixnum(), &base);
        build_strings(vm, found)
    });
}

/// An Array of Strings; each String is a root while the next is allocated.
pub(crate) fn build_strings(vm: &mut Vm, items: Vec<Vec<u8>>) -> Result {
    let mark = vm.ec.roots.len();
    for n in items {
        let v = vm.new_string(n);
        vm.push_root(v);
    }
    let elems: Vec<Value> = vm.ec.roots[mark..].to_vec();
    let arr = vm.new_array(elems);
    vm.ec.roots.truncate(mark);
    Ok(arr)
}
