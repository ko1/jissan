//! The layout of objects in raw memory and the heap's allocation and access (docs/heap2.md
//! 4.1–4.3).  The layout is defined here once: the `repr(C)` types and the `offset_of!`
//! constants below are what the collector, the accessors and JIT code use.
//!
//! Every accessor is a safe function with one precondition the compiler does not check: **the
//! reference is current** (read from a root, or made, after the last GC point).  Checking
//! builds test it (docs/heap2.md 5.5, docs/unsafe.md 4.1).

use super::buf::{ArrayBuf, Buf, StrBuf};
use super::data::{BindingData, Inline, MethodData, ProcData};
use super::gc::Collector;
use super::handles::{HANDLE, HANDLE_BYTES, Handles};
use super::mem::{self, Backing, Space};
use crate::enc::{Str, Tag};
use crate::insn::FxMap;
use crate::value::{ClassId, Value};
use std::any::TypeId;
use std::cell::Cell;
use std::mem::{offset_of, size_of};

/// What `object_id` and identity hashes are made of: 0 until asked for (docs/heap2.md 5.4).
pub type Identity = u32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Header {
    pub class: u32,
    /// The shape id, with `SHAPE_FROZEN` and `SHAPE_EXT`.
    pub shape: u32,
    pub kind: u8,
    pub flags: u8,
    /// The size in 8-byte words, the header included (what the collector copies).  A String's is
    /// always the same: its high byte is the encoding's number (`Tag`, docs/encoding.md).
    pub words: u16,
    pub identity: Identity,
}

/// An Array or a String: `ptr` is the address of its elements or bytes, in a block.
#[repr(C)]
pub struct Indexed {
    pub header: Header,
    pub ptr: usize,
    /// Elements or bytes, as a tagged Fixnum.
    pub len: Value,
}

/// An environment: its variables follow.
#[repr(C)]
pub struct EnvHead {
    pub header: Header,
    pub parent: Value,
}

/// The word before a payload (elements, bytes, slots out of line).  `mark` is where an object
/// has its shape, and no shape is all ones, so a walk of a space tells the two apart.  The
/// fields are in this order, with `BLOCK` always in `flags`, so that the word is a 32-bit
/// immediate sign-extended: one instruction to write, in an allocation in line too.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct BlockHeader {
    /// The block's size in words, this one included; 0 for a large block, whose capacity is
    /// in the word before.
    pub words: u16,
    pub kind: u8,
    pub flags: u8,
    pub mark: u32,
}

impl BlockHeader {
    #[inline(always)]
    pub(super) const fn new(kind: Kind, words: usize) -> BlockHeader { BlockHeader { words: words as u16, kind: kind as u8, flags: BLOCK, mark: BLOCK_MARK } }

    /// The header as the word it is in memory.
    const fn bits(self) -> u64 {
        const { assert!(BLOCK_WORDS == 0 && offset_of!(BlockHeader, kind) == 2 && BLOCK_FLAGS == 3 && BLOCK_MARK_AT == 4 && cfg!(target_endian = "little")) };
        self.words as u64 | (self.kind as u64) << 16 | (self.flags as u64) << 24 | (self.mark as u64) << 32
    }
}

pub const HEADER_BYTES: usize = size_of::<Header>();
pub const HEADER_WORDS: usize = HEADER_BYTES / 8;
pub const OFF_CLASS: usize = offset_of!(Header, class);
pub const OFF_SHAPE: usize = offset_of!(Header, shape);
pub const OFF_KIND: usize = offset_of!(Header, kind);
pub const OFF_FLAGS: usize = offset_of!(Header, flags);
pub const OFF_WORDS: usize = offset_of!(Header, words);
pub const OFF_IDENTITY: usize = offset_of!(Header, identity);
/// Slot `i` of a plain object is at `OFF_SLOTS + 8 * i`.
pub const OFF_SLOTS: usize = HEADER_BYTES;
pub const INDEXED_PTR: usize = offset_of!(Indexed, ptr);
pub const INDEXED_LEN: usize = offset_of!(Indexed, len);
pub const INDEXED_BYTES: usize = size_of::<Indexed>();
pub const ENV_PARENT: usize = offset_of!(EnvHead, parent);
pub const ENV_VARS: usize = size_of::<EnvHead>();
/// In `Heap` (so in `Vm`, at a fixed offset for JIT code).
pub const HEAP_TOP: usize = offset_of!(Heap, top);
pub const HEAP_LIMIT: usize = offset_of!(Heap, limit);

pub(super) const BLOCK_BYTES: usize = size_of::<BlockHeader>();
pub(super) const BLOCK_FLAGS: usize = offset_of!(BlockHeader, flags);
pub(super) const BLOCK_WORDS: usize = offset_of!(BlockHeader, words);
pub(super) const BLOCK_MARK_AT: usize = offset_of!(BlockHeader, mark);
/// For machine code (docs/jit.md 5.14): the 32-bit word this far before a payload has the
/// block's `words` in its low 16 bits (0: a large block).
pub const BLOCK_HEAD_BACK: usize = BLOCK_BYTES;
const _: () = assert!(BLOCK_WORDS == 0 && cfg!(target_endian = "little"));
/// A large block: its capacity in words, then its `BlockHeader`.
const LARGE_PREFIX: usize = 8 + BLOCK_BYTES;
/// For machine code: a large block's capacity in words is in the word this far before its payload.
pub const LARGE_CAP_BACK: usize = LARGE_PREFIX;

/// A String's `Tag` is in the 32-bit word of `kind`, `flags` and `words`.
const OFF_TAG: usize = OFF_KIND;
const TAG_BITS: u32 = Tag::new(crate::enc::Enc(0xff), crate::enc::CR_ASCII).0;
const _: () = assert!(OFF_TAG % 4 == 0 && OFF_WORDS == OFF_TAG + 2 && INDEXED_BYTES / 8 < 256 && cfg!(target_endian = "little"));
/// The bits of a coderange are no flag's.
const _: () = assert!(TAG_BITS & 0xffff == 0x6000 && (FORWARDED | EXTERNAL | LARGE | OLD | REMEMBERED | BLOCK) & 0x60 == 0);

// A forwarding address replaces the first word and leaves `flags`; sizes are in words.
const _: () = assert!(OFF_CLASS == 0 && OFF_FLAGS >= 8 && HEADER_BYTES % 8 == 0 && BLOCK_BYTES == 8 && INDEXED_BYTES % 8 == 0 && BLOCK_MARK_AT == OFF_SHAPE);

pub const SHAPE_FROZEN: u32 = crate::shape::FROZEN;
/// The slots are in a block; slot 0's place holds its address.
pub const SHAPE_EXT: u32 = 1 << 30;
/// The slots are not in the object: every object that is not `Kind::Plain` has it from its
/// allocation on, so one shape compare keeps it out of every inline cache (docs/heap2.md 6.4.1).
pub const SHAPE_SIDE: u32 = 1 << 29;
/// What `set_shape` leaves as the object has it.
const SHAPE_PLACE: u32 = SHAPE_EXT | SHAPE_SIDE;

/// During a collection: the first word is the object's new address.
pub const FORWARDED: u8 = 1 << 0;
/// The object's one word is a Rust payload the heap owns.
pub const EXTERNAL: u8 = 1 << 1;
/// The payload block of an Array or String is outside the spaces, on the large list.
pub const LARGE: u8 = 1 << 2;
/// Not used: the room for generations (docs/heap2.md 4.6).
pub const OLD: u8 = 1 << 3;
pub const REMEMBERED: u8 = 1 << 4;
/// Of a large block: its object was copied by the collection running.
pub(super) const MARKED: u8 = 1 << 0;
/// Of every block (see `BlockHeader`).
pub(super) const BLOCK: u8 = 1 << 7;

/// No object has this shape (`SHAPE_EXT` is a plain object's, `SHAPE_SIDE` another's): a block.
pub const BLOCK_MARK: u32 = u32::MAX;
/// A payload of this many bytes or more is a large block (ASTro's limit; to be tuned).
pub const LARGE_BYTES: usize = 4096;
/// A plain object has at least this many slots (40 bytes).
pub const MIN_SLOTS: usize = 3;
/// What `words` can count.
pub const MAX_SLOTS: usize = u16::MAX as usize - HEADER_WORDS;
pub const MAX_ENV_VARS: usize = u16::MAX as usize - ENV_VARS / 8;

/// What `Config::poison` fills the space a collection left with: as a `Value` no reference and
/// no immediate (`Value::kind` panics), as a header no kind and no class.
pub const POISON: u64 = 0xdead_dead_dead_dea4;

const THRESHOLD_MIN: usize = 4 << 20;
const THRESHOLD_FACTOR: usize = 2;

/// Assert that references are current where the memory cannot fault for it.
pub const CHECK: bool = cfg!(any(debug_assertions, feature = "gc_check"));

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain = 0,
    Array,
    String,
    Env,
    // Fields in line: `inline_values` Values first, then raw data (Proc, Method, Binding:
    // the `repr(C)` struct of data.rs).
    Float,
    Range,
    Proc,
    Method,
    Binding,
    Fiber,
    // `EXTERNAL`: one word, a Rust payload.
    Hash,
    Bignum,
    Regexp,
    MatchData,
    Exception,
    Io,
    /// A C extension's struct (docs/cext.md).
    Data,
    // Blocks.
    Elems,
    Bytes,
    Slots,
}

