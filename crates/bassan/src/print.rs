//! The disassembler: `Display` for a function.

use crate::{Edge, Func, Inst, Term, Value};
use std::fmt;

fn list(f: &mut fmt::Formatter<'_>, vals: &[Value]) -> fmt::Result {
    for (i, v) in vals.iter().enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{v}")?;
    }
    Ok(())
}

fn edge(f: &mut fmt::Formatter<'_>, e: &Edge, pool: &[Value]) -> fmt::Result {
    write!(f, "{}", e.block)?;
    if e.args.len > 0 {
        f.write_str("(")?;
        list(f, e.args.get(pool))?;
        f.write_str(")")?;
    }
    Ok(())
}

impl<I: Inst> fmt::Display for Func<I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "func {}", self.name)?;
        for (bi, b) in self.blocks.iter().enumerate() {
            write!(f, "b{bi}")?;
            if !b.params.is_empty() {
                f.write_str("(")?;
                list(f, &b.params)?;
                f.write_str(")")?;
            }
            f.write_str(":\n")?;
            for inst in &b.insts {
                f.write_str("    ")?;
                inst.print(&self.pool, f)?;
                f.write_str("\n")?;
            }
            f.write_str("    ")?;
            match &b.term {
                Term::Jump(e) => {
                    f.write_str("jump ")?;
                    edge(f, e, &self.pool)?;
                }
                Term::Branch { cond, to } | Term::BranchNil { cond, to } => {
                    write!(f, "{} {cond}, ", if matches!(b.term, Term::Branch { .. }) { "branch" } else { "branch_nil" })?;
                    edge(f, &to[0], &self.pool)?;
                    f.write_str(", ")?;
                    edge(f, &to[1], &self.pool)?;
                }
                Term::Return(v) => write!(f, "return {v}")?,
                Term::Unreachable => f.write_str("unreachable")?,
                Term::Try { inst, to } => {
                    inst.print(&self.pool, f)?;
                    f.write_str(" -> ")?;
                    edge(f, &to[0], &self.pool)?;
                    f.write_str(", rescue ")?;
                    edge(f, &to[1], &self.pool)?;
                }
            }
            f.write_str("\n")?;
        }
        Ok(())
    }
}
