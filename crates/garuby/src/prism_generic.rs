// A prism node read with every field (prism_ast.rs SCHEMA): the compiler's AST drops most locations, but
// error_highlight re-parses a file and needs them all, as the prism gem's nodes have them.
use crate::prism::{Loc, Reader, Seen};
use crate::prism_ast::{SCHEMA, T_CALL, T_MATCH_LAST_LINE, T_REGULAR_EXPRESSION, T_STRING, T_SYMBOL};

pub const F_NODE: u8 = 0;
pub const F_OPT_NODE: u8 = 1;
pub const F_NODES: u8 = 2;
pub const F_STR: u8 = 3;
pub const F_CST: u8 = 4;
pub const F_OPT_CST: u8 = 5;
pub const F_CSTS: u8 = 6;
pub const F_LOC: u8 = 7;
pub const F_OPT_LOC: u8 = 8;
pub const F_U8: u8 = 9;
pub const F_U32: u8 = 10;
pub const F_INT: u8 = 11;
pub const F_F64: u8 = 12;

pub enum Field { Node(Option<Box<GNode>>), Nodes(Vec<GNode>), Str(Vec<u8>), Cst(Option<u32>), Csts(Vec<u32>), Loc(Option<Loc>), Int(u32), Other }
pub struct GNode { pub ty: &'static str, pub id: u32, pub loc: Loc, pub fields: Vec<(&'static str, Field)> }

fn read(r: &mut Reader) -> GNode {
    let t = r.byte() as usize;
    let id = r.varu();
    let loc = r.loc();
    let (ty, len, schema) = SCHEMA[t - 1];
    if len { r.skip(4); }
    let _flags = r.varu();
    let fields = schema.iter().map(|&(name, f)| (name, match f {
        F_NODE => Field::Node(Some(Box::new(read(r)))),
        F_OPT_NODE => Field::Node(if r.buf[r.pos] == 0 { r.pos += 1; None } else { Some(Box::new(read(r))) }),
        F_NODES => { let k = r.varu(); Field::Nodes((0..k).map(|_| read(r)).collect()) }
        F_STR => Field::Str(r.string()),
        F_CST => Field::Cst(Some(r.varu() - 1)),
        F_OPT_CST => { let k = r.varu(); Field::Cst(k.checked_sub(1)) }
        F_CSTS => { let k = r.varu(); Field::Csts((0..k).map(|_| r.varu() - 1).collect()) }
        F_LOC => Field::Loc(Some(r.loc())),
        F_OPT_LOC => Field::Loc(r.opt_loc()),
        F_U8 => Field::Int(r.byte() as u32),
        F_U32 => Field::Int(r.varu()),
        F_INT => { r.integer(); Field::Other }
        _ => { r.double(); Field::Other }
    })).collect();
    GNode { ty, id, loc, fields }
}

/// Walks the serialized node at `at` and those in it, without making them.
pub fn scan(bytes: &[u8], at: usize, f: &mut dyn FnMut(Seen)) {
    let mut r = Reader::new(bytes, at);
    // Of each node around, innermost last: its fields left, the nodes left of its list, and whether it is a CallNode; as
    // `deeper_than`, without recursion.
    type Open = (&'static [(&'static str, u8)], u32, bool);
    let mut stack: Vec<Open> = Vec::new();
    let enter = |r: &mut Reader, f: &mut dyn FnMut(Seen)| -> Open {
        let t = r.byte();
        r.varu();
        let loc = r.loc();
        let (_, len, schema) = SCHEMA[t as usize - 1];
        if len { r.skip(4); }
        let flags = r.varu();
        if t == T_REGULAR_EXPRESSION || t == T_MATCH_LAST_LINE || t == T_SYMBOL || t == T_STRING {
            // (their text is their last field, after places)
            let mut q = Reader::new(bytes, r.pos);
            for &(_, k) in schema {
                match k {
                    F_LOC => { q.loc(); }
                    F_OPT_LOC => { q.opt_loc(); }
                    _ => { let n = q.varu() as usize; f(Seen::Node(t, loc, flags, &bytes[q.pos..q.pos + n])); break; }
                }
            }
        } else {
            f(Seen::Node(t, loc, flags, &[]));
        }
        (schema, 0, t == T_CALL)
    };
    let first = enter(&mut r, f);
    stack.push(first);
    while let Some(top) = stack.last_mut() {
        if top.1 > 0 {
            top.1 -= 1;
        } else {
            let Some((&(_, k), rest)) = top.0.split_first() else { stack.pop(); continue };
            top.0 = rest;
            match k {
                F_NODE => {}
                F_OPT_NODE => { if r.buf[r.pos] == 0 { r.pos += 1; continue; } }
                F_NODES => { top.1 = r.varu(); continue }
                // (its only name)
                F_CST if top.2 => { f(Seen::Call(r.varu() - 1)); continue }
                _ => { skip_field(&mut r, k); continue }
            }
        }
        let open = enter(&mut r, f);
        stack.push(open);
    }
}