pub(super) const KINDS: [Kind; 20] = [
    Kind::Plain,
    Kind::Array,
    Kind::String,
    Kind::Env,
    Kind::Float,
    Kind::Range,
    Kind::Proc,
    Kind::Method,
    Kind::Binding,
    Kind::Fiber,
    Kind::Hash,
    Kind::Bignum,
    Kind::Regexp,
    Kind::MatchData,
    Kind::Exception,
    Kind::Io,
    Kind::Data,
    Kind::Elems,
    Kind::Bytes,
    Kind::Slots,
];
pub(super) const EXTERNAL_KINDS: usize = 7;

impl Kind {
    /// How many Values an object of an in-line kind starts with (the collector traces them;
    /// the words after are raw data).
    pub const fn inline_values(self) -> Option<usize> {
        match self {
            Kind::Float | Kind::Fiber => Some(0),
            Kind::Method => Some(1),
            Kind::Range => Some(2),
            Kind::Proc | Kind::Binding => Some(3),
            _ => None,
        }
    }

}

/// The index in the heap's table of payload types, for the kinds that are `EXTERNAL`.
pub(super) const fn external_index(kind: u8) -> Option<usize> {
    let i = (kind as usize).wrapping_sub(Kind::Hash as usize);
    if i < EXTERNAL_KINDS { Some(i) } else { None }
}

/// `inline_values` by kind, 0 for the others.
pub(super) const INLINE_VALUES: [u8; 19] = {
    let mut t = [0; 19];
    let mut i = 0;
    while i < 19 {
        if let Some(n) = KINDS[i].inline_values() {
            t[i] = n as u8;
        }
        i += 1;
    }
    t
};

// The raw accesses.  `addr` is an address inside the heap's memory (a current object, a block,
// to-space); the callers in this module and gc.rs keep that.

/// Reads a `T` (an integer, a `Value`, a header) at `addr`.
#[inline(always)]
pub(super) fn rd<T: Copy>(addr: usize) -> T {
    // unsafe 12: see above; `T` is plain data of the layout at that address.
    unsafe { *std::ptr::with_exposed_provenance::<T>(addr) }
}

#[inline(always)]
pub(super) fn wr<T: Copy>(addr: usize, v: T) {
    // unsafe 13: as `rd`.
    unsafe { *std::ptr::with_exposed_provenance_mut::<T>(addr) = v }
}

/// `n` values of `T` (`Value`, `u8`, `u64`) at `addr`, borrowed from the heap by the caller's
/// signature.
#[inline(always)]
pub(super) fn slice<'a, T: Copy>(addr: usize, n: usize) -> &'a [T] {
    // unsafe 14: `n` is the length or capacity the object's header or block records.
    unsafe { std::slice::from_raw_parts(std::ptr::with_exposed_provenance(addr), n) }
}

#[inline(always)]
pub(super) fn slice_mut<'a, T: Copy>(addr: usize, n: usize) -> &'a mut [T] {
    // unsafe 15: as `slice`; the caller has `&mut Heap`.
    unsafe { std::slice::from_raw_parts_mut(std::ptr::with_exposed_provenance_mut(addr), n) }
}

/// Copies `n` words between places that do not overlap (to a new block, to to-space).
#[inline(always)]
pub(super) fn copy_words(from: usize, to: usize, n: usize) {
    // unsafe 16: both are `n` words inside the heap's memory.
    unsafe { std::ptr::copy_nonoverlapping(std::ptr::with_exposed_provenance::<u64>(from), std::ptr::with_exposed_provenance_mut::<u64>(to), n) }
}

/// Copies `n` bytes between places that do not overlap (one String's to another's).  Up to 16
/// without the call of `memcpy`: two loads and stores, which overlap in the middle.
#[inline(always)]
fn copy_bytes(from: usize, to: usize, n: usize) {
    macro_rules! ends {
        ($k:literal) => {{
            let (a, b) = (rd::<[u8; $k]>(from), rd::<[u8; $k]>(from + n - $k));
            wr(to, a);
            wr(to + n - $k, b);
        }};
    }
    match n {
        0 => {}
        1 => wr(to, rd::<u8>(from)),
        2..=3 => ends!(2),
        4..=7 => ends!(4),
        8..=16 => ends!(8),
        _ => slice_mut::<u8>(to, n).copy_from_slice(slice(from, n)),
    }
}

/// What `Heap::new_string_filled` hands out: where the next byte of the new String goes.
pub struct Filler<'h> {
    heap: &'h Heap,
    to: usize,
    end: usize,
}

impl Filler<'_> {
    #[inline(always)]
    fn put(&mut self, from: usize, n: usize) {
        assert!(n <= self.end - self.to, "a new String has no room for {n} bytes");
        copy_bytes(from, self.to, n);
        self.to += n;
    }

    /// The bytes of the String `v`.
    #[inline(always)]
    pub fn string(&mut self, v: Value) {
        let a = self.heap.expect(v, Kind::String);
        self.put(rd(a + INDEXED_PTR), Heap::len_at(a));
    }

    #[inline(always)]
    pub fn bytes(&mut self, b: &[u8]) { self.put(b.as_ptr().expose_provenance(), b.len()) }
}

/// The capacity in words of the block whose payload is at `p`.
#[inline]
pub(super) fn block_cap(p: usize) -> usize {
    let w = rd::<u16>(p - BLOCK_BYTES + BLOCK_WORDS) as usize;
    if w != 0 { w - 1 } else { rd::<usize>(p - LARGE_PREFIX) }
}

/// Calls `f` with the address of each object in `[lo, hi)`, skipping blocks.
pub(super) fn walk(lo: usize, hi: usize, mut f: impl FnMut(usize) -> bool) {
    let mut a = lo;
    while a < hi {
        if rd::<u32>(a + BLOCK_MARK_AT) == BLOCK_MARK {
            a += rd::<u16>(a + BLOCK_WORDS) as usize * 8;
        } else {
            if !f(a) {
                return;
            }
            a += if rd::<u8>(a + OFF_KIND) == Kind::String as u8 { INDEXED_BYTES } else { rd::<u16>(a + OFF_WORDS) as usize * 8 };
        }
    }
}

#[cold]
#[inline(never)]
fn not_current(v: Value) -> ! {
    if v.is_ref() { panic!("a stale reference: {:#x} (not rooted across a GC?)", v.raw()) } else { panic!("not a reference: {:#x}", v.raw()) }
}

#[cold]
#[inline(never)]
fn not_a(v: Value, kind: Kind) -> ! { panic!("{:#x} is not {kind:?}", v.raw()) }

/// A Rust value an `EXTERNAL` object owns (today's `Box<RHash>` ...).  One type per kind and heap.
pub trait External: 'static {
    const KIND: Kind;
    /// The object is frozen from the start (an Integer).
    const FROZEN: bool = false;
    /// Every reference the payload holds.
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value));
    /// What it counts for in the threshold.
    fn bytes(&self) -> usize;
}

// `addr` is `OFF_SLOTS` of a current object of `T::KIND`.

pub(super) fn inline_ref<'a, T: Inline>(addr: usize) -> &'a T {
    // unsafe 20: only `new_inline_of::<T>` makes an object of `T::KIND` (`Inline` is sealed, one
    // type per kind), and it wrote a `T` there.
    unsafe { &*std::ptr::with_exposed_provenance::<T>(addr) }
}

fn inline_mut<'a, T: Inline>(addr: usize) -> &'a mut T {
    // unsafe 21: as `inline_ref`; the caller has `&mut Heap`.
    unsafe { &mut *std::ptr::with_exposed_provenance_mut::<T>(addr) }
}

#[derive(Clone, Copy)]
pub(super) struct ExternalOps {
    type_id: TypeId,
    pub drop: fn(*mut u8),
    pub trace: fn(*mut u8, &mut dyn FnMut(&mut Value)),
    pub bytes: fn(*mut u8) -> usize,
}

// The payload's word holds the `Box`'s pointer, not its address, so its provenance stays
// in memory (`copy_words` keeps it): no integer-to-pointer cast here.

impl ExternalOps {
    pub(super) fn is<T: External>(&self) -> bool { self.type_id == TypeId::of::<T>() }
}

pub(super) fn payload<'a, T: External>(p: *mut u8) -> &'a T {
    // unsafe 17: `p` is the `Box<T>` `new_external` put in an object of `T::KIND`, whose type
    // the heap's table fixes; the object is alive, so the box is.
    unsafe { &*p.cast::<T>() }
}

fn payload_mut<'a, T: External>(p: *mut u8) -> &'a mut T {
    // unsafe 18: as `payload`; the caller has `&mut Heap` or is the collector.
    unsafe { &mut *p.cast::<T>() }
}

fn drop_payload<T: External>(p: *mut u8) {
    // unsafe 19: as `payload`; called once, for an object the collection did not copy or
    // when the heap is dropped.
    drop(unsafe { Box::from_raw(p.cast::<T>()) });
}

#[derive(Default, Debug, Clone, Copy)]
pub struct GcStats {
    pub collections: u64,
    /// Bytes allocated (bumped and charged) over the whole run.
    pub total_bytes: usize,
    /// What the last collection kept: the bytes copied, and the large and external payloads.
    pub live_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub backing: Backing,
    /// Address space of a semispace (of all ranges for `FreshRanges`), not memory.
    pub reserve: usize,
    pub threshold_min: usize,
    /// A collection is due after every `stress` allocations (0: off).
    pub stress: u64,
    /// Checking builds: a call from Rust into a method or a block collects first, so a
    /// reference kept across a call that happens not to allocate is stale too.
    pub stress_calls: bool,
    /// Fill the space each collection leaves with `POISON` (and the block an Array or a String
    /// outgrew: that in a checking build always), where it stays readable
    /// (`Semispaces`, `Alloc`): a stale reference then reads no object, in a release build too.
    pub poison: bool,
}

