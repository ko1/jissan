//! The table of what the core files loaded at their first use define (docs/lazy-core.md), made from
//! their text: `include!`d by src/lazydefs.rs.  It reads the way these files are written (a class or
//! `def` and its `end` at the same indent); tests/run.rs `lazy_table_is_what_the_files_define`
//! compares it with the classes after a load.
use std::collections::BTreeMap;

/// The files, in the order of `lazydefs::File`.
const FILES: [&str; 7] = ["ext", "late", "lazy", "enumx", "pack", "set", "regexp"];

const ALWAYS_PRIVATE: [&str; 5] = ["initialize", "initialize_copy", "initialize_clone", "initialize_dup", "respond_to_missing?"];

/// (the class, of its singleton class)
type Class = (String, bool);

struct Body {
    class: Class,
    indent: usize,
    vis: &'static str,
    module_function: bool,
}

#[derive(Default)]
struct Defs(BTreeMap<(String, Class), &'static str>);

impl Defs {
    fn put(&mut self, class: &Class, name: &str, vis: &'static str) {
        let vis = if ALWAYS_PRIVATE.contains(&name) { "Private" } else { vis };
        self.0.insert((name.to_string(), class.clone()), vis);
    }
}

fn symbols(s: &str) -> Vec<&str> { s.split(',').map(|w| w.trim()).filter_map(|w| w.strip_prefix(':')).collect() }

/// `name(params) = ...`: the name, and whether the `def` ends on its line.
fn def_name(s: &str) -> (&str, bool) {
    let n = s.find(['(', ' ']).unwrap_or(s.len());
    let (name, mut rest) = s.split_at(n);
    if rest.starts_with('(') {
        let mut depth = 0;
        let end = rest.char_indices().find(|&(_, c)| {
            depth += (c == '(') as i32 - (c == ')') as i32;
            depth == 0
        });
        rest = &rest[end.unwrap_or_else(|| panic!("the parameters of `def {s}` go on")).0 + 1..];
    }
    (name, rest.starts_with(" = ") || rest.ends_with(" end"))
}

fn read(file: &str, src: &str, defs: &mut Defs) {
    let mut bodies: Vec<Body> = Vec::new();
    let mut in_def: Option<usize> = None;
    for (i, full) in src.lines().enumerate() {
        let at = || format!("{file}.rb:{}: {full}", i + 1);
        let indent = full.len() - full.trim_start().len();
        let mut l = full.trim();
        // `#: def x`: what a native of the file defines.
        let native = l.starts_with("#: ");
        l = l.strip_prefix("#: ").unwrap_or(l);
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some(d) = in_def {
            if indent == d && l == "end" {
                in_def = None;
            }
            continue;
        }
        if l == "end" {
            if bodies.last().is_some_and(|b| b.indent == indent) {
                bodies.pop();
            }
            continue;
        }
        let (word, rest) = l.split_once(' ').unwrap_or((l, ""));
        if matches!(word, "class" | "module") {
            let outer = bodies.last().map(|b| b.class.clone());
            let class = match (rest.strip_prefix("<< "), outer) {
                (Some("self"), Some((name, _))) => (name, true),
                (Some(name), None) => (name.to_string(), true),
                (Some(_), _) => panic!("{}", at()),
                (None, outer) => {
                    let name = rest.split([' ', ';']).next().unwrap();
                    (outer.map_or(name.to_string(), |o| format!("{}::{name}", o.0)), false)
                }
            };
            if !l.ends_with(" end") {
                bodies.push(Body { class, indent, vis: "Public", module_function: false });
            }
            continue;
        }
        // (a statement in a block at this level: not of the class)
        let Some(b) = bodies.last_mut().filter(|b| indent == b.indent + 2) else { continue };
        let meta = (b.class.0.clone(), true);
        let (mut vis, mut l) = (b.vis, l);
        for (w, v) in [("private def ", Some("Private")), ("protected def ", Some("Protected")), ("public def ", Some("Public")), ("ruby2_keywords def ", None)] {
            if l.starts_with(w) {
                l = &l[w.len() - "def ".len()..];
                vis = v.unwrap_or(vis);
            }
        }
        if let Some(d) = l.strip_prefix("def ") {
            let (class, d) = d.strip_prefix("self.").map_or((b.class.clone(), d), |d| (meta.clone(), d));
            let (name, one_line) = def_name(d);
            defs.put(&class, name, if class == b.class { vis } else { "Public" });
            if b.module_function && class == b.class {
                defs.put(&class, name, "Private");
                defs.put(&meta, name, "Public");
            }
            if !one_line && !native {
                in_def = Some(indent);
            }
            continue;
        }
        let of = |defs: &Defs, name: &str| defs.0.get(&(name.to_string(), b.class.clone())).copied();
        match (word, rest) {
            ("private", "") => (b.vis, b.module_function) = ("Private", false),
            ("protected", "") => (b.vis, b.module_function) = ("Protected", false),
            ("public", "") => (b.vis, b.module_function) = ("Public", false),
            ("module_function", "") => b.module_function = true,
            ("private" | "protected" | "public", names) => {
                let vis = match word {
                    "private" => "Private",
                    "protected" => "Protected",
                    _ => "Public",
                };
                for n in symbols(names) {
                    defs.put(&b.class, n, vis);
                }
            }
            ("module_function", names) => {
                for n in symbols(names) {
                    defs.put(&b.class, n, "Private");
                    defs.put(&meta, n, "Public");
                }
            }
            ("private_class_method" | "public_class_method", names) => {
                for n in symbols(names) {
                    defs.put(&meta, n, if word.starts_with("private") { "Private" } else { "Public" });
                }
            }
            ("alias", names) => {
                let (new, old) = names.split_once(' ').unwrap_or_else(|| panic!("{}", at()));
                defs.put(&b.class, new, of(defs, old).unwrap_or("Public"));
            }
            ("alias_method", names) => {
                let [new, old] = symbols(names)[..] else { panic!("{}", at()) };
                defs.put(&b.class, new, of(defs, old).unwrap_or("Public"));
            }
            ("attr_reader" | "attr_writer" | "attr_accessor", names) => {
                for n in symbols(names) {
                    if word != "attr_writer" {
                        defs.put(&b.class, n, vis);
                    }
                    if word != "attr_reader" {
                        defs.put(&b.class, &format!("{n}="), vis);
                    }
                }
            }
            ("define_method", names) => {
                let [name, ..] = symbols(names)[..] else { panic!("{}", at()) };
                defs.put(&b.class, name, vis);
            }
            _ => {}
        }
    }
    assert!(bodies.is_empty() && in_def.is_none(), "{file}.rb: an `end` that is not at the indent of its beginning");
}

pub fn generate() {
    let (mut all, mut classes) = (Vec::new(), Vec::new());
    for (i, file) in FILES.iter().enumerate() {
        let path = format!("src/{file}.rb");
        println!("cargo:rerun-if-changed={path}");
        let mut defs = Defs::default();
        read(file, &std::fs::read_to_string(&path).unwrap(), &mut defs);
        // (a class in a class is made by the load: its methods are not looked for before)
        for ((name, class), vis) in defs.0.into_iter().filter(|((_, c), _)| !c.0.contains("::")) {
            let c = classes.iter().position(|x| *x == class).unwrap_or_else(|| {
                classes.push(class.clone());
                classes.len() - 1
            });
            all.push((name, c, i, vis));
        }
    }
    all.sort();
    let mut out = format!("pub(crate) const CLASSES: [(&str, bool); {}] = {classes:?};\n", classes.len());
    let files: Vec<u8> = (0..classes.len()).map(|c| all.iter().filter(|d| d.1 == c).fold(0, |m, d| m | 1 << d.2)).collect();
    out += &format!("/// The files that define methods of each of `CLASSES` (a bit each).\nconst CLASS_FILES: [u8; {}] = {files:?};\n", files.len());
    out += &format!("pub(crate) static DEFS: [Def; {}] = [\n", all.len());
    for (name, class, file, vis) in &all {
        out += &format!("    Def {{ name: {name:?}, class: {class}, file: {file}, vis: Visibility::{vis} }},\n");
    }
    out += "];\n";
    std::fs::write(format!("{}/lazydefs.rs", std::env::var("OUT_DIR").unwrap()), out).unwrap();
    println!("cargo:rerun-if-changed=build_lazy.rs");
}
