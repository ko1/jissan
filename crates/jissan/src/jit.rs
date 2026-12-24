//! TOSSAN in, an entry address out: verify, allocate, emit, install.

use crate::tossan::{ExitId, Func};
use crate::mem::{CodeMem, MemError};
use crate::verify::verify;
use crate::x64::asm::Asm;
use crate::x64::emit::{ARG_REGS, Options, PollJump, assemble, trampoline};
use std::fmt;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    /// The TOSSAN is not valid: a bug of whoever built it.
    Verify(String),
    Mem(MemError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Verify(m) => write!(f, "invalid TOSSAN: {m}"),
            Error::Mem(e) => write!(f, "{e}"),
        }
    }
}

impl From<MemError> for Error {
    fn from(e: MemError) -> Error {
        Error::Mem(e)
    }
}

/// A patch point of installed code, as addresses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PatchSite {
    pub exit: ExitId,
    pub at: usize,
    pub stub: usize,
}

pub struct Code {
    /// The address of the body: for [`CodeMem::enter`], or the target of a `call_jit`.
    pub entry: usize,
    /// The bytes as installed (`--jit-dump=asm`).
    pub bytes: Vec<u8>,
    pub patch_points: Vec<PatchSite>,
    /// The jumps to headers with a `poll`, as addresses.
    pub polls: Vec<PollJump>,
    /// The offset of each block's code, in layout order.
    pub blocks: Vec<(crate::tossan::Block, usize)>,
    /// The stubs, by their number less `Options::stub_base`.
    pub stubs: Vec<crate::x64::emit::StubData>,
    /// The words of the native frame (`Place::Stack` is below this).
    pub stack_slots: u32,
}

pub struct Jit {
    mem: CodeMem,
}

impl Jit {
    /// docs/jit.md 4.7: the default size of the region.
    pub const DEFAULT_SIZE: usize = 64 << 20;

    pub fn new(size: usize) -> Result<Jit, Error> {
        Ok(Jit { mem: CodeMem::new(size, &trampoline())? })
    }

    pub fn compile(&mut self, f: &Func, opts: &Options) -> Result<Code, Error> {
        verify(f, ARG_REGS.len()).map_err(Error::Verify)?;
        let a = assemble(f, opts);
        let entry = self.mem.install(&a.bytes)?;
        let patch_points =
            a.patch_points.iter().map(|p| PatchSite { exit: p.exit, at: entry + p.at, stub: entry + p.stub }).collect();
        let polls = a.polls.iter().map(|p| PollJump { at: entry + p.at, home: entry + p.home, stub: entry + p.stub }).collect();
        Ok(Code { entry, bytes: a.bytes, patch_points, polls, blocks: a.blocks, stubs: a.stubs, stack_slots: a.stack_slots })
    }

    /// Installs bytes made with the assembler directly (stubs that are not TOSSAN).
    pub fn install(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        Ok(self.mem.install(bytes)?)
    }

    /// Makes the patch point jump to its exit.
    pub fn patch(&mut self, site: &PatchSite) -> Result<(), Error> {
        self.patch_jump(site.at, site.stub)
    }

    /// Makes the patch point do nothing again.
    pub fn unpatch(&mut self, site: &PatchSite) -> Result<(), Error> {
        let mut a = Asm::new();
        a.nop5();
        Ok(self.mem.patch(site.at, &a.buf)?)
    }

    /// Writes a 5-byte jump to `target` at `at`.
    pub fn patch_jump(&mut self, at: usize, target: usize) -> Result<(), Error> {
        let rel = i32::try_from(target as i64 - (at as i64 + 5)).map_err(|_| MemError::Range)?;
        let mut a = Asm::new();
        a.jmp_rel32(rel);
        Ok(self.mem.patch(at, &a.buf)?)
    }

    pub fn mem(&self) -> &CodeMem {
        &self.mem
    }
}