impl Config {
    pub fn new(backing: Backing) -> Config {
        let reserve = match backing {
            Backing::Semispaces => 64 << 30,
            Backing::FreshRanges => 1 << 40,
            Backing::Alloc => 64 << 20,
        };
        Config { backing, reserve, threshold_min: THRESHOLD_MIN, stress: 0, stress_calls: false, poison: false }
    }
}

impl Default for Config {
    /// Checking builds get the ranges that fault.
    fn default() -> Self { Config::new(if cfg!(miri) { Backing::Alloc } else if CHECK { Backing::FreshRanges } else { Backing::Semispaces }) }
}

#[repr(C)]
pub struct Heap {
    /// The next allocation's address.
    top: usize,
    /// An allocation that would pass it takes the slow path (`due`).  Under stress it is the
    /// base, so every allocation does.
    limit: usize,
    /// The collection threshold as an address.
    soft_limit: usize,
    space: Space,
    /// A space that cannot fault on a stale reference: assert the range instead.
    range_check: bool,
    threshold_min: usize,
    stress: u64,
    stress_calls: bool,
    poison: bool,
    allocs_since_gc: u64,
    /// `top` after the last collection, and what was charged since, for the statistics.
    gc_top: usize,
    charged: usize,
    /// A `Cell`: `identity` gives one through `&self` (docs/heap2.md 6.4).
    next_identity: Cell<Identity>,
    /// The payloads of the large blocks (pointers: `raw_free` takes them back).
    larges: Vec<*mut u8>,
    /// The addresses of the `EXTERNAL` objects.
    externals: Vec<usize>,
    ops: [Option<ExternalOps>; EXTERNAL_KINDS],
    hints: Vec<(ClassId, u32)>,
    /// The instance variables of the objects that are not plain, by address; rebuilt by each
    /// collection, which treats an entry as part of its object.
    side: FxMap<usize, Vec<Value>>,
    pub stats: GcStats,
    /// The bytes that C code has got: the length each String had when the NUL after it was written.
    terminated: FxMap<usize, usize>,
    /// The handles of the objects a C extension has seen.
    pub handles: Handles,
}

impl Heap {
    pub fn new(cfg: Config) -> Heap {
        let space = Space::new(cfg.backing, cfg.reserve);
        let base = space.base();
        let soft_limit = (base + cfg.threshold_min).min(space.end());
        Heap {
            handles: Handles::default(),
            terminated: FxMap::default(),
            top: base,
            limit: if cfg.stress > 0 { base } else { soft_limit },
            soft_limit,
            range_check: space.backing() != Backing::FreshRanges,
            threshold_min: cfg.threshold_min,
            stress: cfg.stress,
            stress_calls: cfg.stress_calls,
            poison: cfg.poison && space.backing() != Backing::FreshRanges,
            allocs_since_gc: 0,
            gc_top: base,
            charged: 0,
            next_identity: Cell::new(1),
            larges: Vec::new(),
            externals: Vec::new(),
            ops: [None; EXTERNAL_KINDS],
            hints: Vec::new(),
            side: FxMap::default(),
            stats: GcStats::default(),
            space,
        }
    }

    pub fn backing(&self) -> Backing { self.space.backing() }
    pub fn stressed(&self) -> bool { self.stress > 0 }
    /// `Config::stress_calls`; constant false in a build that does not check.
    #[inline]
    pub fn stress_calls(&self) -> bool { CHECK && self.stress_calls }
    /// The bytes of the active space in use.
    pub fn used(&self) -> usize { self.top - self.space.base() }
    pub fn large_blocks(&self) -> usize { self.larges.len() }
    pub fn external_objects(&self) -> usize { self.externals.len() }

    /// `f` of the payload of each object of `T::KIND`, the oldest first.  (The dead that no collection found are among them.)
    pub fn each_external<T: External>(&mut self, f: &mut dyn FnMut(&mut T)) {
        for i in 0..self.externals.len() {
            let v = Value::from_addr(self.externals[i]);
            if let Some(d) = self.external_mut::<T>(v) {
                f(d);
            }
        }
    }
    /// The objects that are not plain and have instance variables.
    pub fn side_objects(&self) -> usize { self.side.len() }
    pub fn stats(&self) -> GcStats { GcStats { total_bytes: self.stats.total_bytes + (self.top - self.gc_top) + self.charged, ..self.stats } }

    // ---- allocation -------------------------------------------------------------------

    /// Should a collection run before an allocation of `bytes`?  The caller (`Vm::alloc`)
    /// collects if so and then allocates: the constructors below never collect.
    #[inline]
    pub fn due(&self, bytes: usize) -> bool { self.top + bytes > self.limit && self.due_slow(bytes) }

    #[cold]
    #[inline(never)]
    fn due_slow(&self, bytes: usize) -> bool { self.stress == 0 || self.allocs_since_gc >= self.stress || self.top + bytes > self.soft_limit }

    /// Counts `bytes` outside the spaces (a Rust payload's growth) as allocated.
    pub fn charge(&mut self, bytes: usize) {
        self.charged += bytes;
        self.limit = self.limit.saturating_sub(bytes);
        self.soft_limit = self.soft_limit.saturating_sub(bytes);
    }

    /// Makes the next allocation collect (`GC.start`).
    pub fn request_collection(&mut self) {
        self.limit = 0;
        self.soft_limit = 0;
    }

    /// `request_collection` for objects whose slots are out of line, which the collection puts
    /// back: not when the last one was just now (it copies everything alive).
    pub fn request_tidy(&mut self) {
        if (self.top - self.gc_top) + self.charged >= self.stats.live_bytes / 4 {
            self.request_collection();
        }
    }

    /// Never a GC point: past the limit it only makes the next `due` true (an allocation
    /// right after a collection, the growth of a payload).
    #[inline(always)]
    fn bump(&mut self, bytes: usize) -> usize {
        let p = self.top;
        if p + bytes > self.limit {
            return self.bump_slow(bytes);
        }
        self.top = p + bytes;
        p
    }

    #[cold]
    #[inline(never)]
    fn bump_slow(&mut self, bytes: usize) -> usize {
        let p = self.top;
        assert!(p + bytes <= self.space.end(), "garuby: the heap is full ({} bytes in use)", self.used());
        self.allocs_since_gc += 1;
        self.top = p + bytes;
        p
    }

    /// Writes a header (identity 0) as its two words.  `shape`: the id and `SHAPE_FROZEN`.
    #[inline(always)]
    fn header(p: usize, class: ClassId, shape: u32, kind: Kind, flags: u8, words: usize) {
        debug_assert!(words <= u16::MAX as usize && shape & SHAPE_PLACE == 0);
        let shape = if matches!(kind, Kind::Plain) { shape } else { shape | SHAPE_SIDE };
        let w = Self::header_words(class, shape, kind, flags, words);
        wr(p, w[0]);
        wr(p + 8, w[1]);
    }

    /// The header of an Array (`Tag::UTF8`, no bits) or a String with the tag.
    #[inline(always)]
    fn header_tagged(p: usize, class: ClassId, kind: Kind, flags: u8, tag: Tag) {
        let w = Self::header_words(class, crate::shape::ROOT | SHAPE_SIDE, kind, flags, INDEXED_BYTES / 8);
        wr(p, w[0]);
        wr(p + 8, w[1] | (tag.0 & TAG_BITS) as u64);
    }

    /// The two words of a header (identity 0).  Machine code that makes an object in line
    /// writes these (docs/jit.md 5.15): `plain_header`.
    #[inline(always)]
    const fn header_words(class: ClassId, shape: u32, kind: Kind, flags: u8, words: usize) -> [u64; 2] {
        const { assert!(OFF_SHAPE < 8 && OFF_KIND >= 8 && OFF_WORDS >= 8 && OFF_IDENTITY >= 8 && HEADER_BYTES == 16 && cfg!(target_endian = "little")) };
        [(class.0 as u64) << (8 * OFF_CLASS) | (shape as u64) << (8 * OFF_SHAPE), (kind as u64) << (8 * (OFF_KIND - 8)) | (flags as u64) << (8 * (OFF_FLAGS - 8)) | (words as u64) << (8 * (OFF_WORDS - 8))]
    }

    /// The header `new_object(class, ROOT, cap)` writes (`cap` at least `MIN_SLOTS`); its
    /// slots, all nil, follow at `OFF_SLOTS`, and it bumps `object_bytes(cap)`.
    /// What `new_array(ARRAY, ..)` of `n` elements (`string`: `new_string(STRING, ..)` of `n`
    /// bytes, with the tag) writes but the payload, for machine code that makes a literal in line: the
    /// header's two words, the block's header (at `INDEXED_BYTES`; the payload follows it, and
    /// `INDEXED_PTR` has its address), the block's capacity in words.  `INDEXED_LEN` is `n` as
    /// a Fixnum, and the bump is `array_bytes` of the capacity.  None: the block is large.
    pub const fn literal_words(string: Option<Tag>, n: usize) -> Option<([u64; 2], u64, usize)> {
        let cap = if string.is_some() { n.div_ceil(8) } else { n };
        if cap >= LARGE_BYTES / 8 {
            return None;
        }
        let (class, kind, block, tag) = match string {
            Some(t) => (ClassId::STRING, Kind::String, Kind::Bytes, t.0),
            None => (ClassId::ARRAY, Kind::Array, Kind::Elems, 0),
        };
        let [a, b] = Self::header_words(class, crate::shape::ROOT | SHAPE_SIDE, kind, 0, INDEXED_BYTES / 8);
        Some(([a, b | (tag & TAG_BITS) as u64], BlockHeader::new(block, 1 + cap).bits(), cap))
    }