/// Passes over a field that is no node.
fn skip_field(r: &mut Reader, f: u8) {
    match f {
        F_STR => { let n = r.varu() as usize; r.skip(n); }
        F_CST | F_OPT_CST | F_U32 => { r.varu(); }
        F_CSTS => { for _ in 0..r.varu() { r.varu(); } }
        F_LOC => { r.loc(); }
        F_OPT_LOC => { r.opt_loc(); }
        F_U8 => { r.byte(); }
        F_INT => { r.integer(); }
        _ => r.skip(8),
    }
}

/// Whether the serialized tree (pm_serialize_parse's whole output) nests nodes more than `limit`
/// deep, or (`at`) the node there does; read without recursion, so that a tree too deep for the native stack can be refused.
pub fn deeper_than(bytes: &[u8], at: Option<usize>, limit: usize) -> bool {
    type Fields = &'static [(&'static str, u8)];
    fn enter(r: &mut Reader) -> Fields {
        let t = r.byte() as usize;
        r.varu();
        r.loc();
        let (_, len, schema) = SCHEMA[t - 1];
        if len { r.skip(4); }
        r.varu();
        schema
    }
    let mut r = Reader::new(bytes, at.unwrap_or(0));
    if at.is_none() {
        crate::prism::read_prefix(&mut r);
    }
    // Of each node being read, outermost first: its fields left, and the nodes left of its list.
    let mut stack: Vec<(Fields, u32)> = vec![(enter(&mut r), 0)];
    while let Some(top) = stack.last_mut() {
        let child = if top.1 > 0 {
            top.1 -= 1;
            true
        } else if let Some((&(_, f), rest)) = top.0.split_first() {
            top.0 = rest;
            match f {
                F_NODE => true,
                F_OPT_NODE => r.byte() != 0 && { r.pos -= 1; true },
                F_NODES => { top.1 = r.varu(); false }
                _ => { skip_field(&mut r, f); false }
            }
        } else {
            stack.pop();
            false
        };
        if child {
            if stack.len() >= limit { return true; }
            let fields = enter(&mut r);
            stack.push((fields, 0));
        }
    }
    false
}

impl GNode {
    /// The node with prism node id `id` in this tree.
    pub fn find(&self, id: u32) -> Option<&GNode> {
        if self.id == id { return Some(self); }
        self.fields.iter().find_map(|(_, f)| match f {
            Field::Node(Some(n)) => n.find(id),
            Field::Nodes(v) => v.iter().find_map(|n| n.find(id)),
            _ => None,
        })
    }
}

/// A parse of `src` as prism's default options would make it (the gem's Prism.parse_file): its root,
/// line offsets and constant pool.
pub fn parse(src: &[u8], file: &[u8]) -> (GNode, Vec<u32>, Vec<Vec<u8>>) {
    let bytes = crate::prism::serialize(src, &crate::prism::ParseOpts { filepath: file, line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" });
    let mut r = Reader::new(&bytes, 0);
    let p = crate::prism::read_prefix(&mut r);
    let root = read(&mut r);
    let constants = p.names(&bytes).iter().map(|n| n.to_vec()).collect();
    (root, p.line_offsets, constants)
}