    pub const fn plain_header(class: ClassId, cap: usize) -> [u64; 2] { Self::header_words(class, crate::shape::ROOT, Kind::Plain, 0, HEADER_WORDS + cap) }

    /// Where the bytes of String `v` are, for C code (docs/cext.md 3): in a block that does not
    /// move, with room for `need` bytes and the NUL that is after the String's own.
    pub fn string_pinned(&mut self, v: Value, need: usize) -> usize {
        let a = self.expect(v, Kind::String);
        let (p, len): (usize, usize) = (rd(a + INDEXED_PTR), Self::len_at(a));
        let flags = rd::<u8>(a + OFF_FLAGS);
        let room = need.max(len).checked_add(1).expect("a String too large").div_ceil(8);
        let p = if flags & LARGE != 0 && room <= block_cap(p) {
            p
        } else {
            let b = self.new_large(Kind::Bytes, room.max(if need > len { block_cap(p) } else { 0 }));
            copy_words(p, b, len.div_ceil(8));
            wr(a + INDEXED_PTR, b);
            wr(a + OFF_FLAGS, flags | LARGE);
            b
        };
        // Once for a length: C may have written past it since (it sets the length after).
        if self.terminated.insert(p, len) != Some(len) {
            wr(p + len, 0u8);
        }
        p
    }

    /// The NUL after String `v`, whose bytes `string_pinned` gave, whatever C or Ruby wrote there.
    pub fn string_terminate(&mut self, v: Value) {
        let a = self.expect(v, Kind::String);
        wr(rd::<usize>(a + INDEXED_PTR) + Self::len_at(a), 0u8);
    }

    /// The length of String `v` is `n`, within its capacity (C code wrote the bytes).
    pub fn string_set_len(&mut self, v: Value, n: usize) {
        let a = self.expect(v, Kind::String);
        let p: usize = rd(a + INDEXED_PTR);
        assert!(n < block_cap(p) * 8, "a String of {n} bytes in a buffer of {}", block_cap(p) * 8);
        wr(a + INDEXED_LEN, Value::from_len(n));
        wr(p + n, 0u8);
        self.terminated.insert(p, n);
    }

    /// A block of `cap` words in the space, or on the large list: (its payload, large?).
    fn new_block(&mut self, kind: Kind, cap: usize) -> (usize, bool) {
        if cap < LARGE_BYTES / 8 || kind == Kind::Slots {
            let b = self.bump(BLOCK_BYTES + cap * 8);
            wr(b, BlockHeader::new(kind, 1 + cap));
            (b + BLOCK_BYTES, false)
        } else {
            (self.new_large(kind, cap), true)
        }
    }

    /// A block of `cap` words outside the spaces: it does not move.
    fn new_large(&mut self, kind: Kind, cap: usize) -> usize {
        // (compared in words: `cap * 8` of a length near usize::MAX wraps)
        let bytes = cap.checked_mul(8).and_then(|n| n.checked_add(LARGE_PREFIX)).expect("a heap block too large");
        let ptr = mem::raw_alloc(bytes, 8);
        let a = ptr.addr();
        wr(a, cap);
        wr(a + 8, BlockHeader::new(kind, 0));
        self.larges.push(ptr.wrapping_add(LARGE_PREFIX));
        self.charge(bytes);
        a + LARGE_PREFIX
    }

    pub(super) fn free_large(p: *mut u8) { mem::raw_free(p.wrapping_sub(LARGE_PREFIX), LARGE_PREFIX + block_cap(p.addr()) * 8, 8) }

    pub const fn object_bytes(cap: usize) -> usize { HEADER_BYTES + (if cap < MIN_SLOTS { MIN_SLOTS } else { cap }) * 8 }
    /// What an Array of `cap` elements bumps, for `due` (a large block is not bumped: it charges).
    pub const fn array_bytes(cap: usize) -> usize { INDEXED_BYTES + if cap < LARGE_BYTES / 8 { BLOCK_BYTES + cap * 8 } else { 0 } }
    pub const fn string_bytes(cap: usize) -> usize { Self::array_bytes(cap.div_ceil(8)) }
    pub const fn env_bytes(vars: usize) -> usize { ENV_VARS + vars * 8 }
    pub const FLOAT_BYTES: usize = HEADER_BYTES + 8;
    pub const RANGE_BYTES: usize = HEADER_BYTES + 24;
    pub const FIBER_BYTES: usize = HEADER_BYTES + 8;
    /// The object of a Rust payload (what the payload charges is not bumped).
    pub const EXTERNAL_BYTES: usize = HEADER_BYTES + 8;

    /// A plain object with `cap` slots (the class's hint), all nil.
    #[inline]
    pub fn new_object(&mut self, class: ClassId, shape: u32, cap: usize) -> Value {
        let cap = cap.max(MIN_SLOTS);
        assert!(cap <= MAX_SLOTS && shape & SHAPE_PLACE == 0);
        let p = self.bump(HEADER_BYTES + cap * 8);
        Self::header(p, class, shape, Kind::Plain, 0, HEADER_WORDS + cap);
        slice_mut::<Value>(p + OFF_SLOTS, cap).fill(Value::NIL);
        Value::from_addr(p)
    }

    /// An Array or String with a block of `cap` words: right behind it in the same bump, or large.
    #[inline(always)]
    fn new_indexed(&mut self, class: ClassId, kind: Kind, block: Kind, cap: usize, len: usize, tag: Tag) -> usize {
        if cap >= LARGE_BYTES / 8 {
            return self.new_indexed_large(class, kind, block, cap, len, tag);
        }
        let p = self.bump(INDEXED_BYTES + BLOCK_BYTES + cap * 8);
        Self::header_tagged(p, class, kind, 0, tag);
        wr(p + INDEXED_PTR, p + INDEXED_BYTES + BLOCK_BYTES);
        wr(p + INDEXED_LEN, Value::from_len(len));
        wr(p + INDEXED_BYTES, BlockHeader::new(block, 1 + cap));
        p
    }

    #[cold]
    #[inline(never)]
    fn new_indexed_large(&mut self, class: ClassId, kind: Kind, block: Kind, cap: usize, len: usize, tag: Tag) -> usize {
        let p = self.bump(INDEXED_BYTES);
        let (b, _) = self.new_block(block, cap);
        Self::header_tagged(p, class, kind, LARGE, tag);
        wr(p + INDEXED_PTR, b);
        wr(p + INDEXED_LEN, Value::from_len(len));
        p
    }

    #[inline]
    pub fn new_array(&mut self, class: ClassId, elems: &[Value]) -> Value {
        let p = self.new_indexed(class, Kind::Array, Kind::Elems, elems.len(), elems.len(), Tag::UTF8);
        slice_mut::<Value>(rd(p + INDEXED_PTR), elems.len()).copy_from_slice(elems);
        Value::from_addr(p)
    }

    /// An Array of `n` elements, element `i` being `f(i)`.
    #[inline]
    pub fn new_array_from(&mut self, class: ClassId, n: usize, mut f: impl FnMut(usize) -> Value) -> Value {
        let p = self.new_indexed(class, Kind::Array, Kind::Elems, n, n, Tag::UTF8);
        for (i, e) in slice_mut::<Value>(rd(p + INDEXED_PTR), n).iter_mut().enumerate() {
            *e = f(i);
        }
        Value::from_addr(p)
    }

    pub fn new_array_with_capacity(&mut self, class: ClassId, cap: usize) -> Value { Value::from_addr(self.new_indexed(class, Kind::Array, Kind::Elems, cap, 0, Tag::UTF8)) }

    #[inline]
    pub fn new_string(&mut self, class: ClassId, bytes: &[u8]) -> Value { self.new_string_tagged(class, bytes, Tag::UTF8) }

    #[inline]
    pub fn new_string_tagged(&mut self, class: ClassId, bytes: &[u8], tag: Tag) -> Value {
        let p = self.new_indexed(class, Kind::String, Kind::Bytes, bytes.len().div_ceil(8), bytes.len(), tag);
        slice_mut::<u8>(rd(p + INDEXED_PTR), bytes.len()).copy_from_slice(bytes);
        Value::from_addr(p)
    }

    #[inline]
    pub fn new_string_with_capacity(&mut self, class: ClassId, cap: usize) -> Value { Value::from_addr(self.new_indexed(class, Kind::String, Kind::Bytes, cap.div_ceil(8), 0, Tag::UTF8)) }

    /// An environment of `vars` variables, all nil.
    #[inline]
    pub fn new_env(&mut self, class: ClassId, parent: Value, vars: usize) -> Value {
        assert!(vars <= MAX_ENV_VARS);
        let p = self.bump(ENV_VARS + vars * 8);
        Self::header(p, class, crate::shape::ROOT, Kind::Env, 0, ENV_VARS / 8 + vars);
        wr(p + ENV_PARENT, parent);
        slice_mut::<Value>(p + ENV_VARS, vars).fill(Value::NIL);
        Value::from_addr(p)
    }

    /// An object of an in-line kind without a struct: `vals` (as many as `Kind::inline_values`), then `raw`.
    fn new_inline(&mut self, kind: Kind, class: ClassId, shape: u32, vals: &[Value], raw: &[u64]) -> Value {
        assert!(kind.inline_values() == Some(vals.len()), "{kind:?} does not start with {} values", vals.len());
        let words = HEADER_WORDS + vals.len() + raw.len();
        let p = self.bump(words * 8);
        Self::header(p, class, shape, kind, 0, words);
        slice_mut::<Value>(p + OFF_SLOTS, vals.len()).copy_from_slice(vals);
        slice_mut::<u64>(p + OFF_SLOTS + vals.len() * 8, raw.len()).copy_from_slice(raw);
        Value::from_addr(p)
    }

    /// A Float that is not a flonum.
    pub fn new_float(&mut self, class: ClassId, d: f64) -> Value { self.new_inline(Kind::Float, class, SHAPE_FROZEN, &[], &[d.to_bits()]) }

    pub fn new_range(&mut self, class: ClassId, begin: Value, end: Value, exclusive: bool) -> Value { self.new_inline(Kind::Range, class, SHAPE_FROZEN, &[begin, end], &[exclusive as u64]) }

    /// A Fiber: its index in the table of fibers (fiber.rs), which does not move.
    pub fn new_fiber(&mut self, class: ClassId, index: u32) -> Value { self.new_inline(Kind::Fiber, class, crate::shape::ROOT, &[], &[index as u64]) }

    pub const fn inline_bytes<T: Inline>() -> usize { HEADER_BYTES + size_of::<T>() }

    /// A Proc, a Method or a Binding: the header and `data`.
    pub fn new_inline_of<T: Inline>(&mut self, class: ClassId, data: &T) -> Value {
        let p = self.bump(Self::inline_bytes::<T>());
        Self::header(p, class, crate::shape::ROOT, T::KIND, 0, HEADER_WORDS + size_of::<T>() / 8);
        wr(p + OFF_SLOTS, *data);
        Value::from_addr(p)
    }

    pub fn new_proc(&mut self, class: ClassId, data: &ProcData) -> Value { self.new_inline_of(class, data) }
    pub fn new_method(&mut self, class: ClassId, data: &MethodData) -> Value { self.new_inline_of(class, data) }
    pub fn new_binding(&mut self, class: ClassId, data: &BindingData) -> Value { self.new_inline_of(class, data) }

    /// An object that owns `payload`: the heap drops it when the object is not copied.
    pub fn new_external<T: External>(&mut self, class: ClassId, boxed: Box<T>) -> Value {
        let k = external_index(T::KIND as u8).expect("not an external kind");
        match &self.ops[k] {
            Some(o) => assert!(o.type_id == TypeId::of::<T>(), "two payload types for {:?}", T::KIND),
            None => {
                self.ops[k] = Some(ExternalOps {
                    type_id: TypeId::of::<T>(),
                    drop: drop_payload::<T>,
                    trace: |p, f| payload_mut::<T>(p).trace(f),
                    bytes: |p| size_of::<T>() + payload::<T>(p).bytes(),
                })
            }
        }
        self.charge(size_of::<T>() + boxed.bytes());
        let p = self.bump(HEADER_BYTES + 8);
        Self::header(p, class, if T::FROZEN { SHAPE_FROZEN } else { crate::shape::ROOT }, T::KIND, EXTERNAL, HEADER_WORDS + 1);
        wr(p + OFF_SLOTS, Box::into_raw(boxed).cast::<u8>());
        self.externals.push(p);
        Value::from_addr(p)
    }

    // ---- access -----------------------------------------------------------------------

    /// The address of `v`'s object.
    #[inline(always)]
    fn obj(&self, v: Value) -> usize {
        let a = v.addr();
        if !v.is_ref() || CHECK && self.range_check && !(self.space.base() <= a && a < self.top) {
            not_current(v);
        }
        a
    }

    /// The address of `v`'s object if it is of `kind`.
    #[inline(always)]
    fn obj_of(&self, v: Value, kind: Kind) -> Option<usize> {
        if !v.is_ref() {
            return None;
        }
        let a = self.obj(v);
        (rd::<u8>(a + OFF_KIND) == kind as u8).then_some(a)
    }

    #[inline(always)]
    fn expect(&self, v: Value, kind: Kind) -> usize {
        match self.obj_of(v, kind) {
            Some(a) => a,
            None => not_a(v, kind),
        }
    }

    /// A checking build with a space that does not fault: `v` is no reference, or one into the
    /// space in use.  Otherwise true.
    #[inline(always)]
    pub fn is_current(&self, v: Value) -> bool { !(CHECK && self.range_check) || !v.is_ref() || self.space.base() <= v.addr() && v.addr() < self.top }

    #[inline]
    pub fn class(&self, v: Value) -> ClassId { ClassId(rd(self.obj(v) + OFF_CLASS)) }
    pub fn set_class(&mut self, v: Value, c: ClassId) { wr(self.obj(v) + OFF_CLASS, c.0) }
    #[inline]
    pub fn shape(&self, v: Value) -> u32 { rd(self.obj(v) + OFF_SHAPE) }
    /// Sets the shape id and the frozen bit; `SHAPE_EXT` and `SHAPE_SIDE` stay as the object is.
    #[inline]
    pub fn set_shape(&mut self, v: Value, shape: u32) {
        let a = self.obj(v);
        wr(a + OFF_SHAPE, shape & !SHAPE_PLACE | rd::<u32>(a + OFF_SHAPE) & SHAPE_PLACE);
    }
    pub fn kind(&self, v: Value) -> Kind {
        match KINDS.get(rd::<u8>(self.obj(v) + OFF_KIND) as usize) {
            Some(&k) => k,
            None => not_current(v),
        }
    }
    /// `v` is an object of `kind` (false for what is not an object).
    #[inline]
    pub fn is_a(&self, v: Value, kind: Kind) -> bool { self.obj_of(v, kind).is_some() }

    /// The identity, given at the first call.  `&self`: it writes the header's word, which no
    /// slice an accessor hands out covers, and the counter (docs/heap2.md 6.4).
    pub fn identity(&self, v: Value) -> Identity {
        let a = self.obj(v);
        let id: Identity = rd(a + OFF_IDENTITY);
        if id != 0 {
            return if id & HANDLE == 0 { id } else { self.handle_identity(id) };
        }
        let id = self.take_identity();
        wr(a + OFF_IDENTITY, id);
        id
    }

    fn take_identity(&self) -> Identity {
        let id = self.next_identity.get();
        self.next_identity.set(id.checked_add(1).filter(|n| n & HANDLE == 0).expect("garuby: too many objects were given an identity (object_id, identity hash)"));
        id
    }

    /// The identity of an object with a handle: its cell has it.
    #[cold]
    #[inline(never)]
    fn handle_identity(&self, word: Identity) -> Identity {
        let id = self.handles.identity(word & !HANDLE);
        if id.get() == 0 {
            id.set(self.take_identity());
        }
        id.get()
    }

    /// The handle of the object `v`, made at the first call (docs/cext.md 1).  Not a GC point.
    #[inline(always)]
    pub fn handle(&mut self, v: Value) -> u64 {
        let a = self.obj(v);
        let id: Identity = rd(a + OFF_IDENTITY);
        if id & HANDLE != 0 {
            return self.handles.word(id & !HANDLE);
        }
        self.new_handle(v, id)
    }

    #[inline(never)]
    fn new_handle(&mut self, v: Value, id: Identity) -> u64 {
        let i = self.handles.add(v, id);
        wr(v.addr() + OFF_IDENTITY, i | HANDLE);
        self.charge(HANDLE_BYTES);
        self.handles.word(i)
    }

    /// (address, count) of a plain object's slots.
    #[inline(always)]
    fn slots_at(a: usize) -> (usize, usize) {
        if rd::<u32>(a + OFF_SHAPE) & SHAPE_EXT == 0 {
            (a + OFF_SLOTS, rd::<u16>(a + OFF_WORDS) as usize - HEADER_WORDS)
        } else {
            let p = rd::<usize>(a + OFF_SLOTS);
            (p, block_cap(p))
        }
    }

    #[inline(always)]
    fn is_plain(a: usize) -> bool { rd::<u8>(a + OFF_KIND) == Kind::Plain as u8 }

    /// The instance variables' slots.  A plain object's: as many as its capacity, the unused
    /// ones nil (the count is the shape's, `Shapes::len`).  Another object's: as many as it has
    /// (docs/heap2.md 6.4.1).
    #[inline]
    pub fn slots(&self, v: Value) -> &[Value] {
        let a = self.obj(v);
        if !Self::is_plain(a) {
            return self.side_slots(a);
        }
        let (p, n) = Self::slots_at(a);
        slice(p, n)
    }

    #[inline]
    pub fn slots_mut(&mut self, v: Value) -> &mut [Value] {
        let a = self.obj(v);
        if !Self::is_plain(a) {
            return self.side_slots_mut(a);
        }
        let (p, n) = Self::slots_at(a);
        slice_mut(p, n)
    }

    #[cold]
    #[inline(never)]
    fn side_slots(&self, a: usize) -> &[Value] { self.side.get(&a).map_or(&[], |s| s) }

    #[cold]
    #[inline(never)]
    fn side_slots_mut(&mut self, a: usize) -> &mut [Value] { self.side.get_mut(&a).map_or(Default::default(), |s| s) }

    /// Stores `x` in slot `i`, the slot of the name just added (the caller sets the shape that
    /// has it).  Not a GC point.  True if a plain object's slots are out of line after it: the
    /// caller then tells the class (`Vm::note_slots(class, i + 1)`, docs/heap2.md 6.4.2).
    pub fn push_slot(&mut self, v: Value, i: usize, x: Value) -> bool {
        let a = self.obj(v);
        if !Self::is_plain(a) {
            let s = self.side.entry(a).or_default();
            debug_assert!(i == s.len());
            let before = s.capacity();
            s.push(x);
            let grown = (s.capacity() - before) * 8;
            self.charge(grown);
            return false;
        }
        if i >= Self::slots_at(a).1 {
            self.grow_slots(v, i + 1);
        }
        wr(Self::slots_at(a).0 + i * 8, x);
        rd::<u32>(a + OFF_SHAPE) & SHAPE_EXT != 0
    }

    /// `push_slot` and `set_shape` in one (the cached transition of an ivar set).
    #[inline(always)]
    pub fn push_slot_to(&mut self, v: Value, i: usize, x: Value, shape: u32) -> bool {
        let a = self.obj(v);
        if !Self::is_plain(a) || i >= Self::slots_at(a).1 {
            self.set_shape(v, shape);
            return self.push_slot(v, i, x);
        }
        let old: u32 = rd(a + OFF_SHAPE);
        wr(a + OFF_SHAPE, shape & !SHAPE_PLACE | old & SHAPE_PLACE);
        wr(Self::slots_at(a).0 + i * 8, x);
        old & SHAPE_EXT != 0
    }

    /// Takes slot `i` of the `n` in use out; the ones after it move down.
    pub fn remove_slot(&mut self, v: Value, i: usize, n: usize) -> Value {
        let a = self.obj(v);
        if !Self::is_plain(a) {
            let s = self.side.get_mut(&a).expect("no such slot");
            debug_assert!(n == s.len());
            let x = s.remove(i);
            if s.is_empty() {
                self.side.remove(&a);
            }
            return x;
        }
        let (p, cap) = Self::slots_at(a);
        let s = slice_mut::<Value>(p, cap);
        let x = s[i];
        s.copy_within(i + 1..n, i);
        s[n - 1] = Value::NIL;
        x
    }

    /// `to` gets the shape (not frozen) and the slots of `from`, an object of the same kind:
    /// `dup`.  Not a GC point.
    pub fn copy_slots(&mut self, from: Value, to: Value) {
        let (f, t) = (self.obj(from), self.obj(to));
        assert!(Self::is_plain(f) == Self::is_plain(t), "copy_slots between a plain object and another");
        if Self::is_plain(f) {
            let n = Self::slots_at(f).1;
            self.grow_slots(to, n);
            let (p, cap) = Self::slots_at(t);
            copy_words(Self::slots_at(f).0, p, n);
            slice_mut::<Value>(p + n * 8, cap - n).fill(Value::NIL);
        } else if !self.side.is_empty() {
            self.copy_side(f, t);
        }
        wr(t + OFF_SHAPE, rd::<u32>(f + OFF_SHAPE) & !(SHAPE_FROZEN | SHAPE_PLACE) | rd::<u32>(t + OFF_SHAPE) & SHAPE_PLACE);
    }

    /// Has `v`, an object that is not plain, instance variables?
    #[inline]
    pub fn has_side(&self, v: Value) -> bool { !self.side.is_empty() && self.side.contains_key(&self.obj(v)) }

    #[inline(never)]
    fn copy_side(&mut self, f: usize, t: usize) {
        if let Some(s) = self.side.get(&f).cloned() {
            self.charge(s.capacity() * 8);
            self.side.insert(t, s);
        } else {
            self.side.remove(&t);
        }
    }

    /// Makes room for `cap` slots: past what the object has, they move to a block and the
    /// shape gets `SHAPE_EXT` (the next collection puts them back in line).  Not a GC point.
    pub fn grow_slots(&mut self, v: Value, cap: usize) {
        let a = self.expect(v, Kind::Plain);
        let (p, n) = Self::slots_at(a);
        if cap <= n {
            return;
        }
        assert!(cap <= MAX_SLOTS, "garuby: an object with more than {MAX_SLOTS} instance variables");
        let cap = cap.max(n * 2).min(MAX_SLOTS);
        let (b, _) = self.new_block(Kind::Slots, cap);
        copy_words(p, b, n);
        slice_mut::<Value>(b + n * 8, cap - n).fill(Value::NIL);
        wr(a + OFF_SLOTS, b);
        wr(a + OFF_SHAPE, rd::<u32>(a + OFF_SHAPE) | SHAPE_EXT);
    }

    // ---- the fast paths (docs/heap2.md 4.5; docs/unsafe.md 4, #22).  In a release build they
    // test nothing: what the caller compared (a shape, the class Array) or the compiler laid
    // out (an environment) is the test.  A checking build asserts it.

    /// Slot `i` of a plain object whose slots are in line: the caller compared its shape word
    /// with a shape that has slot `i` and neither `SHAPE_EXT` nor `SHAPE_SIDE`.
    #[inline(always)]
    pub fn slot(&self, v: Value, i: usize) -> Value {
        let a = self.obj(v);
        if CHECK {
            Self::check_slot(a, i);
        }
        rd(a + OFF_SLOTS + i * 8)
    }

    /// As `slot`.
    #[inline(always)]
    pub fn set_slot(&mut self, v: Value, i: usize, x: Value) {
        let a = self.obj(v);
        if CHECK {
            Self::check_slot(a, i);
        }
        wr(a + OFF_SLOTS + i * 8, x)
    }

    fn check_slot(a: usize, i: usize) {
        let h: Header = rd(a);
        assert!(h.kind == Kind::Plain as u8 && h.shape & SHAPE_PLACE == 0 && i < h.words as usize - HEADER_WORDS, "slot {i} of {a:#x}: kind {}, shape {:#x}, {} words", h.kind, h.shape, h.words);
    }

    /// The environment around `e`, an environment (the compiler's `get_local` / `set_local`).
    #[inline(always)]
    pub fn env_outer(&self, e: Value) -> Value {
        let a = self.obj(e);
        if CHECK {
            Self::check_env(a, 0);
        }
        rd(a + ENV_PARENT)
    }

    /// Variable `i` of the environment `e` (the compiler's index).
    #[inline(always)]
    pub fn env_var(&self, e: Value, i: usize) -> Value {
        let a = self.obj(e);
        if CHECK {
            Self::check_env(a, i);
        }
        rd(a + ENV_VARS + i * 8)
    }

    /// As `env_var`.
    #[inline(always)]
    pub fn set_env_var(&mut self, e: Value, i: usize, x: Value) {
        let a = self.obj(e);
        if CHECK {
            Self::check_env(a, i);
        }
        wr(a + ENV_VARS + i * 8, x)
    }

    fn check_env(a: usize, i: usize) {
        let h: Header = rd(a);
        assert!(h.kind == Kind::Env as u8 && i < h.words as usize - ENV_VARS / 8, "variable {i} of {a:#x}: kind {}, {} words", h.kind, h.words);
    }

    /// The elements of `v`, whose class the caller found to be `ClassId::ARRAY`: only an Array
    /// has that class (`set_class` gives an object a singleton class of its own class).
    #[inline(always)]
    pub fn elems(&self, v: Value) -> &[Value] {
        let a = self.obj(v);
        if CHECK {
            assert!(rd::<u8>(a + OFF_KIND) == Kind::Array as u8, "class Array, kind {}", rd::<u8>(a + OFF_KIND));
        }
        slice(rd(a + INDEXED_PTR), Self::len_at(a))
    }

    /// As `elems`.
    #[inline(always)]
    pub fn elems_mut(&mut self, v: Value) -> &mut [Value] {
        let a = self.obj(v);
        if CHECK {
            assert!(rd::<u8>(a + OFF_KIND) == Kind::Array as u8, "class Array, kind {}", rd::<u8>(a + OFF_KIND));
        }
        slice_mut(rd(a + INDEXED_PTR), Self::len_at(a))
    }

    /// (class, shape id) of the objects the last collections put back in line: the class's hint
    /// should be at least the shape's count (`Vm::collect`, docs/heap2.md 6.4).
    pub fn take_slot_hints(&mut self) -> Vec<(ClassId, u32)> { std::mem::take(&mut self.hints) }

    #[inline(always)]
    pub(super) fn len_at(a: usize) -> usize { rd::<Value>(a + INDEXED_LEN).as_len() }

    #[inline]
    pub fn array(&self, v: Value) -> Option<&[Value]> {
        let a = self.obj_of(v, Kind::Array)?;
        Some(slice(rd(a + INDEXED_PTR), Self::len_at(a)))
    }

    #[inline]
    pub fn array_mut(&mut self, v: Value) -> Option<&mut [Value]> {
        let a = self.obj_of(v, Kind::Array)?;
        Some(slice_mut(rd(a + INDEXED_PTR), Self::len_at(a)))
    }

    /// Changes the elements of Array `v` (the length too).  Not a GC point: growth bumps, past
    /// the limit if it must, and the next allocation collects.
    #[inline]
    pub fn with_array<R>(&mut self, v: Value, f: impl FnOnce(&mut ArrayBuf) -> R) -> R {
        let a = self.expect(v, Kind::Array);
        f(&mut Buf::new(self, a))
    }

    /// The elements `at` of Array `v` become those of another Array, `with`.  Not a GC point,
    /// as `with_array`.
    pub fn array_splice(&mut self, v: Value, at: std::ops::Range<usize>, with: Value) {
        let (a, w) = (self.expect(v, Kind::Array), self.expect(with, Kind::Array));
        // Another Array has another block, which a growth of this one leaves where it is.
        assert!(a != w, "array_splice of an Array into itself");
        let (p, n) = (rd(w + INDEXED_PTR), Self::len_at(w));
        Buf::<Value>::new(self, a).gap(at, n).copy_from_slice(slice(p, n));
    }

    pub fn array_capacity(&self, v: Value) -> usize { block_cap(rd(self.expect(v, Kind::Array) + INDEXED_PTR)) }

    /// Moves the payload of `a` to a block of at least `need` words (twice the old one).
    #[cold]
    #[inline(never)]
    pub(super) fn grow(&mut self, a: usize, block: Kind, used: usize, need: usize) {
        let p: usize = rd(a + INDEXED_PTR);
        let cap = need.max(block_cap(p) * 2).max(4);
        let (b, large) = self.new_block(block, cap);
        copy_words(p, b, used);
        // Nothing reads the old block again: a reader that still does sees it.
        if CHECK || self.poison {
            slice_mut::<u64>(p, used).fill(POISON);
        }
        wr(a + INDEXED_PTR, b);
        let f = rd::<u8>(a + OFF_FLAGS) & !LARGE;
        // The old block, if large, is unmarked at the next collection and freed.
        wr(a + OFF_FLAGS, if large { f | LARGE } else { f });
    }

    /// Room for `n` elements in all.  Not a GC point (as every growth).
    pub fn array_reserve(&mut self, v: Value, n: usize) {
        let a = self.expect(v, Kind::Array);
        if n > block_cap(rd(a + INDEXED_PTR)) {
            self.grow(a, Kind::Elems, Self::len_at(a), n);
        }
    }

    #[inline]
    pub fn array_push(&mut self, v: Value, x: Value) {
        let a = self.expect(v, Kind::Array);
        let len = Self::len_at(a);
        if len == block_cap(rd(a + INDEXED_PTR)) {
            self.grow(a, Kind::Elems, len, len + 1);
        }
        wr(rd::<usize>(a + INDEXED_PTR) + len * 8, x);
        wr(a + INDEXED_LEN, Value::from_len(len + 1));
    }

    pub fn array_extend(&mut self, v: Value, xs: &[Value]) {
        let a = self.expect(v, Kind::Array);
        let len = Self::len_at(a);
        self.array_reserve(v, len + xs.len());
        slice_mut::<Value>(rd::<usize>(a + INDEXED_PTR) + len * 8, xs.len()).copy_from_slice(xs);
        wr(a + INDEXED_LEN, Value::from_len(len + xs.len()));
    }

    pub fn array_pop(&mut self, v: Value) -> Option<Value> {
        let a = self.expect(v, Kind::Array);
        let len = Self::len_at(a).checked_sub(1)?;
        wr(a + INDEXED_LEN, Value::from_len(len));
        Some(rd(rd::<usize>(a + INDEXED_PTR) + len * 8))
    }

    /// Drops the elements from `n` on (the capacity stays).
    pub fn array_truncate(&mut self, v: Value, n: usize) {
        let a = self.expect(v, Kind::Array);
        if n < Self::len_at(a) {
            wr(a + INDEXED_LEN, Value::from_len(n));
        }
    }

    /// A new Array of the same class and elements.  Not a GC point: the caller checks `due` first.
    pub fn array_dup(&mut self, v: Value) -> Value {
        let a = self.expect(v, Kind::Array);
        let len = Self::len_at(a);
        let p = self.new_indexed(ClassId(rd(a + OFF_CLASS)), Kind::Array, Kind::Elems, len, len, Tag::UTF8);
        copy_words(rd(a + INDEXED_PTR), rd(p + INDEXED_PTR), len);
        Value::from_addr(p)
    }

    #[inline]
    pub fn string(&self, v: Value) -> Option<&[u8]> {
        let a = self.obj_of(v, Kind::String)?;
        Some(slice(rd(a + INDEXED_PTR), Self::len_at(a)))
    }

    #[inline(always)]
    fn put_tag(a: usize, t: Tag) { wr(a + OFF_TAG, rd::<u32>(a + OFF_TAG) & !TAG_BITS | t.0 & TAG_BITS) }

    /// The bytes of String `v` with its encoding and coderange.
    #[inline]
    pub fn str(&self, v: Value) -> Option<Str<'_>> {
        let a = self.obj_of(v, Kind::String)?;
        Some(Str { b: slice(rd(a + INDEXED_PTR), Self::len_at(a)), tag: Tag(rd(a + OFF_TAG)) })
    }

    /// The encoding and coderange of String `v`.
    #[inline]
    pub fn tag(&self, v: Value) -> Tag { Tag(rd(self.expect(v, Kind::String) + OFF_TAG)) }

    /// `t` must be true of the bytes (an unknown coderange always is).
    #[inline]
    pub fn set_tag(&mut self, v: Value, t: Tag) { Self::put_tag(self.expect(v, Kind::String), t) }

    /// The coderange of String `v`, which its header has after it.  `&self`: it writes the
    /// header's word, as `identity`.
    pub fn coderange(&self, v: Value) -> u32 {
        let a = self.expect(v, Kind::String);
        let t = Tag(rd(a + OFF_TAG));
        if t.cr() != crate::enc::CR_UNKNOWN {
            return t.cr();
        }
        let cr = t.enc().scan(slice(rd(a + INDEXED_PTR), Self::len_at(a)));
        Self::put_tag(a, Tag::new(t.enc(), cr));
        cr
    }

    /// The bytes of the String at `a` may change: nothing is known of them.
    #[inline(always)]
    fn forget_cr(a: usize) { wr(a + OFF_TAG, rd::<u32>(a + OFF_TAG) & !crate::enc::CR_ASCII) }

    #[inline]
    pub fn string_mut(&mut self, v: Value) -> Option<&mut [u8]> {
        let a = self.obj_of(v, Kind::String)?;
        Self::forget_cr(a);
        Some(slice_mut(rd(a + INDEXED_PTR), Self::len_at(a)))
    }

    /// Changes the bytes of String `v` (the length too); its coderange is unknown after it.  Not a
    /// GC point, as `with_array`.
    #[inline]
    pub fn with_string<R>(&mut self, v: Value, f: impl FnOnce(&mut StrBuf) -> R) -> R {
        let a = self.expect(v, Kind::String);
        if !self.terminated.is_empty() {
            self.terminated.remove(&rd(a + INDEXED_PTR));
        }
        Self::forget_cr(a);
        f(&mut Buf::new(self, a))
    }

    /// In bytes.
    pub fn string_capacity(&self, v: Value) -> usize { block_cap(rd(self.expect(v, Kind::String) + INDEXED_PTR)) * 8 }

    pub fn string_extend(&mut self, v: Value, bytes: &[u8]) {
        let a = self.expect(v, Kind::String);
        Self::forget_cr(a);
        let len = Self::len_at(a);
        let need = (len + bytes.len()).div_ceil(8);
        if need > block_cap(rd(a + INDEXED_PTR)) {
            self.grow(a, Kind::Bytes, len.div_ceil(8), need);
        }
        slice_mut::<u8>(rd::<usize>(a + INDEXED_PTR) + len, bytes.len()).copy_from_slice(bytes);
        wr(a + INDEXED_LEN, Value::from_len(len + bytes.len()));
    }

    /// `to << from`, both Strings (`from` may be `to`), and the tag of the result.  Not a GC point,
    /// as `string_extend`.
    #[inline]
    pub fn string_append(&mut self, to: Value, from: Value, tag: Tag) {
        let (t, f) = (self.expect(to, Kind::String), self.expect(from, Kind::String));
        let (n, k) = (Self::len_at(t), Self::len_at(f));
        if n + k > block_cap(rd(t + INDEXED_PTR)) * 8 {
            return self.string_append_growing(to, from, tag);
        }
        copy_bytes(rd(f + INDEXED_PTR), rd::<usize>(t + INDEXED_PTR) + n, k);
        wr(t + INDEXED_LEN, Value::from_len(n + k));
        Self::put_tag(t, tag);
    }

    /// `string_append` past the capacity.  Not in it: the call costs the others their registers.
    #[inline(never)]
    fn string_append_growing(&mut self, to: Value, from: Value, tag: Tag) {
        let (t, k) = (to.addr(), self.string(from).map_or(0, <[u8]>::len));
        let n = Self::len_at(t);
        self.grow(t, Kind::Bytes, n.div_ceil(8), (n + k).div_ceil(8));
        // (`from`'s block is read after the growth, which moves it if it is `to`'s)
        self.string_append(to, from, tag);
    }

    /// A String of `class` with `n` bytes, which `fill` gives in order (all of them, or it is
    /// a panic): pieces of the program's and of other Strings of the heap, without a buffer.
    #[inline(always)]
    pub fn new_string_filled(&mut self, class: ClassId, n: usize, tag: Tag, fill: impl FnOnce(&mut Filler)) -> Value {
        let p = self.new_indexed(class, Kind::String, Kind::Bytes, n.div_ceil(8), n, tag);
        let to: usize = rd(p + INDEXED_PTR);
        let mut f = Filler { heap: self, to, end: to + n };
        fill(&mut f);
        assert!(f.to == f.end, "a new String is short of {} bytes", f.end - f.to);
        Value::from_addr(p)
    }

    /// A String of `class` with the bytes `start..end` of String `v`, in its encoding; `chars`: they
    /// are cut between characters.
    #[inline]
    pub fn new_string_part(&mut self, class: ClassId, v: Value, start: usize, end: usize, chars: bool) -> Value {
        let f = self.expect(v, Kind::String);
        assert!(start <= end && end <= Self::len_at(f), "the bytes {start}..{end} of a String of {}", Self::len_at(f));
        let n = end - start;
        let t = Tag(rd(f + OFF_TAG));
        let p = self.new_indexed(class, Kind::String, Kind::Bytes, n.div_ceil(8), n, if chars { t.part() } else { t.byte_part() });
        copy_bytes(rd::<usize>(f + INDEXED_PTR) + start, rd(p + INDEXED_PTR), n);
        Value::from_addr(p)
    }

    pub fn string_truncate(&mut self, v: Value, n: usize) {
        let a = self.expect(v, Kind::String);
        if n < Self::len_at(a) {
            self.terminated.remove(&rd(a + INDEXED_PTR));
            Self::put_tag(a, Tag(rd(a + OFF_TAG)).byte_part());
            wr(a + INDEXED_LEN, Value::from_len(n));
        }
    }

    pub fn string_dup(&mut self, v: Value) -> Value {
        let a = self.expect(v, Kind::String);
        let len = Self::len_at(a);
        let p = self.new_indexed(ClassId(rd(a + OFF_CLASS)), Kind::String, Kind::Bytes, len.div_ceil(8), len, Tag(rd(a + OFF_TAG)));
        copy_words(rd(a + INDEXED_PTR), rd(p + INDEXED_PTR), len.div_ceil(8));
        Value::from_addr(p)
    }

    #[inline]
    pub fn env_parent(&self, v: Value) -> Value { rd(self.expect(v, Kind::Env) + ENV_PARENT) }
    pub fn set_env_parent(&mut self, v: Value, parent: Value) { wr(self.expect(v, Kind::Env) + ENV_PARENT, parent) }

    #[inline]
    pub fn env_vars(&self, v: Value) -> &[Value] {
        let a = self.expect(v, Kind::Env);
        slice(a + ENV_VARS, rd::<u16>(a + OFF_WORDS) as usize - ENV_VARS / 8)
    }

    #[inline]
    pub fn env_vars_mut(&mut self, v: Value) -> &mut [Value] {
        let a = self.expect(v, Kind::Env);
        slice_mut(a + ENV_VARS, rd::<u16>(a + OFF_WORDS) as usize - ENV_VARS / 8)
    }

    pub fn inline_of<T: Inline>(&self, v: Value) -> Option<&T> { self.obj_of(v, T::KIND).map(|a| inline_ref(a + OFF_SLOTS)) }
    pub fn inline_of_mut<T: Inline>(&mut self, v: Value) -> Option<&mut T> { self.obj_of(v, T::KIND).map(|a| inline_mut(a + OFF_SLOTS)) }

    #[inline]
    pub fn proc(&self, v: Value) -> Option<&ProcData> { self.inline_of(v) }
    pub fn proc_mut(&mut self, v: Value) -> Option<&mut ProcData> { self.inline_of_mut(v) }
    pub fn method(&self, v: Value) -> Option<&MethodData> { self.inline_of(v) }
    pub fn binding(&self, v: Value) -> Option<&BindingData> { self.inline_of(v) }
    pub fn binding_mut(&mut self, v: Value) -> Option<&mut BindingData> { self.inline_of_mut(v) }

    /// A Fiber's index in the table of fibers.
    pub fn fiber(&self, v: Value) -> Option<u32> { self.obj_of(v, Kind::Fiber).map(|a| rd::<u64>(a + OFF_SLOTS) as u32) }

    pub fn float(&self, v: Value) -> Option<f64> { self.obj_of(v, Kind::Float).map(|a| f64::from_bits(rd(a + OFF_SLOTS))) }

    /// (begin, end, the end is excluded)
    pub fn range(&self, v: Value) -> Option<(Value, Value, bool)> { self.obj_of(v, Kind::Range).map(|a| (rd(a + OFF_SLOTS), rd(a + OFF_SLOTS + 8), rd::<u64>(a + OFF_SLOTS + 16) != 0)) }

    /// The address of the payload of `v` if it is a `T`.
    fn external_at<T: External>(&self, v: Value) -> Option<*mut u8> {
        let a = self.obj_of(v, T::KIND)?;
        let o = self.ops[external_index(T::KIND as u8)?].as_ref()?;
        o.is::<T>().then(|| rd(a + OFF_SLOTS))
    }

    pub fn external<T: External>(&self, v: Value) -> Option<&T> { self.external_at::<T>(v).map(payload) }
    pub fn external_mut<T: External>(&mut self, v: Value) -> Option<&mut T> { self.external_at::<T>(v).map(payload_mut) }

    /// Every object, in address order (a cold path: `ObjectSpace`, a singleton class's instance).
    pub fn each_object(&self, mut f: impl FnMut(Value)) {
        walk(self.space.base(), self.top, |a| {
            f(Value::from_addr(a));
            true
        })
    }

    /// How many objects (a walk: the statistics line).
    pub fn len(&self) -> usize {
        let mut n = 0;
        self.each_object(|_| n += 1);
        n
    }

    pub fn is_empty(&self) -> bool { self.top == self.space.base() }

    pub fn find_of_class(&self, c: ClassId) -> Option<Value> {
        let mut found = None;
        walk(self.space.base(), self.top, |a| {
            if rd::<u32>(a + OFF_CLASS) == c.0 {
                found = Some(Value::from_addr(a));
            }
            found.is_none()
        });
        found
    }

    // ---- collection -------------------------------------------------------------------

    /// Starts a collection: `Collector::forward` each root, then `finish`.  Nothing is
    /// allocated in between.
    pub fn start(&mut self) -> Collector {
        let to = self.space.to_space(self.top);
        let side = std::mem::take(&mut self.side).into_iter().collect();
        Collector::new(self.space.base(), self.top, to, std::mem::take(&mut self.larges), std::mem::take(&mut self.externals), self.ops, side, std::mem::take(&mut self.handles))
    }

    pub fn finish(&mut self, mut c: Collector) {
        c.drain();
        // Before the payloads of the dead are dropped: a `dfree` may look at no object.
        self.handles = std::mem::take(&mut c.handles);
        self.handles.settle(|v| c.reached(v).then(|| Value::from_addr(rd(v.addr()))));
        // The only work per dead object: the payloads of the two lists.
        let mut live = c.to_top - c.to_base;
        for old in std::mem::take(&mut c.externals) {
            let ops = external_index(rd(old + OFF_KIND)).and_then(|k| self.ops[k]).expect("the externals list");
            if rd::<u8>(old + OFF_FLAGS) & FORWARDED != 0 {
                let new: usize = rd(old);
                live += (ops.bytes)(rd(new + OFF_SLOTS));
                self.externals.push(new);
            } else {
                (ops.drop)(rd(old + OFF_SLOTS));
            }
        }
        for p in std::mem::take(&mut c.larges) {
            let f = p.addr() - BLOCK_BYTES + BLOCK_FLAGS;
            if rd::<u8>(f) & MARKED != 0 {
                wr(f, BLOCK);
                live += LARGE_PREFIX + block_cap(p.addr()) * 8;
                self.larges.push(p);
            } else {
                self.terminated.remove(&p.addr());
                Self::free_large(p);
            }
        }
        // The entries of the objects copied, under their new addresses; the others go.
        for (new, s) in std::mem::take(&mut c.side_done) {
            live += s.capacity() * 8;
            self.side.insert(new, s);
        }
        if self.poison {
            slice_mut::<u64>(c.from_base, (c.from_top - c.from_base) / 8).fill(POISON);
        }
        self.space.flip(c.to_base);
        self.stats.collections += 1;
        self.stats.total_bytes += (self.top - self.gc_top) + self.charged;
        self.stats.live_bytes = live;
        self.top = c.to_top;
        self.gc_top = c.to_top;
        self.charged = 0;
        self.allocs_since_gc = 0;
        self.soft_limit = (self.top + (live * THRESHOLD_FACTOR).max(self.threshold_min)).min(self.space.end());
        self.limit = if self.stress > 0 { self.space.base() } else { self.soft_limit };
        self.hints.append(&mut c.hints);
    }
}

impl Default for Heap {
    fn default() -> Self { Self::new(Config::default()) }
}

impl Drop for Heap {
    fn drop(&mut self) {
        for &a in &self.externals {
            if let Some(ops) = external_index(rd(a + OFF_KIND)).and_then(|k| self.ops[k]) {
                (ops.drop)(rd(a + OFF_SLOTS));
            }
        }
        for &p in &self.larges {
            Self::free_large(p);
        }
    }
}

/// What the header of the String at `a` says of its bytes is true (docs/encoding.md 1).
#[cfg(any(debug_assertions, feature = "gc_check"))]
pub(super) fn check_string(a: usize) {
    use crate::enc::{CR_ASCII, CR_BROKEN, CR_UNKNOWN};
    let (t, n) = (Tag(rd(a + OFF_TAG)), rd::<Value>(a + INDEXED_LEN).as_len());
    assert!(crate::enc::Enc::at(t.enc().index()).is_some(), "a String of the encoding {}", t.enc().index());
    let cr = t.cr();
    if cr != CR_UNKNOWN {
        let b: &[u8] = slice(rd(a + INDEXED_PTR), n);
        let is = t.enc().scan(b);
        assert!(is == cr || is == CR_ASCII && cr != CR_BROKEN, "a String of {} said to be {cr:#x} is {is:#x}: {:x?}", t.enc().name(), &b[..n.min(40)]);
    }
}
