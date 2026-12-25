/* garuby: CRuby's C API for C extensions, the C side (docs/cext.md).  rb_* are C functions over
 * the table `api` of Rust functions (src/cext/api.rs), because only C can take `...` and because
 * an error leaves an extension's C frames by longjmp: no jump here crosses a frame of Rust.
 * What a function does and says is CRuby's; much of it is from koruby's builtins/cext.c (the
 * same author). */
#include <ruby.h>
#include <ruby/re.h>
#include <ruby/thread_native.h>
#include <dlfcn.h>
#include <malloc.h>
#include <poll.h>
#include <setjmp.h>
#include <signal.h>
#include <sys/socket.h>

#define API __attribute__((visibility("default")))

/* The macros of ruby.h that have the names of functions here. */
#undef rb_intern
#undef rb_id2sym
#undef rb_define_method
#undef rb_define_private_method
#undef rb_define_protected_method
#undef rb_define_singleton_method
#undef rb_define_module_function
#undef rb_define_global_function
#undef rb_define_method_id
#undef rb_enc_mbcput
#undef ID2SYM
#define ID2SYM(id) (rb_id2sym)(id)

/* ---- the table (the order and names of src/cext/api.rs) ---- */
struct gcx_data { const rb_data_type_t *type; void *data; RUBY_DATA_FUNC dmark, dfree; VALUE flags; };
#define GCX_API(X) \
    X(VALUE, send, (VALUE recv, ID id, long argc, const VALUE *argv, VALUE blk, int how)) \
    X(VALUE, core, (VALUE klass, VALUE recv, ID id, long argc, const VALUE *argv, VALUE blk, int kw)) \
    X(VALUE, check_funcall, (VALUE recv, ID id, long argc, const VALUE *argv)) \
    X(VALUE, responds, (VALUE recv, ID id, int private_too)) \
    X(VALUE, yield_values, (long argc, const VALUE *argv, VALUE blk, int kw)) \
    X(VALUE, call_super, (long argc, const VALUE *argv, int kw)) \
    X(VALUE, block_proc, (void)) \
    X(VALUE, frame, (int what)) \
    X(void, set_keywords, (int kw)) \
    X(void, block_frame, (VALUE self, int method)) \
    X(ID, intern_name, (const char *p, long n)) \
    X(ID, find_name, (const char *p, long n)) \
    X(const char *, id_name, (ID id)) \
    X(VALUE, symbol_string, (ID id)) \
    X(VALUE, interned, (VALUE s)) \
    X(int, type_of, (VALUE v)) \
    X(VALUE, class_of, (VALUE v, int real)) \
    X(VALUE, is_a, (VALUE v, VALUE klass)) \
    X(VALUE, constant_or_nil, (const char *p, long n)) \
    X(VALUE, str_new, (const char *p, long n, int enc)) \
    X(char *, str_ptr, (VALUE s, long need)) \
    X(long, str_len, (VALUE s)) \
    X(void, str_set_len, (VALUE s, long n)) \
    X(void, str_modified, (VALUE s)) \
    X(void, str_terminate, (VALUE s)) \
    X(VALUE, str_dup, (VALUE s)) \
    X(long, str_capacity, (VALUE s)) \
    X(VALUE, str_cat, (VALUE s, const char *p, long n)) \
    X(int, str_enc, (VALUE s)) \
    X(void, str_set_enc, (VALUE s, int enc)) \
    X(int, str_coderange, (VALUE s, int look)) \
    X(int, enc_find, (const char *p, long n)) \
    X(ID, enc_name, (int i)) \
    X(int, enc_is, (int i, int what)) \
    X(int, enc_len, (int i, const char *p, long n)) \
    X(unsigned, enc_code, (int i, const char *p, long n)) \
    X(int, enc_code_len, (int i, unsigned c)) \
    X(VALUE, ary_new, (long n, const VALUE *p)) \
    X(long, ary_len, (VALUE a)) \
    X(VALUE, ary_entry, (VALUE a, long i)) \
    X(VALUE, ary_dup, (VALUE a)) \
    X(VALUE, ary_push, (VALUE a, VALUE x)) \
    X(int, ary_store, (VALUE a, long i, VALUE x)) \
    X(const VALUE *, ary_ptr, (VALUE a)) \
    X(VALUE, hash_new, (void)) \
    X(long, hash_len, (VALUE h)) \
    X(VALUE, hash_entry, (VALUE h, long i, int what)) \
    X(void, hash_iterating, (VALUE h, int by)) \
    X(VALUE, float_new, (double d)) \
    X(double, float_value, (VALUE v)) \
    X(VALUE, int_new, (long n)) \
    X(VALUE, uint_new, (unsigned long n)) \
    X(int, int_fits, (VALUE v)) \
    X(long, int_value, (VALUE v)) \
    X(VALUE, ivar_get, (VALUE o, ID id)) \
    X(VALUE, ivar_set, (VALUE o, ID id, VALUE v)) \
    X(VALUE, gvar_get, (ID id)) \
    X(VALUE, gvar_set, (ID id, VALUE v)) \
    X(VALUE, backref, (void)) \
    X(void, set_backref, (VALUE m)) \
    X(void, freeze, (VALUE o)) \
    X(int, frozen, (VALUE o)) \
    X(VALUE, define_module, (VALUE outer, ID id, VALUE super)) \
    X(VALUE, mix, (VALUE klass, VALUE module, int prepend)) \
    X(VALUE, def_method, (VALUE klass, ID id, void *f, int arity, int vis)) \
    X(VALUE, undef_method, (VALUE klass, ID id)) \
    X(VALUE, def_alloc, (VALUE klass, rb_alloc_func_t f)) \
    X(VALUE, allocate, (VALUE klass)) \
    X(int, data_class, (VALUE klass)) \
    X(VALUE, data_new, (VALUE klass, const rb_data_type_t *type, void *data, RUBY_DATA_FUNC dmark, RUBY_DATA_FUNC dfree)) \
    X(struct gcx_data *, data, (VALUE o)) \
    X(void, gc_mark, (VALUE v)) \
    X(int, during_gc, (void)) \
    X(void, gc_address, (VALUE *at, int add)) \
    X(void, gc_keep, (VALUE v)) \
    X(void *, buffer_new, (long n)) \
    X(void, buffer_free, (void *p)) \
    X(VALUE, take_error, (void)) \
    X(VALUE, again, (VALUE exc)) \
    X(int, error_tag, (VALUE exc)) \
    X(VALUE, check_ints, (void)) \
    X(VALUE, place, (void)) \
    X(VALUE, errinfo, (void)) \
    X(void, set_errinfo, (VALUE v)) \
    X(VALUE, break_tag, (VALUE tag)) \
    X(int, stack_is_low, (void)) \
    X(VALUE, require, (const char *p, long n)) \
    X(void *, resolve, (const char *feature, long n, const char *symbol, long len)) \
    X(long, io, (VALUE v, int what)) \
    X(void, io_set, (VALUE v, int what, long n)) \
    X(void, io_set_path, (VALUE v, VALUE path)) \
    X(VALUE, io_string, (VALUE v, int what)) \
    X(VALUE, poll, (const VALUE *fds, long n, long usec)) \
    X(void, malloced, (long n))
#define X(ret, name, args) ret (*name) args;
static struct gcx_api { GCX_API(X) } const *api;
#undef X
#define X(ret, name, args) #name " "
static const char api_names[] = GCX_API(X);
#undef X

#define RAISED ((VALUE)0x44)     /* what a function of the table returns for an error */

/* ---- rb_io_t: copies of what IOs are (docs/cext.md 10.1) ----
 * While Rust runs, the IO is as C wrote it; when C goes on, the copy is as the IO is.  So the functions of the table that
 * may run Ruby are wrapped (`HOOKED`; tools/check_cext_hooked.rb finds one that is not; `str_cat`, `ary_push` and `ivar_set` do for the `inspect`
 * in a FrozenError's message), and gcx_enter hands on what is written when an extension's function ends. */
struct io_copy {
    rb_io_t f;                  /* what C sees */
    struct io_copy *prev;
    int fd, mode, off;          /* what C was given: the differences from it are what C wrote */
    long waiting;
    VALUE pathv, ahead;
};
static __thread struct io_copy *ios;    /* of the fiber running, the innermost call's first; each lives in its call's buffers */
static const struct gcx_api *rust;      /* the table as it is */

static void
io_out(void)
{
    for (struct io_copy *c = ios; c; c = c->prev) {
        const VALUE io = c->f.self;
        if (c->f.fd != c->fd) rust->io_set(io, 0, c->fd = c->f.fd);
        if (c->f.mode != c->mode) { rust->io_set(io, 1, c->f.mode ^ c->mode); c->mode = c->f.mode; }
        if (c->f.rbuf.off != c->off) { rust->io_set(io, 2, c->f.rbuf.off - c->off); c->off = c->f.rbuf.off; }
        if (c->f.pathv != c->pathv) rust->io_set_path(io, c->pathv = c->f.pathv);
    }
}
/* `raised`: an error is pending, which no collection finds: nothing is made here, and who asks next gets what is read ahead */
static void
io_look(struct io_copy *c, bool raised)
{
    const VALUE io = c->f.self;
    c->f.fd = c->fd = (int)rust->io(io, 0);
    c->f.mode = c->mode = (int)rust->io(io, 1);
    c->f.wbuf.len = (int)rust->io(io, 3);
    const long n = rust->io(io, 4);
    if (n == 0 && c->waiting == 0 && c->f.rbuf.len == 0) return;      /* (as many bytes may be others) */
    if (raised) { c->waiting = -1; c->off = 0; c->f.rbuf = (struct rb_io_internal_buffer){ 0 }; return; }
    c->waiting = n;
    c->ahead = n > 0 ? rust->io_string(io, 1) : 0;
    c->f.rbuf = (struct rb_io_internal_buffer){ .ptr = n > 0 ? rust->str_ptr(c->ahead, 0) : NULL, .len = (int)n };
    c->off = 0;
}
/* the function whose copies are those after `had` ends */
static inline void io_leave(struct io_copy *had) { if (RB_UNLIKELY(ios != NULL)) { io_out(); ios = had; } }
static void io_in(bool raised) { for (struct io_copy *c = ios; c; c = c->prev) io_look(c, raised); }

#define HOOKED(X) \
    X(VALUE, send, (VALUE recv, ID id, long argc, const VALUE *argv, VALUE blk, int how), (recv, id, argc, argv, blk, how)) \
    X(VALUE, core, (VALUE klass, VALUE recv, ID id, long argc, const VALUE *argv, VALUE blk, int kw), (klass, recv, id, argc, argv, blk, kw)) \
    X(VALUE, check_funcall, (VALUE recv, ID id, long argc, const VALUE *argv), (recv, id, argc, argv)) \
    X(VALUE, responds, (VALUE recv, ID id, int private_too), (recv, id, private_too)) \
    X(VALUE, yield_values, (long argc, const VALUE *argv, VALUE blk, int kw), (argc, argv, blk, kw)) \
    X(VALUE, call_super, (long argc, const VALUE *argv, int kw), (argc, argv, kw)) \
    X(VALUE, check_ints, (void), ()) \
    X(VALUE, poll, (const VALUE *fds, long n, long usec), (fds, n, usec)) \
    X(VALUE, require, (const char *p, long n), (p, n)) \
    X(VALUE, allocate, (VALUE klass), (klass)) \
    X(VALUE, constant_or_nil, (const char *p, long n), (p, n)) \
    X(VALUE, define_module, (VALUE outer, ID id, VALUE super), (outer, id, super)) \
    X(VALUE, mix, (VALUE klass, VALUE module, int prepend), (klass, module, prepend)) \
    X(VALUE, def_method, (VALUE klass, ID id, void *f, int arity, int vis), (klass, id, f, arity, vis)) \
    X(VALUE, undef_method, (VALUE klass, ID id), (klass, id)) \
    X(VALUE, gvar_get, (ID id), (id)) \
    X(VALUE, gvar_set, (ID id, VALUE v), (id, v)) \
    X(VALUE, str_cat, (VALUE s, const char *p, long n), (s, p, n)) \
    X(VALUE, ary_push, (VALUE a, VALUE x), (a, x)) \
    X(VALUE, ivar_set, (VALUE o, ID id, VALUE v), (o, id, v)) \
    X(VALUE, take_error, (void), ())    /* (what is read ahead can be had again: `io_look`) */
#define X(ret, name, params, args) \
static ret hooked_##name params \
{ \
    if (RB_LIKELY(!ios)) return rust->name args; \
    io_out(); \
    ret const r = rust->name args; \
    io_in(r == RAISED); \
    return r; \
}
HOOKED(X)
#undef X

int
gcx_init(const struct gcx_api *table, const char *names)
{
    static struct gcx_api hooked;
    if (strcmp(names, api_names) != 0) return 1;
    rust = table;
    hooked = *table;
#define X(ret, name, params, args) hooked.name = hooked_##name;
    HOOKED(X)
#undef X
    api = &hooked;
    return 0;
}

/* ---- jumps ---- */
struct gcx_jmp { jmp_buf jb; struct gcx_jmp *prev; };
struct recursion { struct recursion *prev; VALUE (*func)(VALUE, VALUE, int); VALUE obj, paired, arg; };
static __thread struct gcx_jmp *top;             /* the innermost setjmp of the fiber running */
static __thread struct recursion *recursions;    /* rb_exec_recursive's calls in it */

struct gcx_fiber { struct gcx_jmp *top; struct recursion *recursions; struct io_copy *ios; };
void
gcx_swap(struct gcx_fiber *f)
{
    const struct gcx_fiber now = { top, recursions, ios };
    top = f->top;
    recursions = f->recursions;
    ios = f->ios;
    *f = now;
}

/* To the innermost setjmp, with the error the Rust side has pending. */
NORETURN(static void jump(void));
static void
jump(void)
{
    if (!top) { fputs("garuby: a C extension raised outside of any call\n", stderr); abort(); }
    _longjmp(top->jb, 1);
}
static inline VALUE ck(VALUE v) { if (RB_UNLIKELY(v == RAISED)) jump(); return v; }
/* if (TRY(j)) { ...; END(j); } else { END(j); an error is pending } */
#define TRY(j) ((j).prev = top, top = &(j), _setjmp((j).jb) == 0)
#define END(j) (top = (j).prev)

/* ---- calls by name; the ID is looked up once ---- */
#define NAME(s) __extension__({ static ID id_; if (!id_) id_ = api->intern_name((s), (long)sizeof(s) - 1); id_; })
#define SENDV(o, name, argc, argv) ck(api->send((o), NAME(name), (argc), (argv), 0, 0))
#define SEND0(o, name)       SENDV(o, name, 0, NULL)
#define SEND1(o, name, a)    __extension__({ const VALUE v_[1] = { (a) }; SENDV(o, name, 1, v_); })
#define SEND2(o, name, a, b) __extension__({ const VALUE v_[2] = { (a), (b) }; SENDV(o, name, 2, v_); })
#define SEND3(o, name, a, b, c) __extension__({ const VALUE v_[3] = { (a), (b), (c) }; SENDV(o, name, 3, v_); })
#define SYMBOL(name) ((VALUE)NAME(name))
#define RESPONDS(o, name) RTEST(ck(api->responds((o), NAME(name), 1)))
/* The core's own method of `klass`, whatever the receiver's class or the program made of it: what
 * a function of the C API is where CRuby does not call a method.  (SEND: where it does.) */
#define COREV(k, o, name, argc, argv) ck(api->core((k), (o), NAME(name), (argc), (argv), 0, 0))
/* the same with a block (0: none), and `kw`: the last argument is keywords */
#define COREB(k, o, name, argc, argv, blk, kw) ck(api->core((k), (o), NAME(name), (argc), (argv), (blk), (kw)))
#define CORE0(k, o, name)       COREV(k, o, name, 0, NULL)
#define CORE1(k, o, name, a)    __extension__({ const VALUE v_[1] = { (a) }; COREV(k, o, name, 1, v_); })
#define CORE2(k, o, name, a, b) __extension__({ const VALUE v_[2] = { (a), (b) }; COREV(k, o, name, 2, v_); })
/* The core's own method of the class or module `k` itself (`Time.at`). */
#define OWNV(k, name, argc, argv) __extension__({ const VALUE k_ = (k); COREV(CLASS_OF(k_), k_, name, argc, argv); })
#define OWN0(k, name)          OWNV(k, name, 0, NULL)
#define OWN1(k, name, a)       __extension__({ const VALUE v_[1] = { (a) }; OWNV(k, name, 1, v_); })
#define OWN2(k, name, a, b)    __extension__({ const VALUE v_[2] = { (a), (b) }; OWNV(k, name, 2, v_); })
#define OWN3(k, name, a, b, c) __extension__({ const VALUE v_[3] = { (a), (b), (c) }; OWNV(k, name, 3, v_); })

API VALUE rb_mKernel, rb_mComparable, rb_mEnumerable, rb_mMath, rb_mProcess, rb_mGC;
API VALUE rb_cBasicObject, rb_cObject, rb_cModule, rb_cClass, rb_cString, rb_cSymbol, rb_cArray, rb_cHash, rb_cInteger,
          rb_cFloat, rb_cNumeric, rb_cNilClass, rb_cTrueClass, rb_cFalseClass, rb_cProc, rb_cMethod, rb_cRange, rb_cIO,
          rb_cFile, rb_cTime, rb_cStruct, rb_cRational, rb_cComplex, rb_cRegexp, rb_cMatch, rb_cEncoding, rb_cThread, rb_cRandom;
API VALUE rb_eException, rb_eStandardError, rb_eRuntimeError, rb_eArgError, rb_eTypeError, rb_eNameError, rb_eNoMethodError,
          rb_eIndexError, rb_eKeyError, rb_eRangeError, rb_eIOError, rb_eEOFError, rb_eLoadError, rb_eNotImpError,
          rb_eFrozenError, rb_eZeroDivError, rb_eFloatDomainError, rb_eStopIteration, rb_eSecurityError, rb_eSystemCallError,
          rb_eNoMemError, rb_eScriptError, rb_eSyntaxError, rb_eEncodingError, rb_eEncCompatError, rb_eInterrupt, rb_eSignal,
          rb_eFatal, rb_eSystemExit, rb_eLocalJumpError, rb_eMathDomainError, rb_eThreadError, rb_eSysStackError;
API VALUE rb_eIOTimeoutError, rb_mWaitReadable, rb_mWaitWritable;
API VALUE rb_default_rs;

static ID op_ids[128];                    /* the Symbol of each operator of one character */
static const char op_chars[] = "+-*/%<>!~^&|`";

static void
init_globals(void)
{
    /* (statements, not a table: its addresses would be relocated at every start) */
#define INIT(var, name) var = ck(api->constant_or_nil(name, (long)sizeof(name) - 1))
    INIT(rb_mKernel, "Kernel"); INIT(rb_mComparable, "Comparable"); INIT(rb_mEnumerable, "Enumerable"); INIT(rb_mMath, "Math");
    INIT(rb_mProcess, "Process"); INIT(rb_mGC, "GC"); INIT(rb_cBasicObject, "BasicObject"); INIT(rb_cObject, "Object"); INIT(rb_cModule, "Module");
    INIT(rb_cClass, "Class"); INIT(rb_cString, "String"); INIT(rb_cSymbol, "Symbol"); INIT(rb_cArray, "Array"); INIT(rb_cHash, "Hash");
    INIT(rb_cInteger, "Integer"); INIT(rb_cFloat, "Float"); INIT(rb_cNumeric, "Numeric"); INIT(rb_cNilClass, "NilClass");
    INIT(rb_cTrueClass, "TrueClass"); INIT(rb_cFalseClass, "FalseClass"); INIT(rb_cProc, "Proc"); INIT(rb_cMethod, "Method");
    INIT(rb_cRange, "Range"); INIT(rb_cIO, "IO"); INIT(rb_cFile, "File"); INIT(rb_cTime, "Time"); INIT(rb_cStruct, "Struct");
    INIT(rb_cRational, "Rational"); INIT(rb_cComplex, "Complex"); INIT(rb_cRegexp, "Regexp"); INIT(rb_cMatch, "MatchData");
    INIT(rb_cEncoding, "Encoding"); INIT(rb_cThread, "Thread"); INIT(rb_cRandom, "Random"); INIT(rb_eException, "Exception");
    INIT(rb_eStandardError, "StandardError"); INIT(rb_eRuntimeError, "RuntimeError"); INIT(rb_eArgError, "ArgumentError");
    INIT(rb_eTypeError, "TypeError"); INIT(rb_eNameError, "NameError"); INIT(rb_eNoMethodError, "NoMethodError"); INIT(rb_eIndexError, "IndexError");
    INIT(rb_eKeyError, "KeyError"); INIT(rb_eRangeError, "RangeError"); INIT(rb_eIOError, "IOError"); INIT(rb_eEOFError, "EOFError");
    INIT(rb_eLoadError, "LoadError"); INIT(rb_eNotImpError, "NotImplementedError"); INIT(rb_eFrozenError, "FrozenError");
    INIT(rb_eZeroDivError, "ZeroDivisionError"); INIT(rb_eFloatDomainError, "FloatDomainError"); INIT(rb_eStopIteration, "StopIteration");
    INIT(rb_eSecurityError, "SecurityError"); INIT(rb_eSystemCallError, "SystemCallError"); INIT(rb_eNoMemError, "NoMemoryError");
    INIT(rb_eScriptError, "ScriptError"); INIT(rb_eSyntaxError, "SyntaxError"); INIT(rb_eEncodingError, "EncodingError");
    INIT(rb_eEncCompatError, "Encoding::CompatibilityError"); INIT(rb_eInterrupt, "Interrupt"); INIT(rb_eSignal, "SignalException");
    INIT(rb_eFatal, "Exception"); INIT(rb_eSystemExit, "SystemExit"); INIT(rb_eLocalJumpError, "LocalJumpError");
    INIT(rb_eMathDomainError, "Math::DomainError"); INIT(rb_eThreadError, "ThreadError"); INIT(rb_eSysStackError, "SystemStackError");
    INIT(rb_eIOTimeoutError, "IO::TimeoutError"); INIT(rb_mWaitReadable, "IO::WaitReadable"); INIT(rb_mWaitWritable, "IO::WaitWritable");
#undef INIT
    for (const char *p = op_chars; *p; p++) op_ids[(int)*p] = api->intern_name(p, 1);
    rb_default_rs = rb_obj_freeze(rb_str_new("\n", 1));
    rb_gc_register_mark_object(rb_default_rs);
}

static VALUE
call_fn(void *f, int arity, int argc, VALUE *a, VALUE self)
{
#define A1 VALUE, VALUE
#define A2 A1, VALUE
#define A3 A2, VALUE
#define A4 A3, VALUE
#define A5 A4, VALUE
#define A6 A5, VALUE
#define A7 A6, VALUE
#define A8 A7, VALUE
#define A9 A8, VALUE
#define A10 A9, VALUE
#define A11 A10, VALUE
#define A12 A11, VALUE
#define A13 A12, VALUE
#define A14 A13, VALUE
#define A15 A14, VALUE
#define F(...) ((VALUE (*)(__VA_ARGS__))f)
    switch (arity) {
      case -4: init_globals(); /* fall through */
      case -3: ((void (*)(void))f)(); return Qnil;
      case -2: return F(VALUE, VALUE)(self, a[0]);
      case -1: return ((VALUE (*)(int, VALUE *, VALUE))f)(argc, a, self);
      case 0: return F(VALUE)(self);
      case 1: return F(A1)(self, a[0]);
      case 2: return F(A2)(self, a[0], a[1]);
      case 3: return F(A3)(self, a[0], a[1], a[2]);
      case 4: return F(A4)(self, a[0], a[1], a[2], a[3]);
      case 5: return F(A5)(self, a[0], a[1], a[2], a[3], a[4]);
      case 6: return F(A6)(self, a[0], a[1], a[2], a[3], a[4], a[5]);
      case 7: return F(A7)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
      case 8: return F(A8)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]);
      case 9: return F(A9)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8]);
      case 10: return F(A10)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9]);
      case 11: return F(A11)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10]);
      case 12: return F(A12)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11]);
      case 13: return F(A13)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12]);
      case 14: return F(A14)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13]);
      case 15: return F(A15)(self, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14]);
      default: abort();
    }
#undef F
}

/* The way into an extension: 0, or 1 when it was left with an error. */
int
gcx_enter(void *f, int arity, int argc, VALUE *argv, VALUE self, VALUE *out)
{
    struct gcx_jmp j;
    struct io_copy *const had = ios;
    if (TRY(j)) {
        *out = call_fn(f, arity, argc, argv, self);
        END(j);
        io_leave(had);
        return 0;
    }
    END(j);
    io_leave(had);
    return 1;
}

/* The struct of a T_DATA in a collection, and when its object is dead. */
void gcx_mark(void (*dmark)(void *), void *p) { dmark(p); }
void
gcx_free(const struct gcx_data *d)
{
    if (!d->data) return;
    if (d->dfree && d->dfree != RUBY_DEFAULT_FREE) d->dfree(d->data);
    /* (CRuby frees an embeddable struct itself, wherever it is) */
    if (d->dfree == RUBY_DEFAULT_FREE || (d->type && (d->type->flags & RUBY_TYPED_EMBEDDABLE))) free(d->data);
}

void *
gcx_open(const char *path, const char *init, const char **error)
{
    static __thread char buf[1024];
    *error = buf;
    void *const dl = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!dl) { snprintf(buf, sizeof buf, "%s", dlerror()); return NULL; }
    if (!dlsym(dl, "garuby_cext_abi_1")) { snprintf(buf, sizeof buf, "not built for garuby (no garuby_cext_abi_1)"); return NULL; }
    if (!dlsym(dl, init)) { snprintf(buf, sizeof buf, "undefined symbol %s", init); return NULL; }
    return dl;
}
void *gcx_symbol(void *lib, const char *name) { return dlsym(lib, name); }

/* ---- IDs ---- */
static ID id_in(ID id) { return id < 128 && op_ids[id] ? op_ids[id] : id; }
static ID
id_out(VALUE sym)
{
    for (const char *p = op_chars; *p; p++) if (op_ids[(int)*p] == sym) return (ID)*p;
    return (ID)sym;
}
API ID rb_intern2(const char *p, long n) { return n == 1 && *p && strchr(op_chars, *p) ? (ID)*p : api->intern_name(p, n); }
API ID rb_intern(const char *name) { return rb_intern2(name, (long)strlen(name)); }
API ID
rb_intern3(const char *p, long n, void *enc)
{
    for (long i = 0; i < n; i++) if (p[i] & 0x80) return rb_sym2id(rb_str_intern(rb_enc_str_new(p, n, enc)));
    return rb_intern2(p, n);
}
API const char *rb_id2name(ID id) { return api->id_name(id_in(id)); }
API VALUE rb_id2sym(ID id) { return (VALUE)id_in(id); }
API ID
rb_sym2id(VALUE v)
{
    if (!RB_STATIC_SYM_P(v)) rb_raise(rb_eTypeError, "not a symbol");
    return id_out(v);
}
API VALUE rb_sym2str(VALUE v) { return ck(api->symbol_string(v)); }
API VALUE rb_id2str(ID id) { return rb_sym2str(rb_id2sym(id)); }
API VALUE rb_to_symbol(VALUE v) { return RB_STATIC_SYM_P(v) ? v : CORE0(rb_cString, rb_string_value(&v), "to_sym"); }
API ID rb_to_id(VALUE v) { return id_out(rb_to_symbol(v)); }
API ID
rb_check_id(volatile VALUE *namep)
{
    if (RB_STATIC_SYM_P(*namep)) return id_out(*namep);
    VALUE s = *namep;
    rb_string_value(&s);
    *namep = s;
    const VALUE v = api->find_name(RSTRING_PTR(s), RSTRING_LEN(s));
    return v ? id_out(v) : 0;
}
API VALUE rb_check_symbol_cstr(const char *p, long n, rb_encoding *enc) { (void)enc; const ID id = api->find_name(p, n); return id ? (VALUE)id : Qnil; }

/* ---- calls ---- */
/* With kw_splat the last argument goes as keywords; an empty Hash is none. */
static int
kw_args(int *argc, const VALUE *argv, int kw)
{
    if (!kw || *argc == 0 || !RB_TYPE_P(argv[*argc - 1], T_HASH)) return 0;
    if (api->hash_len(argv[*argc - 1]) > 0) return 1;
    --*argc;
    return 0;
}
API VALUE rb_funcallv(VALUE recv, ID mid, int argc, const VALUE *argv) { return ck(api->send(recv, id_in(mid), argc, argv, 0, 0)); }
API VALUE rb_funcallv_kw(VALUE recv, ID mid, int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); return ck(api->send(recv, id_in(mid), argc, argv, 0, kw)); }
#define PUBLIC 2
API VALUE rb_funcall_passing_block_kw(VALUE recv, ID mid, int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); return ck(api->send(recv, id_in(mid), argc, argv, 1, kw | PUBLIC)); }
API VALUE rb_funcall_passing_block(VALUE recv, ID mid, int argc, const VALUE *argv) { return rb_funcall_passing_block_kw(recv, mid, argc, argv, 0); }
API VALUE rb_funcall_with_block_kw(VALUE recv, ID mid, int argc, const VALUE *argv, VALUE blk, int kw)
{
    kw = kw_args(&argc, argv, kw);
    return ck(api->send(recv, id_in(mid), argc, argv, NIL_P(blk) ? 0 : blk, kw | PUBLIC));
}
API VALUE rb_funcall_with_block(VALUE recv, ID mid, int argc, const VALUE *argv, VALUE blk) { return rb_funcall_with_block_kw(recv, mid, argc, argv, blk, 0); }
#define VARARGS(a, n, last) VALUE a[(n) > 0 ? (n) : 1]; \
    { va_list ap; va_start(ap, last); for (long i_ = 0; i_ < (n); i_++) a[i_] = va_arg(ap, VALUE); va_end(ap); }
API VALUE rb_funcall(VALUE recv, ID mid, int n, ...) { VARARGS(a, n, n) return rb_funcallv(recv, mid, n, a); }
API VALUE rb_funcallv_public(VALUE recv, ID mid, int argc, const VALUE *argv) { return ck(api->send(recv, id_in(mid), argc, argv, 0, PUBLIC)); }
API VALUE rb_funcallv_public_kw(VALUE recv, ID mid, int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); return ck(api->send(recv, id_in(mid), argc, argv, 0, kw | PUBLIC)); }
API VALUE rb_check_funcall(VALUE recv, ID mid, int argc, const VALUE *argv) { return ck(api->check_funcall(recv, id_in(mid), argc, argv)); }
API VALUE
rb_apply(VALUE recv, ID mid, VALUE args)
{
    return rb_funcallv(recv, mid, (int)api->ary_len(args), api->ary_ptr(args));
}
API VALUE rb_call_super_kw(int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); return ck(api->call_super(argc, argv, kw)); }
API VALUE rb_call_super(int argc, const VALUE *argv) { return rb_call_super_kw(argc, argv, RB_NO_KEYWORDS); }
API VALUE rb_current_receiver(void) { return api->frame(2); }
API ID rb_frame_this_func(void) { return id_out(api->frame(3)); }
API int rb_block_given_p(void) { return (int)api->frame(0); }
API int rb_keyword_given_p(void) { return (int)api->frame(1); }
API void rb_need_block(void) { if (!rb_block_given_p()) rb_raise(rb_eLocalJumpError, "no block given"); }
API VALUE rb_yield_values_kw(int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); return ck(api->yield_values(argc, argv, Qnil, kw)); }
API VALUE rb_yield_values2(int argc, const VALUE *argv) { return ck(api->yield_values(argc, argv, Qnil, 0)); }
API VALUE rb_yield(VALUE v) { return UNDEF_P(v) ? rb_yield_values2(0, NULL) : rb_yield_values2(1, &v); }
API VALUE rb_yield_values(int n, ...) { VARARGS(a, n, n) return rb_yield_values2(n, a); }
API VALUE
rb_yield_splat(VALUE v)
{
    const VALUE ary = rb_check_array_type(v);
    if (NIL_P(ary)) rb_raise(rb_eArgError, "not an array");
    return rb_yield_values2((int)api->ary_len(ary), api->ary_ptr(ary));
}
API VALUE
rb_block_proc(void)
{
    if (!rb_block_given_p()) rb_raise(rb_eArgError, "tried to create Proc object without a block");
    return ck(api->block_proc());
}
API VALUE rb_proc_call_with_block(VALUE proc, int argc, const VALUE *argv, VALUE blk) { return COREB(rb_cProc, proc, "call", argc, argv, NIL_P(blk) ? 0 : blk, 0); }
API VALUE rb_proc_call(VALUE proc, VALUE args) { return rb_apply(proc, rb_intern("call"), args); }
API VALUE rb_obj_is_proc(VALUE o) { return rb_obj_is_kind_of(o, rb_cProc); }
API VALUE rb_proc_lambda_p(VALUE proc) { return CORE0(rb_cProc, proc, "lambda?"); }
API int rb_proc_arity(VALUE proc) { return NUM2INT(CORE0(rb_cProc, proc, "arity")); }
API VALUE rb_each(VALUE o) { return rb_funcallv(o, rb_intern("each"), 0, NULL); }   /* (the block is not passed on: CRuby) */

/* ---- errors ---- */
API VALUE rb_errinfo(void) { return api->errinfo(); }
API void
rb_set_errinfo(VALUE v)
{
    if (!NIL_P(v) && !RTEST(rb_obj_is_kind_of(v, rb_eException))) rb_raise(rb_eTypeError, "assigning non-exception to $!");
    api->set_errinfo(v);
}
API VALUE
rb_protect(VALUE (*func)(VALUE), VALUE arg, int *state)
{
    struct gcx_jmp j;
    if (TRY(j)) {
        const VALUE r = func(arg);
        END(j);
        if (state) *state = 0;
        return r;
    }
    END(j);
    VALUE e = api->take_error();
    if (api->check_ints() == RAISED) e = api->take_error();     /* (a signal's handler raised) */
    api->set_errinfo(e);
    if (state) *state = api->error_tag(e);
    return Qnil;
}
API void
rb_jump_tag(int state)
{
    (void)state;
    const VALUE e = api->errinfo();
    api->set_errinfo(Qnil);               /* the jump carries it */
    api->again(e);
    jump();
}
API VALUE
rb_ensure(VALUE (*b_proc)(VALUE), VALUE data1, VALUE (*e_proc)(VALUE), VALUE data2)
{
    struct gcx_jmp j;
    if (TRY(j)) {
        const VALUE r = b_proc(data1);
        END(j);
        e_proc(data2);
        return r;
    }
    END(j);
    const VALUE e = api->take_error();
    const VALUE outer = api->errinfo();
    api->set_errinfo(e);
    e_proc(data2);
    api->set_errinfo(outer);
    api->again(e);
    jump();
}
static VALUE
rescue(VALUE (*b_proc)(VALUE), VALUE data1, VALUE (*r_proc)(VALUE, VALUE), VALUE data2, const VALUE *classes, int n)
{
    struct gcx_jmp j;
    if (TRY(j)) {
        const VALUE r = b_proc(data1);
        END(j);
        return r;
    }
    END(j);
    const VALUE e = api->take_error();
    int hit = 0;
    if (api->error_tag(e) == 6) for (int i = 0; i < n && !hit; i++) hit = RTEST(rb_obj_is_kind_of(e, classes[i]));
    if (!hit) { api->again(e); jump(); }
    const VALUE outer = api->errinfo();
    api->set_errinfo(e);                  /* `$!` for the handler, the cause of what it raises */
    const VALUE r = r_proc ? r_proc(data2, e) : Qnil;
    api->set_errinfo(outer);
    ck(api->check_ints());
    return r;
}
API VALUE
rb_rescue2(VALUE (*b_proc)(VALUE), VALUE data1, VALUE (*r_proc)(VALUE, VALUE), VALUE data2, ...)
{
    VALUE k, classes[32];
    int n = 0;
    va_list ap;
    va_start(ap, data2);
    while ((k = va_arg(ap, VALUE)) != 0 && n < 32) classes[n++] = k;
    va_end(ap);
    return rescue(b_proc, data1, r_proc, data2, classes, n);
}
API VALUE
rb_rescue(VALUE (*b_proc)(VALUE), VALUE data1, VALUE (*r_proc)(VALUE, VALUE), VALUE data2)
{
    return rescue(b_proc, data1, r_proc, data2, &rb_eStandardError, 1);
}
API void rb_exc_raise(VALUE exc) { CORE1(rb_mKernel, rb_mKernel, "raise", exc); abort(); }
API VALUE rb_exc_new_str(VALUE klass, VALUE str) { StringValue(str); return rb_class_new_instance(1, &str, klass); }
API VALUE rb_exc_new(VALUE klass, const char *p, long n) { return rb_exc_new_str(klass, rb_utf8_str_new(p, n)); }
API VALUE rb_exc_new_cstr(VALUE klass, const char *p) { return rb_exc_new(klass, p, (long)strlen(p)); }
#define RAISE_VA(klass, fmt) do { va_list ap; va_start(ap, fmt); const VALUE m_ = rb_vsprintf(fmt, ap); va_end(ap); \
    rb_exc_raise(rb_exc_new_str((klass), m_)); } while (0)
API void rb_raise(VALUE klass, const char *fmt, ...) { RAISE_VA(klass, fmt); }
#undef rb_enc_raise
API void
rb_enc_raise(rb_encoding *enc, VALUE klass, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    const VALUE m = rb_vsprintf(fmt, ap);
    va_end(ap);
    rb_exc_raise(rb_exc_new_str(klass, rb_enc_associate(m, enc)));
}
API void rb_fatal(const char *fmt, ...) { RAISE_VA(rb_eFatal, fmt); }

API void
rb_bug(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    fputs("[BUG] ", stderr); vfprintf(stderr, fmt, ap); fputc('\n', stderr);
    abort();
}
static VALUE
frozen_error(VALUE obj, VALUE message)
{
    const VALUE h = rb_hash_new(), a[2] = { message, h };
    rb_hash_aset(h, SYMBOL("receiver"), obj);
    return rb_class_new_instance_kw(2, a, rb_eFrozenError, 1);
}
API void rb_error_frozen_object(VALUE obj) { rb_exc_raise(frozen_error(obj, rb_sprintf("can't modify frozen %"PRIsVALUE": %+"PRIsVALUE, CLASS_OF(obj), obj))); }
API void
rb_frozen_error_raise(VALUE obj, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    const VALUE m = rb_vsprintf(fmt, ap);
    va_end(ap);
    rb_exc_raise(frozen_error(obj, m));
}
API void rb_check_frozen(VALUE obj) { if (api->frozen(obj)) rb_error_frozen_object(obj); }
API VALUE rb_syserr_new_str(int err, VALUE msg) { return OWN2(rb_eSystemCallError, "new", msg, INT2FIX(err)); }
API VALUE rb_syserr_new(int err, const char *msg) { return rb_syserr_new_str(err, msg ? rb_str_new_cstr(msg) : Qnil); }
API void rb_syserr_fail_str(int err, VALUE msg) { rb_exc_raise(rb_syserr_new_str(err, msg)); }
API void rb_syserr_fail(int err, const char *msg) { rb_exc_raise(rb_syserr_new(err, msg)); }
API void rb_sys_fail(const char *msg) { rb_syserr_fail(errno, msg); }
API void rb_sys_fail_str(VALUE msg) { rb_syserr_fail_str(errno, msg); }
API void rb_notimplement(void) { rb_raise(rb_eNotImpError, "%s() function is unimplemented on this machine", api->frame(3) ? rb_id2name(rb_frame_this_func()) : "?"); }
API VALUE rb_f_notimplement(int argc, const VALUE *argv, VALUE obj, VALUE marker) { (void)argc; (void)argv; (void)obj; (void)marker; rb_notimplement(); }
API void rb_memerror(void) { rb_raise(rb_eNoMemError, "failed to allocate memory"); }
API void rb_num_zerodiv(void) { rb_raise(rb_eZeroDivError, "divided by 0"); }
API void rb_eof_error(void) { rb_raise(rb_eEOFError, "end of file reached"); }
API void ruby_malloc_size_overflow(size_t count, size_t elsize) { rb_raise(rb_eArgError, "malloc: possible integer overflow (%zu*%zu)", count, elsize); }
API void
rb_error_arity(int argc, int min, int max)
{
    if (min == max) rb_raise(rb_eArgError, "wrong number of arguments (given %d, expected %d)", argc, min);
    if (max < 0) rb_raise(rb_eArgError, "wrong number of arguments (given %d, expected %d+)", argc, min);
    rb_raise(rb_eArgError, "wrong number of arguments (given %d, expected %d..%d)", argc, min, max);
}
API void rb_check_arity(int argc, int min, int max) { if (argc < min || (max >= 0 && argc > max)) rb_error_arity(argc, min, max); }
API void rb_throw_obj(VALUE tag, VALUE val) { CORE2(rb_mKernel, rb_mKernel, "throw", tag, val); abort(); }
API void rb_throw(const char *tag, VALUE val) { rb_throw_obj(rb_id2sym(rb_intern(tag)), val); }
API void rb_exit(int status) { CORE1(rb_mKernel, rb_mKernel, "exit", INT2FIX(status)); abort(); }
API void
rb_iter_break_value(VALUE val)
{
    const VALUE tag = api->break_tag(0);
    if (!tag) rb_raise(rb_eLocalJumpError, "break from proc-closure");
    rb_throw_obj(tag, val);
}
API void rb_iter_break(void) { rb_iter_break_value(Qnil); }

static void format_to(VALUE out, const char *fmt, va_list ap);
static void
vwarn(const char *fmt, va_list ap)
{
    const VALUE at = ck(api->place());
    const VALUE s = NIL_P(at) ? rb_utf8_str_new_cstr("warning: ") : rb_sprintf("%"PRIsVALUE": warning: ", at);
    format_to(s, fmt, ap);
    rb_str_cat(s, "\n", 1);
    SEND1(rb_path2class("Warning"), "warn", s);
}
#define WARN_VA(fmt) do { va_list ap; va_start(ap, fmt); vwarn(fmt, ap); va_end(ap); } while (0)
API void rb_warn(const char *fmt, ...) { if (!NIL_P(rb_gv_get("$VERBOSE"))) WARN_VA(fmt); }
API void rb_warning(const char *fmt, ...) { if (rb_gv_get("$VERBOSE") == Qtrue) WARN_VA(fmt); }
static int
category_enabled(rb_warning_category_t cat)
{
    static const char *const names[] = { NULL, "deprecated", "experimental", "performance", "strict_unused_block" };
    return !(cat > 0 && cat < sizeof names / sizeof *names) || RTEST(OWN1(rb_path2class("Warning"), "[]", rb_id2sym(rb_intern(names[cat]))));
}
API void rb_category_warn(rb_warning_category_t cat, const char *fmt, ...) { if (!NIL_P(rb_gv_get("$VERBOSE")) && category_enabled(cat)) WARN_VA(fmt); }
API void rb_category_warning(rb_warning_category_t cat, const char *fmt, ...) { if (RTEST(rb_gv_get("$VERBOSE")) && category_enabled(cat)) WARN_VA(fmt); }

/* ---- types ---- */
API int rb_type(VALUE v) { return RB_FIXNUM_P(v) ? T_FIXNUM : api->type_of(v); }
/* "nil", "true", "false", or the class: what a conversion error names */
static const char *
type_name(VALUE v)
{
    return NIL_P(v) ? "nil" : v == Qtrue ? "true" : v == Qfalse ? "false" : rb_obj_classname(v);
}
API void
rb_unexpected_type(VALUE v, int t)
{
    static const char *const names[0x20] = {
        [T_OBJECT] = "Object", [T_CLASS] = "Class", [T_MODULE] = "Module", [T_FLOAT] = "Float", [T_STRING] = "String",
        [T_REGEXP] = "Regexp", [T_ARRAY] = "Array", [T_HASH] = "Hash", [T_STRUCT] = "Struct", [T_BIGNUM] = "Integer",
        [T_FILE] = "File", [T_DATA] = "Data", [T_MATCH] = "MatchData", [T_COMPLEX] = "Complex", [T_RATIONAL] = "Rational",
        [T_NIL] = "nil", [T_TRUE] = "true", [T_FALSE] = "false", [T_SYMBOL] = "Symbol", [T_FIXNUM] = "Integer",
    };
    rb_raise(rb_eTypeError, "wrong argument type %s (expected %s)", type_name(v), t >= 0 && t < 0x20 && names[t] ? names[t] : "unknown");
}
API void rb_check_type(VALUE v, int t) { if (rb_type(v) != t) rb_unexpected_type(v, t); }

/* `v.method` when it answers it and it gives a `type` */
static VALUE
convert(VALUE v, int type, const char *tname, const char *method, int raise)
{
    if (rb_type(v) == type || (type == T_FIXNUM && rb_type(v) == T_BIGNUM)) return v;
    const ID id = rb_intern(method);
    const VALUE r = rb_check_funcall(v, id, 0, NULL);
    if (UNDEF_P(r)) {
        static const char *const implicit[] = { "to_int", "to_ary", "to_str", "to_sym", "to_hash", "to_proc", "to_io" };
        if (!raise) return Qnil;
        for (size_t i = 0; i < sizeof implicit / sizeof *implicit; i++)
            if (strcmp(method, implicit[i]) == 0) rb_raise(rb_eTypeError, "no implicit conversion of %s into %s", type_name(v), tname);
        rb_raise(rb_eTypeError, "can't convert %s into %s", type_name(v), tname);
    }
    if (!raise && NIL_P(r)) return r;
    if (rb_type(r) != type && !(type == T_FIXNUM && rb_type(r) == T_BIGNUM))
        rb_raise(rb_eTypeError, "can't convert %s into %s (%s#%s gives %s)", type_name(v), tname, type_name(v), method, type_name(r));
    return r;
}
API VALUE rb_convert_type(VALUE v, int type, const char *tname, const char *method) { return convert(v, type, tname, method, 1); }
API VALUE rb_check_convert_type(VALUE v, int type, const char *tname, const char *method) { return convert(v, type, tname, method, 0); }
API VALUE rb_check_array_type(VALUE v) { return convert(v, T_ARRAY, "Array", "to_ary", 0); }
API VALUE rb_check_hash_type(VALUE v) { return convert(v, T_HASH, "Hash", "to_hash", 0); }
API VALUE rb_check_string_type(VALUE v) { return convert(v, T_STRING, "String", "to_str", 0); }
API VALUE rb_to_int(VALUE v) { return convert(v, T_FIXNUM, "Integer", "to_int", 1); }

/* ---- memory ---- */
static void *mem(void *p) { if (!p) { if (top) rb_memerror(); fputs("[FATAL] failed to allocate memory\n", stderr); abort(); } return p; }
static size_t
product(size_t n, size_t size)
{
    size_t r;
    if (__builtin_mul_overflow(n, size, &r)) ruby_malloc_size_overflow(n, size);
    return r;
}
/* (a block the size of which is no size_t of a real one: malloc says so, and nothing is touched) */
static void can_have(long n) { if (n >= 1L << 28) { void *volatile p = malloc((size_t)n); mem(p); free(p); } }   /* (volatile: a malloc that is only freed is taken out) */
/* What extensions allocate brings the next collection nearer, as CRuby's malloc_increase does: the objects of a document of
 * nokogiri are small, what they free is not.  A block that is freed before it was counted is taken off. */
static long grown;
static void *
counted(void *p, size_t old)
{
    if ((grown += (long)malloc_usable_size(p) - (long)old) > 1 << 16) { const long n = grown; grown = 0; api->malloced(n); }
    return p;
}
API void *ruby_xmalloc(size_t n) { if ((ssize_t)n < 0) rb_raise(rb_eNoMemError, "too large allocation size"); return counted(mem(malloc(n ? n : 1)), 0); }
API void *ruby_xmalloc2(size_t n, size_t size) { return ruby_xmalloc(product(n, size)); }
API void *ruby_xcalloc(size_t n, size_t size) { return counted(mem(calloc(n ? n : 1, size ? size : 1)), 0); }
API void *ruby_xrealloc(void *p, size_t n) { const size_t old = malloc_usable_size(p); return counted(mem(realloc(p, n ? n : 1)), old); }
API void *ruby_xrealloc2(void *p, size_t n, size_t size) { return ruby_xrealloc(p, product(n, size)); }
API void ruby_xfree(void *p) { if ((grown -= (long)malloc_usable_size(p)) < 0) grown = 0; free(p); }
API void ruby_xfree_sized(void *p, size_t n) { (void)n; ruby_xfree(p); }
API void *ruby_xrealloc_sized(void *p, size_t n, size_t old) { (void)old; return ruby_xrealloc(p, n); }
API void *ruby_xrealloc2_sized(void *p, size_t n, size_t size, size_t old) { (void)old; return ruby_xrealloc2(p, n, size); }
API int ruby_stack_check(void) { return api->stack_is_low(); }
API char *ruby_strdup(const char *s) { const size_t n = strlen(s) + 1; return memcpy(ruby_xmalloc(n), s, n); }
/* ALLOCV: the frame of the method frees what the extension does not */
API void *rb_alloc_tmp_buffer(volatile VALUE *store, long len) { if (len < 0) rb_raise(rb_eArgError, "negative buffer size (or size too big)"); can_have(len); void *const p = api->buffer_new(len); *store = (VALUE)p; return p; }
API void *rb_alloc_tmp_buffer_with_count(volatile VALUE *store, size_t len, size_t count) { (void)count; return rb_alloc_tmp_buffer(store, (long)len); }
API void rb_free_tmp_buffer(volatile VALUE *store) { void *const p = (void *)*store; *store = 0; if (p) api->buffer_free(p); }

/* ---- GC ---- */
API void rb_gc_register_address(VALUE *at) { api->gc_address(at, 1); }
API void rb_gc_unregister_address(VALUE *at) { api->gc_address(at, 0); }
API void rb_global_variable(VALUE *at) { rb_gc_register_address(at); }
API void rb_gc_register_mark_object(VALUE v) { api->gc_keep(v); }
API void rb_gc_mark(VALUE v) { api->gc_mark(v); }
API void rb_gc_mark_movable(VALUE v) { api->gc_mark(v); }
API void rb_gc_mark_maybe(VALUE v) { api->gc_mark(v); }
API void rb_gc_mark_locations(const VALUE *p, const VALUE *end) { while (p < end) api->gc_mark(*p++); }
API VALUE rb_gc_location(VALUE v) { return v; }
API VALUE rb_gc_start(void) { OWN0(rb_mGC, "start"); return Qnil; }
API void rb_gc(void) { rb_gc_start(); }
API VALUE rb_gc_disable(void) { return OWN0(rb_mGC, "disable"); }
API VALUE rb_gc_enable(void) { return OWN0(rb_mGC, "enable"); }
API int rb_during_gc(void) { return api->during_gc(); }

/* ---- numbers ---- */
NORETURN(static void out_of(long n, const char *type));
static void out_of(long n, const char *type) { rb_raise(rb_eRangeError, "integer %ld too %s to convert to '%s'", n, n < 0 ? "small" : "big", type); }
API void rb_out_of_int(SIGNED_VALUE n) { out_of(n, "int"); }
API void rb_out_of_long(SIGNED_VALUE n) { out_of(n, "long"); }
/* NUM2LONG and its kin: `type` is for the message; an unsigned one takes what fits 64 bits */
static long
num2long(VALUE v, const char *type, int is_unsigned)
{
    if (FIXNUM_P(v)) return FIX2LONG(v);
    if (RB_TYPE_P(v, T_FLOAT)) {
        const double d = api->float_value(v);
        if (d < (is_unsigned ? 18446744073709551616.0 : 9223372036854775808.0) && d >= -9223372036854775808.0)
            return is_unsigned && d >= 9223372036854775808.0 ? (long)(unsigned long)d : (long)d;
        if (isnan(d) || isinf(d)) rb_raise(rb_eRangeError, "float %s out of range of integer", isnan(d) ? "NaN" : d < 0 ? "-Inf" : "Inf");
        rb_raise(rb_eRangeError, "float %-.10g out of range of integer", d);
    }
    v = rb_to_int(v);
    const int fits = api->int_fits(v);
    if (fits == 1 || (fits == 2 && is_unsigned)) return api->int_value(v);
    if (is_unsigned && rb_absint_size(v, NULL) <= sizeof(long)) rb_raise(rb_eRangeError, "bignum out of range of %s", type);     /* (a negative one) */
    rb_raise(rb_eRangeError, "bignum too big to convert into '%s'", type);
}
API long rb_num2long(VALUE v) { return num2long(v, "long", 0); }
API unsigned long rb_num2ulong(VALUE v) { return (unsigned long)num2long(v, "unsigned long", 1); }
API long long rb_num2ll(VALUE v) { return num2long(v, "long long", 0); }
API unsigned long long rb_num2ull(VALUE v) { return (unsigned long long)num2long(v, "unsigned long long", 1); }
API int rb_long2int(long n) { if (n != (int)n) rb_out_of_int(n); return (int)n; }
API long rb_num2int(VALUE v) { return rb_long2int(rb_num2long(v)); }
API long rb_fix2int(VALUE v) { return rb_num2int(v); }
API unsigned long
rb_num2uint(VALUE v)
{
    const long n = rb_num2long(v);
    if (n < INT_MIN || n > (long)UINT_MAX) out_of(n, "unsigned int");
    return (unsigned int)n;
}
API short rb_num2short(VALUE v) { const long n = rb_num2long(v); if (n != (short)n) out_of(n, "short"); return (short)n; }
API unsigned short rb_num2ushort(VALUE v) { const long n = rb_num2long(v); if (n < SHRT_MIN || n > USHRT_MAX) out_of(n, "unsigned short"); return (unsigned short)n; }
API double
rb_num2dbl(VALUE v)
{
    switch (rb_type(v)) {
      case T_FIXNUM: case T_FLOAT: case T_BIGNUM: return api->float_value(v);
      case T_STRING: case T_NIL: case T_TRUE: case T_FALSE: rb_raise(rb_eTypeError, "no implicit conversion of %s into Float", type_name(v));
      default: return api->float_value(rb_convert_type(v, T_FLOAT, "Float", "to_f"));
    }
}
API VALUE rb_int2inum(intptr_t n) { return FIXABLE(n) ? LONG2FIX(n) : ck(api->int_new(n)); }
API VALUE rb_uint2inum(uintptr_t n) { return n <= (uintptr_t)FIXNUM_MAX ? LONG2FIX(n) : ck(api->uint_new(n)); }
API VALUE rb_int2big(intptr_t n) { return rb_int2inum(n); }
API VALUE rb_uint2big(uintptr_t n) { return rb_uint2inum(n); }
API VALUE rb_ll2inum(long long n) { return rb_int2inum(n); }
API VALUE rb_ull2inum(unsigned long long n) { return rb_uint2inum(n); }
API VALUE rb_float_new(double d) { return ck(api->float_new(d)); }
API VALUE rb_float_new_in_heap(double d) { return rb_float_new(d); }
API double rb_float_value(VALUE v) { return api->float_value(v); }
API VALUE rb_Integer(VALUE v) { return CORE1(rb_mKernel, rb_mKernel, "Integer", v); }
API VALUE rb_Float(VALUE v) { return CORE1(rb_mKernel, rb_mKernel, "Float", v); }
API VALUE rb_String(VALUE v) { return CORE1(rb_mKernel, rb_mKernel, "String", v); }
API VALUE rb_Array(VALUE v) { return CORE1(rb_mKernel, rb_mKernel, "Array", v); }
API VALUE rb_Hash(VALUE v) { return CORE1(rb_mKernel, rb_mKernel, "Hash", v); }
API VALUE rb_Rational(VALUE n, VALUE d) { return CORE2(rb_mKernel, rb_mKernel, "Rational", n, d); }
API VALUE rb_rational_new(VALUE n, VALUE d) { return rb_Rational(n, d); }
API VALUE rb_rational_num(VALUE r) { return CORE0(rb_cRational, r, "numerator"); }
API VALUE rb_rational_den(VALUE r) { return CORE0(rb_cRational, r, "denominator"); }
API VALUE rb_Complex(VALUE a, VALUE b) { return CORE2(rb_mKernel, rb_mKernel, "Complex", a, b); }
API VALUE rb_complex_new(VALUE a, VALUE b) { return rb_Complex(a, b); }
API VALUE rb_complex_real(VALUE z) { return CORE0(rb_cComplex, z, "real"); }
API VALUE rb_complex_imag(VALUE z) { return CORE0(rb_cComplex, z, "imaginary"); }
API int rb_big_sign(VALUE b) { return api->float_value(b) >= 0; }
API VALUE rb_big_cmp(VALUE x, VALUE y) { return CORE1(rb_cInteger, x, "<=>", y); }
API VALUE rb_big2str(VALUE x, int base) { return CORE1(rb_cInteger, x, "to_s", INT2FIX(base)); }
API long long rb_big2ll(VALUE x) { return rb_num2ll(x); }
API unsigned long long rb_big2ull(VALUE x) { return rb_num2ull(x); }
API long rb_big2long(VALUE x) { return rb_num2long(x); }
API unsigned long rb_big2ulong(VALUE x) { return rb_num2ulong(x); }
API double rb_big2dbl(VALUE x) { return rb_num2dbl(x); }
API VALUE rb_int_positive_pow(long x, unsigned long y) { return CORE1(rb_cInteger, LONG2NUM(x), "**", ULONG2NUM(y)); }
API VALUE
rb_str_to_inum(VALUE str, int base, int badcheck)
{
    return badcheck ? CORE2(rb_mKernel, rb_mKernel, "Integer", str, INT2FIX(base)) : CORE1(rb_cString, str, "to_i", INT2FIX(base ? base : 10));
}
API VALUE rb_cstr_to_inum(const char *s, int base, int badcheck) { return rb_str_to_inum(rb_str_new_cstr(s), base, badcheck); }
API VALUE rb_str2inum(VALUE str, int base) { return rb_str_to_inum(str, base, base == 0); }
API VALUE rb_cstr2inum(const char *s, int base) { return rb_str2inum(rb_str_new_cstr(s), base); }
API double rb_str_to_dbl(VALUE str, int badcheck) { return api->float_value(badcheck ? rb_Float(str) : CORE0(rb_cString, str, "to_f")); }
API double rb_cstr_to_dbl(const char *p, int badcheck) { return rb_str_to_dbl(rb_str_new_cstr(p), badcheck); }

/* the inspect of an immediate or a Float, the class of anything else */
static VALUE special_name(VALUE v) { return RB_SPECIAL_CONST_P(v) || RB_TYPE_P(v, T_FLOAT) ? rb_inspect(v) : rb_class_path(rb_obj_class(v)); }
NORETURN(static void cmperr(VALUE x, VALUE y, const char *reason));
static void
cmperr(VALUE x, VALUE y, const char *reason)
{
    rb_raise(rb_eArgError, "comparison of %"PRIsVALUE" with %"PRIsVALUE" failed%s", rb_obj_class(x), special_name(y), reason);
}
API void rb_cmperr(VALUE x, VALUE y) { cmperr(x, y, ""); }
static int
coerce(VALUE *x, VALUE *y, int raise)
{
    const VALUE ary = rb_check_funcall(*y, rb_intern("coerce"), 1, x);
    if (UNDEF_P(ary)) {
        if (raise) rb_raise(rb_eTypeError, "%"PRIsVALUE" can't be coerced into %"PRIsVALUE, special_name(*y), rb_obj_class(*x));
        return 0;
    }
    if (!raise && NIL_P(ary)) return 0;
    if (!RB_TYPE_P(ary, T_ARRAY) || RARRAY_LEN(ary) != 2) rb_raise(rb_eTypeError, "coerce must return [x, y]");
    *x = rb_ary_entry(ary, 0);
    *y = rb_ary_entry(ary, 1);
    return 1;
}
API VALUE rb_num_coerce_bin(VALUE x, VALUE y, ID op) { coerce(&x, &y, 1); return rb_funcallv(x, op, 1, &y); }
API VALUE rb_num_coerce_cmp(VALUE x, VALUE y, ID op) { return coerce(&x, &y, 0) ? rb_funcallv(x, op, 1, &y) : Qnil; }
API VALUE
rb_num_coerce_relop(VALUE x, VALUE y, ID op)
{
    const VALUE x0 = x, y0 = y;
    if (!coerce(&x, &y, 0)) cmperr(x0, y0, ": coercion was not possible");
    const VALUE r = rb_funcallv(x, op, 1, &y);
    if (NIL_P(r)) cmperr(x0, y0, ": comparator returned nil");
    return r;
}
API char
rb_garuby_num2chr(VALUE v)
{
    if (RB_TYPE_P(v, T_STRING) && RSTRING_LEN(v) >= 1) return RSTRING_PTR(v)[0];
    return (char)NUM2INT(v);
}
API int
rb_cmpint(VALUE v, VALUE a, VALUE b)
{
    if (NIL_P(v)) rb_cmperr(a, b);
    if (FIXNUM_P(v)) return FIX2LONG(v) > 0 ? 1 : FIX2LONG(v) < 0 ? -1 : 0;
    if (RTEST(SEND1(v, ">", INT2FIX(0)))) return 1;
    return RTEST(SEND1(v, "<", INT2FIX(0))) ? -1 : 0;
}

/* |v| as little-endian bytes, in a buffer of the frame */
static unsigned char *
abs_bytes(VALUE v, size_t *len, int *sign)
{
    v = rb_to_int(v);
    const double d = api->float_value(v);
    *sign = (d > 0) - (d < 0);
    const VALUE hex = CORE1(rb_cInteger, CORE0(rb_cInteger, v, "abs"), "to_s", INT2FIX(16));
    const char *const h = RSTRING_PTR(hex);
    const size_t hl = (size_t)RSTRING_LEN(hex);
    unsigned char *const out = api->buffer_new((long)(hl + 1) / 2);
    for (size_t i = 0; i < hl; i++) out[i / 2] |= (unsigned char)(ruby_digit36_to_number_table[(unsigned char)h[hl - 1 - i]] << (4 * (i % 2)));
    *len = (hl + 1) / 2;
    while (*len > 0 && out[*len - 1] == 0) --*len;
    RB_GC_GUARD(v);
    return out;
}
API size_t
rb_absint_size(VALUE v, int *nlz_bits)
{
    size_t n; int sign;
    unsigned char *const b = abs_bytes(v, &n, &sign);
    if (nlz_bits) *nlz_bits = n ? __builtin_clz(b[n - 1]) - 24 : 0;
    api->buffer_free(b);
    return n;
}
API int
rb_integer_pack(VALUE v, void *words, size_t numwords, size_t wordsize, size_t nails, int flags)
{
    if (nails) rb_raise(rb_eNotImpError, "rb_integer_pack with nails");
    size_t n; int sign;
    const size_t total = numwords * wordsize;
    unsigned char *const le = abs_bytes(v, &n, &sign), *const out = words;
    unsigned carry = 1;
    const int negate = sign < 0 && (flags & INTEGER_PACK_2COMP);
    for (size_t i = 0; i < total; i++) {
        unsigned x = i < n ? le[i] : 0;
        if (negate) { x = (unsigned char)~x + carry; carry = x >> 8; }
        const size_t w = i / wordsize, b = i % wordsize;
        out[((flags & INTEGER_PACK_MSWORD_FIRST) ? numwords - 1 - w : w) * wordsize + ((flags & INTEGER_PACK_MSBYTE_FIRST) ? wordsize - 1 - b : b)] = (unsigned char)x;
    }
    /* (-2**(8 * total) is in the range of two's complement, as CRuby has it) */
    int over = n > total;
    if (over && negate && n == total + 1 && le[total] == 1) { over = 0; for (size_t i = 0; i < total; i++) over |= le[i] != 0; }
    api->buffer_free(le);
    return over ? 2 * sign : sign;
}
API VALUE
rb_integer_unpack(const void *words, size_t numwords, size_t wordsize, size_t nails, int flags)
{
    if (nails) rb_raise(rb_eNotImpError, "rb_integer_unpack with nails");
    const unsigned char *const in = words;
    const size_t total = numwords * wordsize;
    const VALUE hex = rb_str_new(NULL, (long)total * 2);
    char *p = RSTRING_PTR(hex);
    for (size_t i = total; i-- > 0; ) {
        const size_t w = i / wordsize, b = i % wordsize;
        const unsigned char x = in[((flags & INTEGER_PACK_MSWORD_FIRST) ? numwords - 1 - w : w) * wordsize + ((flags & INTEGER_PACK_MSBYTE_FIRST) ? wordsize - 1 - b : b)];
        *p++ = "0123456789abcdef"[x >> 4];
        *p++ = "0123456789abcdef"[x & 15];
    }
    const VALUE r = rb_str_to_inum(hex, 16, 0);
    if ((flags & INTEGER_PACK_2COMP) && total > 0) {
        const unsigned char high = in[(flags & INTEGER_PACK_MSWORD_FIRST ? 0 : numwords - 1) * wordsize + (flags & INTEGER_PACK_MSBYTE_FIRST ? 0 : wordsize - 1)];
        if (high & 0x80) return CORE1(rb_cInteger, r, "-", CORE1(rb_cInteger, INT2FIX(1), "<<", SIZET2NUM(total * 8)));
    }
    return flags & INTEGER_PACK_NEGATIVE ? CORE0(rb_cInteger, r, "-@") : r;
}
API const signed char ruby_digit36_to_number_table[256] = {
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, -1, -1, -1, -1, -1, -1,
    -1, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, -1, -1, -1, -1, -1,
    -1, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
    25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
};

/* ---- Strings ---- */
API long rb_string_len(VALUE s) { return api->str_len(s); }
API char *rb_string_ptr(VALUE s) { return api->str_ptr(s, 0); }
static VALUE
str_new(const char *p, long n, int enc)
{
    if (n < 0) rb_raise(rb_eArgError, "negative string size (or size too big)");
    can_have(n);
    return ck(api->str_new(p, n, enc));
}
API VALUE rb_str_new(const char *p, long n) { return str_new(p, n, rb_ascii8bit_encindex()); }
API VALUE rb_str_new_cstr(const char *p) { return rb_str_new(p, (long)strlen(p)); }
API VALUE rb_str_new_static(const char *p, long n) { return rb_str_new(p, n); }
API VALUE rb_enc_str_new(const char *p, long n, rb_encoding *enc) { return str_new(p, n, rb_enc_to_index(enc)); }
API VALUE rb_enc_str_new_cstr(const char *p, rb_encoding *enc) { return rb_enc_str_new(p, (long)strlen(p), enc); }
API VALUE rb_usascii_str_new(const char *p, long n) { return rb_enc_str_new(p, n, rb_usascii_encoding()); }
API VALUE rb_usascii_str_new_cstr(const char *p) { return rb_usascii_str_new(p, (long)strlen(p)); }
API VALUE rb_utf8_str_new(const char *p, long n) { return rb_enc_str_new(p, n, rb_utf8_encoding()); }
API VALUE rb_utf8_str_new_cstr(const char *p) { return rb_utf8_str_new(p, (long)strlen(p)); }
API VALUE rb_utf8_str_new_static(const char *p, long n) { return rb_utf8_str_new(p, n); }
API VALUE rb_external_str_new(const char *p, long n) { return rb_external_str_new_with_enc(p, n, rb_default_external_encoding()); }
API VALUE
rb_external_str_new_with_enc(const char *p, long n, rb_encoding *enc)
{
    const VALUE s = rb_enc_str_new(p, n, enc);
    if (enc == rb_ascii8bit_encoding()) return s;
    if (enc == rb_usascii_encoding() && !rb_enc_str_asciionly_p(s)) return rb_enc_associate_index(s, rb_ascii8bit_encindex());
    return rb_str_conv_enc(s, enc, rb_default_internal_encoding());
}
API VALUE rb_external_str_new_cstr(const char *p) { return rb_external_str_new(p, (long)strlen(p)); }
API VALUE rb_str_buf_new(long capa) { if (capa < 0) rb_raise(rb_eArgError, "negative string size (or size too big)"); can_have(capa); const VALUE s = rb_str_new("", 0); api->str_ptr(s, capa); return s; }
API VALUE rb_str_cat(VALUE s, const char *p, long n) { if (n < 0) rb_raise(rb_eArgError, "negative string size (or size too big)"); return ck(api->str_cat(s, p, n)); }
API VALUE rb_str_cat_cstr(VALUE s, const char *p) { return rb_str_cat(s, p, (long)strlen(p)); }
API VALUE rb_str_cat2(VALUE s, const char *p) { return rb_str_cat_cstr(s, p); }
API VALUE rb_str_buf_cat(VALUE s, const char *p, long n) { return rb_str_cat(s, p, n); }
API VALUE rb_str_buf_cat2(VALUE s, const char *p) { return rb_str_cat_cstr(s, p); }
API VALUE rb_enc_str_buf_cat(VALUE s, const char *p, long n, rb_encoding *enc) { return rb_str_append(s, rb_enc_str_new(p, n, enc)); }
API VALUE rb_str_append(VALUE s, VALUE t) { CORE1(rb_cString, s, "<<", rb_string_value(&t)); return s; }
API VALUE rb_str_buf_append(VALUE s, VALUE t) { return rb_str_append(s, t); }
API VALUE rb_str_concat(VALUE s, VALUE t) { CORE1(rb_cString, s, "<<", t); return s; }
API VALUE rb_str_dup(VALUE s) { return ck(api->str_dup(s)); }
API VALUE rb_str_resurrect(VALUE s) { return rb_str_dup(s); }
API VALUE rb_str_new_shared(VALUE s) { return rb_str_dup(s); }
API VALUE rb_str_freeze(VALUE s) { return rb_obj_freeze(s); }
API VALUE rb_str_new_frozen(VALUE s) { return api->frozen(s) ? s : rb_str_freeze(rb_str_dup(s)); }
API VALUE rb_str_to_interned_str(VALUE s) { return api->interned(CORE0(rb_cString, s, "-@")); }
API VALUE rb_enc_interned_str(const char *p, long n, rb_encoding *enc) { return rb_str_to_interned_str(rb_enc_str_new(p, n, enc ? enc : rb_usascii_encoding())); }
API VALUE rb_enc_interned_str_cstr(const char *p, rb_encoding *enc) { return rb_enc_interned_str(p, (long)strlen(p), enc); }
API VALUE rb_interned_str(const char *p, long n) { return rb_enc_interned_str(p, n, NULL); }
API VALUE rb_interned_str_cstr(const char *p) { return rb_interned_str(p, (long)strlen(p)); }
API VALUE rb_str_plus(VALUE a, VALUE b) { return CORE1(rb_cString, a, "+", b); }
API VALUE rb_str_times(VALUE a, VALUE b) { return CORE1(rb_cString, a, "*", b); }
API VALUE rb_str_equal(VALUE a, VALUE b) { return CORE1(rb_cString, a, "==", b); }
API VALUE rb_str_replace(VALUE a, VALUE b) { return CORE1(rb_cString, a, "replace", b); }
API VALUE rb_str_inspect(VALUE s) { return CORE0(rb_cString, s, "inspect"); }
API VALUE rb_str_intern(VALUE s) { return CORE0(rb_cString, s, "to_sym"); }
API VALUE rb_str_length(VALUE s) { return CORE0(rb_cString, s, "length"); }
API int
rb_str_cmp(VALUE a, VALUE b)
{
    return rb_cmpint(CORE1(rb_cString, a, "<=>", b), a, b);
}
API VALUE rb_str_substr(VALUE s, long beg, long len) { return CORE2(rb_cString, s, "[]", LONG2NUM(beg), LONG2NUM(len)); }
API VALUE rb_str_subseq(VALUE s, long beg, long len) { return CORE2(rb_cString, s, "byteslice", LONG2NUM(beg), LONG2NUM(len)); }
API VALUE rb_str_drop_bytes(VALUE s, long len) { CORE1(rb_cString, s, "replace", rb_str_subseq(s, len < RSTRING_LEN(s) ? len : RSTRING_LEN(s), RSTRING_LEN(s))); return s; }
API VALUE rb_str_split(VALUE s, const char *sep) { return CORE1(rb_cString, s, "split", rb_str_new_cstr(sep)); }
API void rb_str_modify(VALUE s) { rb_check_frozen(s); api->str_modified(s); }
API void rb_garuby_coderange_clear(VALUE s) { api->str_modified(s); }
API void
rb_str_modify_expand(VALUE s, long expand)
{
    if (expand < 0) rb_raise(rb_eArgError, "negative expanding string size");
    rb_check_frozen(s);
    const long len = api->str_len(s);
    if (expand >= LONG_MAX - len) rb_raise(rb_eArgError, "string size too big");
    can_have(len + expand);
    api->str_ptr(s, len + expand);
    api->str_modified(s);
}
API void rb_str_set_len(VALUE s, long n) { rb_check_frozen(s); api->str_set_len(s, n); }
API VALUE
rb_str_resize(VALUE s, long n)
{
    if (n < 0) rb_raise(rb_eArgError, "negative string size (or size too big)");
    const long old = api->str_len(s);
    rb_check_frozen(s);
    if (n == old) return s;
    can_have(n);
    char *const p = api->str_ptr(s, n);
    if (n > old) memset(p + old, 0, (size_t)(n - old));
    api->str_set_len(s, n);
    return s;
}
/* never 0: liquid-c doubles it until its write fits */
API size_t rb_str_capacity(VALUE s) { const long n = api->str_capacity(s); return n > 1 ? (size_t)n - 1 : 1; }
/* (only the lock itself: garuby's own methods do not look at it) */
API VALUE rb_str_locktmp(VALUE s) { if (!NIL_P(rb_ivar_get(s, NAME("__tmplock")))) rb_raise(rb_eRuntimeError, "temporal locking already locked string"); ck(api->ivar_set(s, NAME("__tmplock"), Qtrue)); return s; }
API VALUE rb_str_unlocktmp(VALUE s) { if (NIL_P(rb_ivar_get(s, NAME("__tmplock")))) rb_raise(rb_eRuntimeError, "temporal unlocking already unlocked string"); ck(api->ivar_set(s, NAME("__tmplock"), Qnil)); return s; }
API VALUE rb_str_to_str(VALUE v) { return convert(v, T_STRING, "String", "to_str", 1); }
API VALUE rb_string_value(volatile VALUE *p) { if (api->str_len(*p) < 0) *p = rb_str_to_str(*p); return *p; }
API char *rb_string_value_ptr(volatile VALUE *p) { return rb_string_ptr(rb_string_value(p)); }
API char *
rb_string_value_cstr(volatile VALUE *p)
{
    const VALUE s = rb_string_value(p);
    char *const c = rb_string_ptr(s);
    api->str_terminate(s);
    if (strlen(c) != (size_t)rb_string_len(s)) rb_raise(rb_eArgError, "string contains null byte");
    return c;
}
API VALUE rb_obj_as_string(VALUE v) { if (RB_TYPE_P(v, T_STRING)) return v; const VALUE s = SEND0(v, "to_s"); return RB_TYPE_P(s, T_STRING) ? s : rb_any_to_s(v); }
API st_index_t rb_memhash(const void *p, long n) { return rb_st_hash(p, (size_t)n, 0); }

API const char ruby_hexdigits[] = "0123456789abcdef0123456789ABCDEF";
API VALUE rb_usascii_str_new_static(const char *p, long n) { return rb_usascii_str_new(p, n); }
API VALUE rb_filesystem_str_new(const char *p, long n) { return rb_enc_str_new(p, n, rb_filesystem_encoding()); }
API VALUE rb_filesystem_str_new_cstr(const char *p) { return rb_filesystem_str_new(p, (long)strlen(p)); }
API VALUE rb_locale_str_new(const char *p, long n) { return rb_enc_str_new(p, n, rb_locale_encoding()); }
API VALUE rb_locale_str_new_cstr(const char *p) { return rb_locale_str_new(p, (long)strlen(p)); }

/* printf's formats, and PRIsVALUE ("%li\v": to_s, with + inspect), appended to `out` */
static void
format_to(VALUE out, const char *fmt, va_list ap)
{
    for (const char *p = fmt; *p; ) {
        if (*p != '%') { const size_t n = strcspn(p, "%"); rb_str_cat(out, p, (long)n); p += n; continue; }
        const char *const start = p++;
        int plus = 0, minus = 0, stars = 0, star[2];
        long width = 0, prec = -1;
        for (; *p && strchr("-+ #0", *p); p++) { plus |= *p == '+'; minus |= *p == '-'; }
        if (*p == '*') { width = star[stars++] = va_arg(ap, int); p++; } else while (ISDIGIT(*p)) width = width * 10 + *p++ - '0';
        if (*p == '.') { p++; prec = 0; if (*p == '*') { prec = star[stars++] = va_arg(ap, int); p++; } else while (ISDIGIT(*p)) prec = prec * 10 + *p++ - '0'; }
        char mod = 0;
        while (*p && strchr("hlzjtLq", *p)) { mod = mod == 'l' && *p == 'l' ? 'q' : *p; p++; }
        const char conv = *p ? *p++ : 0;
        if (conv == '%') { rb_str_cat(out, "%", 1); continue; }
        if (conv == 'i' && mod == 'l' && *p == '\v') {
            p++;
            const VALUE v = va_arg(ap, VALUE);
            VALUE s = plus ? rb_inspect(v) : rb_obj_as_string(v);
            long n = RSTRING_LEN(s);
            rb_encoding *const both = rb_enc_compatible(out, s);
            if (both) rb_enc_associate(out, both);
            if (prec >= 0 && prec < n) n = prec;
            if (width < 0) { minus = 1; width = -width; }
            for (long k = n; !minus && k < width; k++) rb_str_cat(out, " ", 1);
            rb_str_cat(out, RSTRING_PTR(s), n);
            for (long k = n; minus && k < width; k++) rb_str_cat(out, " ", 1);
            RB_GC_GUARD(s);
            continue;
        }
        char spec[64], small[128];
        const size_t sl = (size_t)(p - start);
        if (sl >= sizeof spec) rb_raise(rb_eArgError, "a format too long");
        memcpy(spec, start, sl);
        spec[sl] = 0;
        char *buf = small;
        size_t size = sizeof small;
        int n = 0;
#define PRINT(T, promoted) do { const T x_ = (T)va_arg(ap, promoted); for (;;) { \
            n = stars == 2 ? snprintf(buf, size, spec, star[0], star[1], x_) : stars == 1 ? snprintf(buf, size, spec, star[0], x_) : snprintf(buf, size, spec, x_); \
            if (n < 0 || (size_t)n < size) break; \
            size = (size_t)n + 1; buf = api->buffer_new((long)size); } } while (0)
        switch (conv) {
          case 'd': case 'i': case 'o': case 'u': case 'x': case 'X': case 'c':
            if (mod == 'l') PRINT(long, long); else if (mod == 'q') PRINT(long long, long long);
            else if (mod == 'z') PRINT(size_t, size_t); else if (mod == 'j') PRINT(intmax_t, intmax_t);
            else if (mod == 't') PRINT(ptrdiff_t, ptrdiff_t); else PRINT(int, int);
            break;
          case 'e': case 'E': case 'f': case 'F': case 'g': case 'G': case 'a': case 'A':
            if (mod == 'L') PRINT(long double, long double); else PRINT(double, double);
            break;
          case 's': {
            const char *const a = va_arg(ap, char *);
            const char *const x = a ? a : "(null)";
            const size_t need = (prec >= 0 ? strnlen(x, (size_t)prec) : strlen(x)) + (size_t)(width < 0 ? -width : width) + 1;
            if (need > size) buf = api->buffer_new((long)(size = need));
            n = stars == 2 ? snprintf(buf, size, spec, star[0], star[1], x) : stars == 1 ? snprintf(buf, size, spec, star[0], x) : snprintf(buf, size, spec, x);
            break;
          }
          case 'p': PRINT(void *, void *); break;
          default: rb_raise(rb_eArgError, "malformed format string - %%%c", conv ? conv : ' ');
        }
#undef PRINT
        rb_str_cat(out, buf, n);
        if (buf != small) api->buffer_free(buf);
    }
}
API VALUE rb_vsprintf(const char *fmt, va_list ap) { const VALUE s = rb_str_new("", 0); format_to(s, fmt, ap); return s; }
API VALUE rb_sprintf(const char *fmt, ...) { va_list ap; va_start(ap, fmt); const VALUE s = rb_vsprintf(fmt, ap); va_end(ap); return s; }
API VALUE rb_enc_sprintf(rb_encoding *enc, const char *fmt, ...) { va_list ap; va_start(ap, fmt); const VALUE s = rb_vsprintf(fmt, ap); va_end(ap); return rb_enc_associate(s, enc); }
API VALUE rb_str_catf(VALUE str, const char *fmt, ...) { va_list ap; va_start(ap, fmt); format_to(str, fmt, ap); va_end(ap); return str; }
API VALUE rb_f_sprintf(int argc, const VALUE *argv) { return COREV(rb_mKernel, rb_mKernel, "format", argc, argv); }
API VALUE
rb_str_format(int argc, const VALUE *argv, VALUE fmt)
{
    VALUE a[argc + 1];
    a[0] = fmt;
    for (int i = 0; i < argc; i++) a[i + 1] = argv[i];
    return rb_f_sprintf(argc + 1, a);
}

/* ---- encodings: by CRuby's index; filled at the first use (extensions read ->name) ---- */
static struct rb_garuby_encoding encodings[128];
static rb_encoding *
encoding_at(int i)
{
    struct rb_garuby_encoding *const e = &encodings[i];
    const ID name = api->enc_name(i);
    if (!name || i >= (int)(sizeof encodings / sizeof *encodings)) return NULL;
    e->ruby_encoding_index = i;
    e->min_enc_len = api->enc_is(i, 0);
    e->max_enc_len = api->enc_is(i, 1);
    e->name = api->id_name(name);
    return e;
}
#define ENC(i) (encodings[i].name ? &encodings[i] : encoding_at(i))
#define ENC_INDEX(e) ((e) ? (e)->ruby_encoding_index : -1)
API int rb_ascii8bit_encindex(void) { return 0; }
API int rb_utf8_encindex(void) { return 1; }
API int rb_usascii_encindex(void) { return 2; }
API rb_encoding *rb_ascii8bit_encoding(void) { return ENC(0); }
API rb_encoding *rb_utf8_encoding(void) { return ENC(1); }
API rb_encoding *rb_usascii_encoding(void) { return ENC(2); }
API rb_encoding *rb_enc_from_index(int i) { return i < 0 ? NULL : i < (int)(sizeof encodings / sizeof *encodings) && encodings[i].name ? &encodings[i] : encoding_at(i); }
API int rb_enc_to_index(rb_encoding *e) { return e ? ENC_INDEX(e) : 0; }
API const char *rb_enc_name(rb_encoding *e) { return e->name; }
/* the index of an Encoding object, or of what a name names (-1) */
API int
rb_to_encoding_index(VALUE v)
{
    if (NIL_P(v)) return -1;
    if (RB_TYPE_P(v, T_STRING)) return rb_enc_find_index(StringValueCStr(v));
    if (!RTEST(rb_obj_is_kind_of(v, rb_cEncoding))) return rb_to_encoding_index(rb_str_to_str(v));
    const VALUE name = CORE0(rb_cEncoding, v, "name");
    return api->enc_find(RSTRING_PTR(name), RSTRING_LEN(name));
}
static VALUE find_encoding(VALUE name) { return OWN1(rb_cEncoding, "find", name); }
API int
rb_enc_find_index(const char *name)
{
    const int i = api->enc_find(name, (long)strlen(name));
    if (i >= 0) return i;
    if (strcasecmp(name, "external") == 0 || strcasecmp(name, "locale") == 0 || strcasecmp(name, "filesystem") == 0) return rb_enc_to_index(rb_default_external_encoding());
    return strcasecmp(name, "internal") == 0 && rb_default_internal_encoding() ? rb_enc_to_index(rb_default_internal_encoding()) : -1;
}
API rb_encoding *rb_enc_find(const char *name) { return rb_enc_from_index(rb_enc_find_index(name)); }
API VALUE rb_enc_from_encoding(rb_encoding *e) { return e ? find_encoding(rb_utf8_str_new_cstr(rb_enc_name(e))) : Qnil; }
API rb_encoding *rb_to_encoding(VALUE v) { return rb_enc_from_index(rb_to_encoding_index(RB_TYPE_P(v, T_STRING) ? find_encoding(v) : v)); }
API rb_encoding *rb_find_encoding(VALUE v) { return rb_enc_from_index(rb_to_encoding_index(v)); }
API VALUE
rb_enc_associate_index(VALUE v, int i)
{
    rb_check_frozen(v);
    if (!api->enc_name(i)) rb_raise(rb_eEncodingError, "encoding index out of bound: %d", i);
    if (RB_TYPE_P(v, T_STRING)) api->str_set_enc(v, i);
    else if (rb_enc_get_index(v) < 0) rb_raise(rb_eArgError, "cannot set encoding on non-encoding capable object");
    return v;
}
API VALUE rb_enc_associate(VALUE v, rb_encoding *e) { return rb_enc_associate_index(v, rb_enc_to_index(e)); }
API void rb_enc_set_index(VALUE v, int i) { rb_enc_associate_index(v, i); }
API VALUE
rb_obj_encoding(VALUE v)
{
    switch (rb_type(v)) {
      case T_STRING: return CORE0(rb_cString, v, "encoding");
      case T_SYMBOL: return CORE0(rb_cSymbol, v, "encoding");
      case T_REGEXP: return CORE0(rb_cRegexp, v, "encoding");
      case T_FILE: {
        const VALUE e = SEND0(v, "internal_encoding");       /* (CRuby calls them) */
        return NIL_P(e) ? SEND0(v, "external_encoding") : e;
      }
      default:
        if (!RTEST(rb_obj_is_kind_of(v, rb_cEncoding))) rb_raise(rb_eTypeError, "unknown encoding");
        return v;
    }
}
API int
rb_enc_get_index(VALUE v)
{
    switch (rb_type(v)) {
      case T_STRING: return api->str_enc(v);
      case T_SYMBOL: case T_REGEXP: case T_FILE: return rb_to_encoding_index(rb_obj_encoding(v));
      default: return rb_cEncoding != Qnil && RTEST(rb_obj_is_kind_of(v, rb_cEncoding)) ? rb_to_encoding_index(v) : -1;
    }
}
API rb_encoding *rb_enc_get(VALUE v) { return rb_enc_from_index(rb_enc_get_index(v)); }
API void rb_enc_copy(VALUE to, VALUE from) { rb_enc_associate_index(to, rb_enc_get_index(from)); }
API int rb_enc_mbminlen(rb_encoding *e) { return api->enc_is(ENC_INDEX(e), 0); }
API int rb_enc_mbmaxlen(rb_encoding *e) { return api->enc_is(ENC_INDEX(e), 1); }
API int rb_enc_asciicompat(rb_encoding *e) { return api->enc_is(ENC_INDEX(e), 2); }
API int rb_enc_str_asciicompat_p(VALUE s) { return rb_enc_asciicompat(rb_enc_get(s)); }
API int rb_enc_dummy_p(rb_encoding *e) { return RTEST(CORE0(rb_cEncoding, rb_enc_from_encoding(e), "dummy?")); }
API VALUE rb_enc_default_external(void) { return OWN0(rb_cEncoding, "default_external"); }
API VALUE rb_enc_default_internal(void) { return OWN0(rb_cEncoding, "default_internal"); }
API rb_encoding *rb_default_external_encoding(void) { return rb_enc_from_index(rb_to_encoding_index(rb_enc_default_external())); }
API rb_encoding *rb_default_internal_encoding(void) { return rb_enc_from_index(rb_to_encoding_index(rb_enc_default_internal())); }
API rb_encoding *rb_locale_encoding(void) { return rb_default_external_encoding(); }
API rb_encoding *rb_filesystem_encoding(void) { return rb_default_external_encoding(); }
/* ONIGENC_CONSTRUCT_MBCLEN_*: the length, -1 invalid, -1 - n when n more bytes are needed */
API int
rb_enc_precise_mbclen(const char *s, const char *end, rb_encoding *e)
{
    const unsigned char *const p = (const unsigned char *)s;
    const long n = end - s;
    if (n <= 0) return -2;
    if (ENC_INDEX(e) == 2) return *p < 0x80 ? 1 : -1;
    if (ENC_INDEX(e) != 1) return api->enc_len(ENC_INDEX(e), s, n);
    const int len = *p < 0x80 ? 1 : *p < 0xc2 ? 0 : *p < 0xe0 ? 2 : *p < 0xf0 ? 3 : *p < 0xf5 ? 4 : 0;
    if (len == 0) return -1;
    for (int i = 1; i < len; i++) {
        if (i >= n) return -1 - (len - i);
        const unsigned char lo = i > 1 ? 0x80 : *p == 0xe0 ? 0xa0 : *p == 0xf0 ? 0x90 : 0x80, hi = i > 1 ? 0xbf : *p == 0xed ? 0x9f : *p == 0xf4 ? 0x8f : 0xbf;
        if (p[i] < lo || p[i] > hi) return -1;
    }
    return len;
}
API int
rb_enc_mbclen(const char *p, const char *end, rb_encoding *e)
{
    const int n = rb_enc_precise_mbclen(p, end, e);
    return n > 0 ? n : p + rb_enc_mbminlen(e) <= end ? rb_enc_mbminlen(e) : (int)(end > p ? end - p : 1);
}
API int rb_enc_fast_mbclen(const char *p, const char *end, rb_encoding *e) { return rb_enc_mbclen(p, end, e); }
API long rb_enc_strlen(const char *p, const char *end, rb_encoding *e) { long n = 0; for (; p < end; n++) p += rb_enc_mbclen(p, end, e); return n; }
API unsigned int
rb_enc_codepoint_len(const char *p, const char *end, int *len, rb_encoding *e)
{
    if (p >= end) rb_raise(rb_eArgError, "empty string");
    const int n = rb_enc_precise_mbclen(p, end, e);
    if (n <= 0) rb_raise(rb_eArgError, "invalid byte sequence in %s", rb_enc_name(e));
    if (len) *len = n;
    return api->enc_code(ENC_INDEX(e), p, end - p);
}
API int rb_enc_codelen(int c, rb_encoding *e) { return api->enc_code_len(ENC_INDEX(e), (unsigned)c); }
API VALUE rb_enc_uint_chr(unsigned int c, rb_encoding *e) { return CORE1(rb_cInteger, UINT2NUM(c), "chr", rb_enc_from_encoding(e)); }
API int rb_enc_mbcput(unsigned int c, void *buf, rb_encoding *e) { const VALUE s = rb_enc_uint_chr(c, e); memcpy(buf, RSTRING_PTR(s), (size_t)RSTRING_LEN(s)); return (int)RSTRING_LEN(s); }
API char *
rb_enc_left_char_head(const char *s, const char *p, const char *end, rb_encoding *e)
{
    while (s < p) { const int n = rb_enc_mbclen(s, end, e); if (s + n > p) break; s += n; }
    return (char *)(uintptr_t)s;
}
API char *
rb_enc_right_char_head(const char *s, const char *p, const char *end, rb_encoding *e)
{
    char *const h = rb_enc_left_char_head(s, p, end, e);
    return h < p ? h + rb_enc_mbclen(h, end, e) : h;
}
API char *rb_enc_prev_char(const char *s, const char *p, const char *end, rb_encoding *e) { return p <= s ? NULL : rb_enc_left_char_head(s, p - 1, end, e); }
static const int coderanges[] = { ENC_CODERANGE_UNKNOWN, ENC_CODERANGE_7BIT, ENC_CODERANGE_VALID, ENC_CODERANGE_BROKEN };
API int rb_enc_str_coderange(VALUE s) { return coderanges[api->str_coderange(s, 1)]; }
/* ENC_CODERANGE: only what is known (its bytes may be C's to write yet) */
API int rb_garuby_coderange(VALUE s) { return coderanges[api->str_coderange(s, 0)]; }
API int rb_enc_str_asciionly_p(VALUE s) { return rb_enc_str_coderange(s) == ENC_CODERANGE_7BIT; }
API rb_encoding *rb_enc_compatible(VALUE a, VALUE b) { return rb_enc_from_index(rb_to_encoding_index(OWN2(rb_cEncoding, "compatible?", a, b))); }
static const char *enc_inspect(rb_encoding *e) { return !e ? "?" : ENC_INDEX(e) == 0 ? "BINARY (ASCII-8BIT)" : rb_enc_name(e); }
API rb_encoding *
rb_enc_check(VALUE a, VALUE b)
{
    rb_encoding *const e = rb_enc_compatible(a, b);
    if (!e) rb_raise(rb_eEncCompatError, "incompatible character encodings: %s and %s", enc_inspect(rb_enc_get(a)), enc_inspect(rb_enc_get(b)));
    return e;
}
API void rb_must_asciicompat(VALUE s) { if (!rb_enc_str_asciicompat_p(s)) rb_raise(rb_eEncCompatError, "ASCII incompatible encoding: %s", rb_enc_name(rb_enc_get(s))); }
API VALUE rb_str_encode(VALUE s, VALUE to, int flags, VALUE opts) { (void)flags; if (NIL_P(opts)) return CORE1(rb_cString, s, "encode", to); const VALUE a[2] = { to, opts }; return COREB(rb_cString, s, "encode", 2, a, 0, 1); }
static VALUE conv_enc(VALUE p) { const VALUE *const a = (const VALUE *)p; return CORE2(rb_cString, a[0], "encode", a[1], a[2]); }
/* as it was when it cannot be converted */
API VALUE
rb_str_conv_enc(VALUE s, rb_encoding *from, rb_encoding *to)
{
    if (!to || from == to) return s;
    if ((rb_enc_asciicompat(to) && from && rb_enc_asciicompat(from) && rb_enc_str_asciionly_p(s)) || to == rb_ascii8bit_encoding()) {
        return rb_enc_get(s) == to ? s : rb_enc_associate(rb_str_dup(s), to);
    }
    const VALUE a[3] = { s, rb_enc_from_encoding(to), rb_enc_from_encoding(from ? from : rb_enc_get(s)) };
    int state = 0;
    const VALUE outer = rb_errinfo(), r = rb_protect(conv_enc, (VALUE)a, &state);
    if (state) { rb_set_errinfo(outer); return s; }
    return r;
}
API VALUE rb_str_export_to_enc(VALUE s, rb_encoding *e) { return rb_str_conv_enc(s, rb_enc_get(s), e); }

/* ---- conversions with options (rb_econv_*): what zlib uses, over String#encode ---- */
API int
rb_econv_prepare_opts(VALUE opt, VALUE *opts)
{
    if (NIL_P(opt)) { *opts = Qnil; return 0; }
    int flags = 0, newline = 0;
    VALUE v = rb_hash_aref(opt, SYMBOL("invalid"));
    if (v == SYMBOL("replace")) flags |= ECONV_INVALID_REPLACE;
    else if (!NIL_P(v)) rb_raise(rb_eArgError, "unknown value for invalid character option");
    v = rb_hash_aref(opt, SYMBOL("undef"));
    if (v == SYMBOL("replace")) flags |= ECONV_UNDEF_REPLACE;
    else if (!NIL_P(v)) rb_raise(rb_eArgError, "unknown value for undefined character option");
    v = rb_hash_aref(opt, SYMBOL("replace"));
    if (!NIL_P(v) && !(flags & ECONV_INVALID_REPLACE)) flags |= ECONV_UNDEF_REPLACE;
    v = rb_hash_aref(opt, SYMBOL("xml"));
    if (v == SYMBOL("text")) flags |= ECONV_XML_TEXT_DECORATOR | ECONV_UNDEF_HEX_CHARREF;
    else if (v == SYMBOL("attr")) flags |= ECONV_XML_ATTR_CONTENT_DECORATOR | ECONV_XML_ATTR_QUOTE_DECORATOR | ECONV_UNDEF_HEX_CHARREF;
    else if (SYMBOL_P(v)) rb_raise(rb_eArgError, "unexpected value for xml option: %"PRIsVALUE, rb_sym2str(v));
    else if (!NIL_P(v)) rb_raise(rb_eArgError, "unexpected value for xml option");
    v = rb_hash_aref(opt, SYMBOL("newline"));
    if (!NIL_P(v)) {
        newline = 2;
        if (v == SYMBOL("universal")) flags |= ECONV_UNIVERSAL_NEWLINE_DECORATOR;
        else if (v == SYMBOL("crlf")) flags |= ECONV_CRLF_NEWLINE_DECORATOR;
        else if (v == SYMBOL("cr")) flags |= ECONV_CR_NEWLINE_DECORATOR;
        else if (v == SYMBOL("lf")) flags |= ECONV_LF_NEWLINE_DECORATOR;
        else if (SYMBOL_P(v)) rb_raise(rb_eArgError, "unexpected value for newline option: %"PRIsVALUE, rb_sym2str(v));
        else rb_raise(rb_eArgError, "unexpected value for newline option");
    }
    int set = 0;
#define NEWLINE(name, flag) v = rb_hash_aref(opt, SYMBOL(name)); if (RTEST(v)) set |= flag; newline |= !NIL_P(v)
    NEWLINE("universal_newline", ECONV_UNIVERSAL_NEWLINE_DECORATOR);
    NEWLINE("crlf_newline", ECONV_CRLF_NEWLINE_DECORATOR);
    NEWLINE("cr_newline", ECONV_CR_NEWLINE_DECORATOR);
    NEWLINE("lf_newline", ECONV_LF_NEWLINE_DECORATOR);
#undef NEWLINE
    if (newline == 1) flags |= set;
    else if (newline == 3) rb_warning(":newline option precedes other newline options");

    VALUE h = Qnil;
    v = rb_hash_aref(opt, SYMBOL("replace"));
    if (!NIL_P(v)) {
        StringValue(v);
        if (rb_enc_str_coderange(v) == ENC_CODERANGE_BROKEN) rb_raise(rb_eArgError, "replacement string is broken: %"PRIsVALUE" as %s", CORE0(rb_cString, v, "dump"), rb_enc_name(rb_enc_get(v)));
        h = rb_hash_new();
        rb_hash_aset(h, SYMBOL("replace"), rb_str_new_frozen(v));
    }
    v = rb_hash_aref(opt, SYMBOL("fallback"));
    if (!NIL_P(v)) {
        const VALUE hash = rb_check_hash_type(v);
        if (!NIL_P(hash) || rb_respond_to(v, rb_intern("[]"))) {
            if (NIL_P(h)) h = rb_hash_new();
            rb_hash_aset(h, SYMBOL("fallback"), NIL_P(hash) ? v : hash);
        }
    }
    if (!NIL_P(h)) rb_hash_freeze(h);
    *opts = h;
    return flags;
}
/* the options of String#encode that `flags` and `replace` (or nil) are */
static VALUE
encode_options(int flags, VALUE replace)
{
    const VALUE h = rb_hash_new();
#define SET(name, v) rb_hash_aset(h, SYMBOL(name), v)
    if ((flags & ECONV_INVALID_MASK) == ECONV_INVALID_REPLACE) SET("invalid", SYMBOL("replace"));
    if ((flags & ECONV_UNDEF_MASK) == ECONV_UNDEF_REPLACE) SET("undef", SYMBOL("replace"));
    if (!NIL_P(replace)) SET("replace", replace);
    if (flags & ECONV_XML_TEXT_DECORATOR) SET("xml", SYMBOL("text"));
    if (flags & ECONV_XML_ATTR_CONTENT_DECORATOR) SET("xml", SYMBOL("attr"));
    if (flags & ECONV_UNIVERSAL_NEWLINE_DECORATOR) SET("universal_newline", Qtrue);
    if (flags & ECONV_CRLF_NEWLINE_DECORATOR) SET("crlf_newline", Qtrue);
    if (flags & ECONV_CR_NEWLINE_DECORATOR) SET("cr_newline", Qtrue);
    if (flags & ECONV_LF_NEWLINE_DECORATOR) SET("lf_newline", Qtrue);
#undef SET
    return h;
}
struct encode { VALUE str; rb_encoding *from, *to; int flags; VALUE replace; };
static VALUE
encode_with(VALUE p)
{
    const struct encode *const e = (const struct encode *)p;
    const VALUE a[3] = { rb_enc_from_encoding(e->to), rb_enc_from_encoding(e->from), encode_options(e->flags, e->replace) };
    int n = 3;
    const int kw = kw_args(&n, a, 1);
    return COREB(rb_cString, e->str, "encode", n, a, 0, kw);
}
/* as it was when it cannot be converted */
API VALUE
rb_str_conv_enc_opts(VALUE s, rb_encoding *from, rb_encoding *to, int flags, VALUE opts)
{
    if (!to) return s;
    if (!from) from = rb_enc_get(s);
    if (from == to) return s;
    if ((rb_enc_asciicompat(to) && rb_enc_asciicompat(from) && rb_enc_str_asciionly_p(s)) || to == rb_ascii8bit_encoding()) {
        return rb_enc_get(s) == to ? s : rb_enc_associate(rb_str_dup(s), to);
    }
    const struct encode e = { s, from, to, flags, NIL_P(opts) ? Qnil : rb_hash_aref(opts, SYMBOL("replace")) };
    int state = 0;
    const VALUE outer = rb_errinfo(), r = rb_protect(encode_with, (VALUE)&e, &state);
    if (state) { rb_set_errinfo(outer); return s; }
    return r;
}
/* A conversion of parts: `rest` is the start of a character that has no end yet, `order` what the mark of UTF-16 and UTF-32 said.
 * (No VALUE in it: it is closed by a dfree.) */
struct rb_econv_t { rb_encoding *from, *to, *order; int flags, unit, rest_len; unsigned char rest[8]; rb_encoding *replace_enc; long replace_len; char replace[]; };
API rb_econv_t *
rb_econv_open_opts(const char *source, const char *destination, int flags, VALUE opts)
{
    rb_encoding *const from = rb_enc_find(source), *const to = rb_enc_find(destination);
    if (!from || !to) return NULL;
    /* (CRuby's NULL is a conversion there is none of; garuby has fewer, and must not pass text on as it is) */
    if (rb_enc_dummy_p(from) && strcmp(from->name, "UTF-16") != 0 && strcmp(from->name, "UTF-32") != 0)
        rb_raise(rb_eNotImpError, "garuby does not convert from %s to %s", source, destination);
    if (!rb_enc_dummy_p(from) && from != to) {
        const VALUE a[4] = { rb_enc_str_new("\xa1\xa1", 2, from), INT2FIX(ENC_INDEX(from)), INT2FIX(ENC_INDEX(to)), INT2FIX(0) }, more[4] = { a[1], a[2], a[3], Qfalse };
        if (rb_ary_entry(ck(api->send(a[0], NAME("__convert"), 4, more, 0, 0)), 1) == INT2FIX(4)) rb_raise(rb_eNotImpError, "garuby does not convert from %s to %s", source, destination);
    }
    const VALUE rep = NIL_P(opts) ? Qnil : rb_hash_aref(opts, SYMBOL("replace"));
    const long n = NIL_P(rep) ? 0 : RSTRING_LEN(rep);
    rb_econv_t *const ec = ruby_xcalloc(1, sizeof *ec + (size_t)n);
    ec->from = from;
    ec->to = to;
    ec->flags = flags;
    ec->unit = strcmp(from->name, "UTF-32") == 0 ? 4 : 2;
    if (!NIL_P(rep)) { ec->replace_enc = rb_enc_get(rep); ec->replace_len = n; memcpy(ec->replace, RSTRING_PTR(rep), (size_t)n); }
    return ec;
}
API void rb_econv_close(rb_econv_t *ec) { ruby_xfree(ec); }
API void rb_econv_check_error(rb_econv_t *ec) { (void)ec; }        /* (they were raised) */
static VALUE
econv_part(const rb_econv_t *ec, rb_encoding *from, const void *p, long n)
{
    const VALUE rep = ec->replace_enc ? rb_enc_str_new(ec->replace, ec->replace_len, ec->replace_enc) : Qnil;
    const struct encode e = { rb_str_new(p, n), from, ec->to, ec->flags, rep };
    return encode_with((VALUE)&e);
}
/* the byte order, once its mark is there: how long the mark is.  (It raises: `rest` is empty by then, or the next call writes on
 * from where this one stopped; `order` stays unset, and the reader is asked for its mark again, as CRuby's) */
static int
econv_mark(rb_econv_t *ec, const unsigned char *p)
{
    static const unsigned char marks[4][4] = { { 0xfe, 0xff }, { 0xff, 0xfe }, { 0, 0, 0xfe, 0xff }, { 0xff, 0xfe, 0, 0 } };
    static const char *const names[4] = { "UTF-16BE", "UTF-16LE", "UTF-32BE", "UTF-32LE" };
    const int at = ec->unit == 2 ? 0 : 2;
    for (int i = at; i < at + 2; i++) if (memcmp(p, marks[i], (size_t)ec->unit) == 0) { ec->order = rb_enc_find(names[i]); return ec->unit; }
    econv_part(ec, ec->from, p, ec->unit);      /* (raises, or replaces) */
    ec->order = rb_enc_find(names[at]);
    return ec->unit;
}
/* the length of the character at p, 0 when more is to come */
static long
econv_char(const rb_econv_t *ec, const unsigned char *p, long n)
{
    if (n < ec->unit) return 0;
    if (ec->unit == 2 && (p[strcmp(ec->order->name, "UTF-16BE") == 0 ? 0 : 1] & 0xfc) == 0xd8) return n < 4 ? 0 : 4;
    return ec->unit;
}
API VALUE
rb_econv_str_convert(rb_econv_t *ec, VALUE src, int flags)
{
    (void)flags;        /* (always a part) */
    VALUE all = rb_str_new((const char *)ec->rest, ec->rest_len);
    rb_str_cat(all, RSTRING_PTR(src), RSTRING_LEN(src));
    ec->rest_len = 0;       /* (what raises below has taken it) */
    const unsigned char *p = (const unsigned char *)RSTRING_PTR(all);
    long n = RSTRING_LEN(all), used = 0;
    VALUE r = rb_enc_str_new(NULL, 0, ec->to);
    if (!ec->order && n >= ec->unit) used = econv_mark(ec, p);
    if (ec->order) {
        const long from = used;
        for (long c; (c = econv_char(ec, p + used, n - used)) > 0; ) used += c;
        if (used > from) r = econv_part(ec, ec->order, p + from, used - from);
    }
    ec->rest_len = (int)(n - used);
    memcpy(ec->rest, p + used, (size_t)(n - used));
    RB_GC_GUARD(all);
    return r;
}
/* One character at the most, as with ECONV_AFTER_OUTPUT: all that GzipReader#getc asks for. */
API rb_econv_result_t
rb_econv_convert(rb_econv_t *ec, const unsigned char **sp, const unsigned char *se, unsigned char **dp, unsigned char *de, int flags)
{
    if (!(flags & ECONV_AFTER_OUTPUT)) rb_raise(rb_eNotImpError, "rb_econv_convert without ECONV_AFTER_OUTPUT");
    while (*sp < se) {
        ec->rest[ec->rest_len++] = *(*sp)++;
        if (!ec->order) { if (ec->rest_len == ec->unit) { ec->rest_len = 0; econv_mark(ec, ec->rest); } continue; }
        const long n = econv_char(ec, ec->rest, ec->rest_len);
        if (n == 0) continue;
        ec->rest_len = 0;
        VALUE r = econv_part(ec, ec->order, ec->rest, n);
        if (RSTRING_LEN(r) > de - *dp) rb_raise(rb_eNotImpError, "rb_econv_convert: a character of %ld bytes", RSTRING_LEN(r));
        memcpy(*dp, RSTRING_PTR(r), (size_t)RSTRING_LEN(r));
        *dp += RSTRING_LEN(r);
        RB_GC_GUARD(r);
        return econv_after_output;
    }
    return econv_source_buffer_empty;
}

/* ---- Arrays ---- */
API VALUE rb_ary_new(void) { return ck(api->ary_new(0, NULL)); }
API VALUE
rb_ary_new_capa(long capa)
{
    if (capa < 0) rb_raise(rb_eArgError, "negative array size (or size too big)");
    if (capa > LONG_MAX / (long)sizeof(VALUE)) rb_raise(rb_eArgError, "array size too big");
    can_have(capa * (long)sizeof(VALUE));
    return rb_ary_new();
}
API VALUE rb_ary_new_from_values(long n, const VALUE *p) { return ck(api->ary_new(n, p)); }
API VALUE rb_ary_new_from_args(long n, ...) { VARARGS(a, n, n) return rb_ary_new_from_values(n, a); }
API VALUE rb_assoc_new(VALUE a, VALUE b) { const VALUE v[2] = { a, b }; return rb_ary_new_from_values(2, v); }
API long rb_array_len(VALUE a) { return api->ary_len(a); }
API const VALUE *rb_array_const_ptr(VALUE a) { return api->ary_ptr(a); }
API VALUE rb_ary_entry(VALUE a, long i) { return api->ary_entry(a, i); }
API VALUE rb_ary_push(VALUE a, VALUE x) { return ck(api->ary_push(a, x)); }
API VALUE rb_ary_cat(VALUE a, const VALUE *p, long n) { for (long i = 0; i < n; i++) rb_ary_push(a, p[i]); return a; }
API void rb_ary_store(VALUE a, long i, VALUE x) { if (!api->ary_store(a, i, x)) CORE2(rb_cArray, a, "[]=", LONG2NUM(i), x); }
API VALUE rb_ary_pop(VALUE a) { return CORE0(rb_cArray, a, "pop"); }
API VALUE rb_ary_shift(VALUE a) { return CORE0(rb_cArray, a, "shift"); }
API VALUE rb_ary_unshift(VALUE a, VALUE x) { return CORE1(rb_cArray, a, "unshift", x); }
API VALUE rb_ary_dup(VALUE a) { return ck(api->ary_dup(a)); }
API VALUE rb_ary_join(VALUE a, VALUE sep) { return CORE1(rb_cArray, a, "join", sep); }
API VALUE rb_ary_concat(VALUE a, VALUE b) { return CORE1(rb_cArray, a, "concat", b); }
API VALUE rb_ary_plus(VALUE a, VALUE b) { return CORE1(rb_cArray, a, "+", b); }
API VALUE rb_ary_clear(VALUE a) { return CORE0(rb_cArray, a, "clear"); }
API VALUE rb_ary_reverse(VALUE a) { return CORE0(rb_cArray, a, "reverse!"); }
API VALUE rb_ary_to_ary(VALUE v) { const VALUE a = rb_check_array_type(v); return NIL_P(a) ? rb_ary_new_from_values(1, &v) : a; }
API VALUE rb_ary_includes(VALUE a, VALUE x) { return CORE1(rb_cArray, a, "include?", x); }
API VALUE rb_ary_delete(VALUE a, VALUE x) { return CORE1(rb_cArray, a, "delete", x); }
API VALUE rb_ary_delete_at(VALUE a, long i) { return CORE1(rb_cArray, a, "delete_at", LONG2NUM(i)); }
API VALUE rb_ary_freeze(VALUE a) { return rb_obj_freeze(a); }
API VALUE rb_ary_subseq(VALUE a, long beg, long len) { return CORE2(rb_cArray, a, "[]", LONG2NUM(beg), LONG2NUM(len)); }
API VALUE rb_ary_aref(int argc, const VALUE *argv, VALUE a) { return COREV(rb_cArray, a, "[]", argc, argv); }
API VALUE
rb_ary_resize(VALUE a, long n)
{
    const long old = RARRAY_LEN(a);
    if (n > old) rb_ary_store(a, n - 1, Qnil);
    else if (n < old) CORE1(rb_cArray, a, "pop", LONG2NUM(old - n));
    return a;
}

/* ---- Hashes ---- */
API VALUE rb_hash_new(void) { return ck(api->hash_new()); }
API VALUE rb_hash_new_capa(long capa) { (void)capa; return rb_hash_new(); }
API size_t rb_hash_size_num(VALUE h) { return (size_t)api->hash_len(h); }
API VALUE rb_hash_size(VALUE h) { return LONG2FIX(api->hash_len(h)); }
API VALUE rb_hash_aref(VALUE h, VALUE k) { return CORE1(rb_cHash, h, "[]", k); }
API VALUE rb_hash_aset(VALUE h, VALUE k, VALUE v) { CORE2(rb_cHash, h, "[]=", k, v); return v; }
API void rb_hash_bulk_insert(long argc, const VALUE *argv, VALUE h) { for (long i = 0; i + 1 < argc; i += 2) rb_hash_aset(h, argv[i], argv[i + 1]); }
API VALUE rb_hash_lookup2(VALUE h, VALUE k, VALUE def) { return UNDEF_P(def) && !RTEST(CORE1(rb_cHash, h, "key?", k)) ? Qundef : CORE2(rb_cHash, h, "fetch", k, UNDEF_P(def) ? Qnil : def); }
API VALUE rb_hash_lookup(VALUE h, VALUE k) { return rb_hash_lookup2(h, k, Qnil); }
API VALUE rb_hash_fetch(VALUE h, VALUE k) { return CORE1(rb_cHash, h, "fetch", k); }
API VALUE rb_hash_has_key(VALUE h, VALUE k) { return CORE1(rb_cHash, h, "key?", k); }
API VALUE rb_hash_delete(VALUE h, VALUE k) { return CORE1(rb_cHash, h, "delete", k); }
API VALUE rb_hash_clear(VALUE h) { return CORE0(rb_cHash, h, "clear"); }
API VALUE rb_hash_keys(VALUE h) { return CORE0(rb_cHash, h, "keys"); }
API VALUE rb_hash_dup(VALUE h) { return CORE0(rb_cHash, h, "dup"); }
API VALUE rb_hash_freeze(VALUE h) { return rb_obj_freeze(h); }
API void rb_hash_set_ifnone(VALUE h, VALUE v) { CORE1(rb_cHash, h, "default=", v); }
API VALUE rb_hash_update_by(VALUE h, VALUE other, void *func) { (void)func; return CORE1(rb_cHash, h, "update", other); }
API void
rb_hash_foreach(VALUE h, int (*func)(VALUE, VALUE, VALUE), VALUE arg)
{
    struct gcx_jmp j;
    api->hash_iterating(h, 1);
    if (!TRY(j)) {
        END(j);
        api->hash_iterating(h, -1);
        jump();
    }
    for (long i = 0; ; i++) {
        const VALUE k = api->hash_entry(h, i, 0);
        if (k == RAISED) break;
        if (UNDEF_P(k)) continue;
        const int r = func(k, api->hash_entry(h, i, 1), arg);
        if (r == ST_DELETE) rb_hash_delete(h, k);
        else if (r == ST_STOP) break;
    }
    END(j);
    api->hash_iterating(h, -1);
}

/* ---- objects ---- */
API VALUE rb_class_of(VALUE o) { return api->class_of(o, 0); }
API VALUE rb_obj_class(VALUE o) { return api->class_of(o, 1); }
API VALUE rb_singleton_class(VALUE o) { return CORE0(rb_mKernel, o, "singleton_class"); }
API VALUE rb_obj_is_kind_of(VALUE o, VALUE k) { return ck(api->is_a(o, k)); }
API VALUE rb_obj_is_instance_of(VALUE o, VALUE k) { return rb_obj_class(o) == k ? Qtrue : Qfalse; }
API VALUE rb_obj_freeze(VALUE o) { api->freeze(o); return o; }
API VALUE rb_obj_freeze_inline(VALUE o) { return rb_obj_freeze(o); }
API VALUE rb_obj_frozen_p(VALUE o) { return api->frozen(o) ? Qtrue : Qfalse; }
API VALUE rb_obj_dup(VALUE o) { return CORE0(rb_mKernel, o, "dup"); }
API VALUE rb_obj_clone(VALUE o) { return CORE0(rb_mKernel, o, "clone"); }
API VALUE rb_obj_id(VALUE o) { return CORE0(rb_mKernel, o, "object_id"); }
/* (one ractor: what is left of it is that the object is frozen, as `Ractor.make_shareable` does to all it reaches) */
/* `seen`: the objects that were visited (by identity): what is frozen may hold what is not */
static void share(VALUE o, VALUE seen);
static int share_ivar(ID id, VALUE v, st_data_t seen) { (void)id; share(v, (VALUE)seen); return ST_CONTINUE; }
static int share_pair(VALUE k, VALUE v, VALUE seen) { share(k, seen); share(v, seen); return ST_CONTINUE; }
static void
share(VALUE o, VALUE seen)
{
    if (RB_SPECIAL_CONST_P(o) || RB_CLASS_VALUE_P(o) || RTEST(CORE1(rb_cHash, seen, "key?", o))) return;
    rb_hash_aset(seen, o, Qtrue);
    if (!api->frozen(o)) rb_obj_freeze(o);
    if (RB_TYPE_P(o, T_ARRAY)) for (long i = 0; i < RARRAY_LEN(o); i++) share(rb_ary_entry(o, i), seen);
    else if (RB_TYPE_P(o, T_HASH)) rb_hash_foreach(o, share_pair, seen);
    else if (RTEST(rb_obj_is_kind_of(o, rb_cStruct))) share(CORE0(rb_cStruct, o, "to_a"), seen);
    rb_ivar_foreach(o, share_ivar, (st_data_t)seen);
}
API VALUE rb_ractor_make_shareable(VALUE o) { share(o, CORE0(rb_cHash, rb_hash_new(), "compare_by_identity")); return o; }
API VALUE rb_obj_hide(VALUE o) { return o; }
API VALUE rb_obj_reveal(VALUE o, VALUE klass) { (void)klass; return o; }
API VALUE rb_obj_method(VALUE o, VALUE name) { return CORE1(rb_mKernel, o, "method", name); }
API VALUE rb_inspect(VALUE o) { return SEND0(o, "inspect"); }
API VALUE rb_any_to_s(VALUE o) { return CORE0(rb_mKernel, o, "to_s"); }
API VALUE rb_hash(VALUE o) { return SEND0(o, "hash"); }
API VALUE rb_equal(VALUE a, VALUE b) { return a == b ? Qtrue : RTEST(SEND1(a, "==", b)) ? Qtrue : Qfalse; }
API VALUE rb_eql(VALUE a, VALUE b) { return a == b ? Qtrue : SEND1(a, "eql?", b); }
API int rb_respond_to(VALUE o, ID mid) { return RTEST(ck(api->responds(o, id_in(mid), 0))); }
API VALUE rb_ivar_get(VALUE o, ID id) { const VALUE v = api->ivar_get(o, id_in(id)); return UNDEF_P(v) ? Qnil : v; }
API VALUE rb_ivar_set(VALUE o, ID id, VALUE v) { return ck(api->ivar_set(o, id_in(id), v)); }
API VALUE rb_ivar_defined(VALUE o, ID id) { return UNDEF_P(api->ivar_get(o, id_in(id))) ? Qfalse : Qtrue; }
API VALUE rb_attr_get(VALUE o, ID id) { return rb_ivar_get(o, id); }
API VALUE rb_iv_get(VALUE o, const char *name) { return rb_ivar_get(o, rb_intern(name)); }
API VALUE rb_iv_set(VALUE o, const char *name, VALUE v) { return rb_ivar_set(o, rb_intern(name), v); }
API st_index_t rb_ivar_count(VALUE o) { return (st_index_t)RARRAY_LEN(CORE0(rb_mKernel, o, "instance_variables")); }
API void
rb_ivar_foreach(VALUE o, int (*func)(ID, VALUE, st_data_t), st_data_t arg)
{
    VALUE names = CORE0(rb_mKernel, o, "instance_variables");
    for (long i = 0; i < RARRAY_LEN(names); i++) { const ID id = SYM2ID(rb_ary_entry(names, i)); if (func(id, rb_ivar_get(o, id), arg) == ST_STOP) break; }
    RB_GC_GUARD(names);
}
static int copy_ivar(ID id, VALUE v, st_data_t to) { rb_ivar_set((VALUE)to, id, v); return ST_CONTINUE; }
API void rb_copy_generic_ivar(VALUE to, VALUE from) { rb_ivar_foreach(from, copy_ivar, (st_data_t)to); }
API VALUE
rb_obj_init_copy(VALUE o, VALUE orig)
{
    if (o == orig) return o;
    rb_check_frozen(o);
    if (rb_obj_class(o) != rb_obj_class(orig)) rb_raise(rb_eTypeError, "initialize_copy should take same class object");
    return o;
}
API VALUE rb_obj_alloc(VALUE klass) { return ck(api->allocate(klass)); }
API void rb_obj_call_init_kw(VALUE o, int argc, const VALUE *argv, int kw) { kw = kw_args(&argc, argv, kw); ck(api->send(o, NAME("initialize"), argc, argv, 1, kw)); }
API void rb_obj_call_init(VALUE o, int argc, const VALUE *argv) { rb_obj_call_init_kw(o, argc, argv, RB_NO_KEYWORDS); }
API VALUE rb_class_new_instance_kw(int argc, const VALUE *argv, VALUE klass, int kw) { const VALUE o = rb_obj_alloc(klass); kw = kw_args(&argc, argv, kw); ck(api->send(o, NAME("initialize"), argc, argv, 0, kw)); return o; }
API VALUE rb_class_new_instance(int argc, const VALUE *argv, VALUE klass) { return rb_class_new_instance_kw(argc, argv, klass, 0); }
/* the block of a sized `enum_for`: `of` is [receiver, arguments, the function] */
static VALUE
enum_size(RB_BLOCK_CALL_FUNC_ARGLIST(y, of))
{
    (void)y; (void)argc; (void)argv; (void)blockarg;
    return ((rb_enumerator_size_func *)NUM2ULONG(rb_ary_entry(of, 2)))(rb_ary_entry(of, 0), rb_ary_entry(of, 1), Qnil);
}
API VALUE
rb_enumeratorize_with_size_kw(VALUE o, VALUE meth, int argc, const VALUE *argv, rb_enumerator_size_func *size, int kw)
{
    VALUE a[argc + 1];
    a[0] = meth;
    for (int i = 0; i < argc; i++) a[i + 1] = argv[i];
    int n = argc + 1;
    kw = kw_args(&n, a, kw);
    if (!size) return COREB(rb_mKernel, o, "enum_for", n, a, 0, kw);
    const VALUE of = rb_ary_new_from_args(3, o, rb_ary_new_from_values(argc, argv), ULONG2NUM((VALUE)size));
    return COREB(rb_mKernel, o, "enum_for", n, a, rb_proc_new(enum_size, of), kw);
}
API VALUE rb_enumeratorize_with_size(VALUE o, VALUE meth, int argc, const VALUE *argv, rb_enumerator_size_func *size) { return rb_enumeratorize_with_size_kw(o, meth, argc, argv, size, 0); }
API VALUE rb_enumeratorize(VALUE o, VALUE meth, int argc, const VALUE *argv) { return rb_enumeratorize_with_size_kw(o, meth, argc, argv, NULL, 0); }
API int rb_obj_method_arity(VALUE o, ID mid) { return NUM2INT(CORE0(rb_cMethod, rb_obj_method(o, rb_id2sym(mid)), "arity")); }
API int rb_method_boundp(VALUE k, ID mid, int ex) { return RTEST(CORE1(rb_cModule, k, "method_defined?", rb_id2sym(mid))) || (!ex && RTEST(CORE1(rb_cModule, k, "private_method_defined?", rb_id2sym(mid)))); }

/* ---- classes and constants ---- */
API VALUE rb_class_path(VALUE k) { const VALUE n = CORE0(rb_cModule, k, "name"); return NIL_P(n) ? CORE0(rb_cModule, k, "inspect") : n; }
API VALUE rb_class_real(VALUE k) { while (k && !NIL_P(k) && RTEST(CORE0(rb_cModule, k, "singleton_class?"))) k = CORE0(rb_cClass, k, "superclass"); return k; }
API VALUE rb_class_name(VALUE k) { return rb_class_path(rb_class_real(k)); }
API const char *rb_class2name(VALUE k) { const VALUE n = rb_class_path(k); return api->id_name(api->intern_name(RSTRING_PTR(n), RSTRING_LEN(n))); }
API const char *rb_obj_classname(VALUE o) { return rb_class2name(rb_obj_class(o)); }
API VALUE rb_class_superclass(VALUE k) { return CORE0(rb_cClass, k, "superclass"); }
API VALUE rb_class_inherited_p(VALUE k, VALUE of) { return CORE1(rb_cModule, k, "<=", of); }
API VALUE rb_const_get(VALUE k, ID id) { return CORE1(rb_cModule, k, "const_get", rb_id2sym(id)); }
API VALUE rb_const_get_at(VALUE k, ID id) { return CORE2(rb_cModule, k, "const_get", rb_id2sym(id), Qfalse); }
API VALUE rb_const_get_from(VALUE k, ID id) { return rb_const_get(k, id); }
API int rb_const_defined(VALUE k, ID id) { return RTEST(CORE1(rb_cModule, k, "const_defined?", rb_id2sym(id))); }
API int rb_const_defined_at(VALUE k, ID id) { return RTEST(CORE2(rb_cModule, k, "const_defined?", rb_id2sym(id), Qfalse)); }
API void rb_const_set(VALUE k, ID id, VALUE v) { CORE2(rb_cModule, k, "const_set", rb_id2sym(id), v); }
API VALUE rb_const_remove(VALUE k, ID id) { return CORE1(rb_cModule, k, "remove_const", rb_id2sym(id)); }
API void rb_define_const(VALUE k, const char *name, VALUE v) { rb_const_set(k, rb_intern(name), v); }
API void rb_define_global_const(const char *name, VALUE v) { rb_define_const(rb_cObject, name, v); }
API VALUE rb_cvar_get(VALUE k, ID id) { return CORE1(rb_cModule, k, "class_variable_get", rb_id2sym(id)); }
API void rb_cvar_set(VALUE k, ID id, VALUE v) { CORE2(rb_cModule, k, "class_variable_set", rb_id2sym(id), v); }
API VALUE
rb_path_to_class(VALUE path)
{
    const VALUE k = CORE1(rb_cModule, rb_cObject, "const_get", path);
    if (!RB_CLASS_VALUE_P(k)) rb_raise(rb_eTypeError, "%"PRIsVALUE" does not refer to class/module", path);
    return k;
}
API VALUE rb_path2class(const char *path) { return rb_path_to_class(rb_str_new_cstr(path)); }
API VALUE rb_define_class_under(VALUE outer, const char *name, VALUE super) { return rb_define_class_id_under(outer, rb_intern(name), super); }
API VALUE rb_define_module_under(VALUE outer, const char *name) { return rb_define_module_id_under(outer, rb_intern(name)); }
API VALUE rb_define_class(const char *name, VALUE super) { return rb_define_class_under(rb_cObject, name, super); }
API VALUE rb_define_module(const char *name) { return rb_define_module_under(rb_cObject, name); }
API VALUE rb_define_class_id_under(VALUE outer, ID id, VALUE super) { return ck(api->define_module(outer, id_in(id), super ? super : rb_cObject)); }
API VALUE rb_define_module_id_under(VALUE outer, ID id) { return ck(api->define_module(outer, id_in(id), 0)); }
API VALUE rb_class_new(VALUE super) { return OWN1(rb_cClass, "new", super); }
API VALUE rb_module_new(void) { return OWN0(rb_cModule, "new"); }
API void rb_include_module(VALUE k, VALUE m) { Check_Type(m, T_MODULE); ck(api->mix(k, m, 0)); }
API void rb_prepend_module(VALUE k, VALUE m) { ck(api->mix(k, m, 1)); }
API void rb_extend_object(VALUE o, VALUE m) { ck(api->mix(rb_singleton_class(o), m, 0)); }
static void
def_method(VALUE k, ID id, void *f, int arity, int vis)
{
    const int none = f == (void *)rb_f_notimplement;
    ck(api->def_method(k, id_in(id), f, none ? -1 : arity, vis | none << 2));
}
API void rb_define_method_id(VALUE k, ID id, void *f, int arity) { def_method(k, id, f, arity, 0); }
API void rb_define_method(VALUE k, const char *name, void *f, int arity) { rb_define_method_id(k, rb_intern(name), f, arity); }
API void rb_define_private_method(VALUE k, const char *name, void *f, int arity) { def_method(k, rb_intern(name), f, arity, 1); }
API void rb_define_protected_method(VALUE k, const char *name, void *f, int arity) { def_method(k, rb_intern(name), f, arity, 2); }
API void rb_define_singleton_method(VALUE o, const char *name, void *f, int arity) { rb_define_method(rb_singleton_class(o), name, f, arity); }
API void rb_define_module_function(VALUE m, const char *name, void *f, int arity) { rb_define_private_method(m, name, f, arity); rb_define_singleton_method(m, name, f, arity); }
API void rb_define_global_function(const char *name, void *f, int arity) { rb_define_module_function(rb_mKernel, name, f, arity); }
API void rb_undef_method(VALUE k, const char *name) { ck(api->undef_method(k, id_in(rb_intern(name)))); }
API void rb_undef(VALUE k, ID id) { CORE1(rb_cModule, k, "undef_method", rb_id2sym(id)); }
API void rb_alias(VALUE k, ID to, ID from) { CORE2(rb_cModule, k, "alias_method", rb_id2sym(to), rb_id2sym(from)); }
API void rb_define_alias(VALUE k, const char *to, const char *from) { rb_alias(k, rb_intern(to), rb_intern(from)); }
API void rb_attr(VALUE k, ID id, int read, int write, int ex) 
{
    /* (not `ex`: public, whatever the scope of the Ruby code that called has) */
    const VALUE name = rb_id2sym(id), set = rb_to_symbol(rb_sprintf("%"PRIsVALUE"=", name));
    if (read) { CORE1(rb_cModule, k, "attr_reader", name); if (!ex) CORE1(rb_cModule, k, "public", name); }
    if (write) { CORE1(rb_cModule, k, "attr_writer", name); if (!ex) CORE1(rb_cModule, k, "public", set); }
}
API void rb_define_attr(VALUE k, const char *name, int read, int write) { rb_attr(k, rb_intern(name), read, write, 0); }
API void rb_define_alloc_func(VALUE k, rb_alloc_func_t f) { ck(api->def_alloc(k, f)); }
API void rb_undef_alloc_func(VALUE k) { ck(api->def_alloc(k, NULL)); }

/* ---- T_DATA ---- */
static void
data_class(VALUE k)
{
    if (k && api->data_class(k)) rb_warn("undefining the allocator of T_DATA class %"PRIsVALUE, k);
}
API VALUE rb_data_typed_object_wrap(VALUE k, void *p, const rb_data_type_t *t) { data_class(k); return ck(api->data_new(k, t, p, t->function.dmark, t->function.dfree)); }
/* (the struct goes with an object, or with nothing: `data_new` may raise only for a wrong class) */
API VALUE rb_data_typed_object_zalloc(VALUE k, size_t size, const rb_data_type_t *t) { return rb_data_typed_object_wrap(k, ruby_xcalloc(1, size), t); }
API VALUE rb_data_object_wrap(VALUE k, void *p, RUBY_DATA_FUNC dmark, RUBY_DATA_FUNC dfree) { data_class(k); return ck(api->data_new(k, NULL, p, dmark, dfree)); }
API VALUE rb_data_object_zalloc(VALUE k, size_t size, RUBY_DATA_FUNC dmark, RUBY_DATA_FUNC dfree) { return rb_data_object_wrap(k, ruby_xcalloc(1, size), dmark, dfree); }
API int rb_data_p(VALUE o) { return api->data(o) != NULL; }
API const rb_data_type_t *rb_typeddata_type(VALUE o) { const struct gcx_data *const d = api->data(o); return d ? d->type : NULL; }
API void **rb_data_ptr_ref(VALUE o) { struct gcx_data *const d = api->data(o); if (!d) rb_unexpected_type(o, T_DATA); return &d->data; }
API void *rb_data_get_ptr(VALUE o) { return *rb_data_ptr_ref(o); }
API void rb_data_set_ptr(VALUE o, void *p) { *rb_data_ptr_ref(o) = p; }
API int rb_typeddata_inherited_p(const rb_data_type_t *t, const rb_data_type_t *of) { while (t && t != of) t = t->parent; return t != NULL; }
API int rb_typeddata_is_kind_of(VALUE o, const rb_data_type_t *t) { const struct gcx_data *const d = api->data(o); return d && rb_typeddata_inherited_p(d->type, t); }
API int rb_typeddata_is_instance_of(VALUE o, const rb_data_type_t *t) { const struct gcx_data *const d = api->data(o); return d && d->type == t; }
API void *
rb_check_typeddata(VALUE o, const rb_data_type_t *t)
{
    const struct gcx_data *const d = api->data(o);
    if (!d || !rb_typeddata_inherited_p(d->type, t))
        rb_raise(rb_eTypeError, "wrong argument type %s (expected %s)", d && d->type ? d->type->wrap_struct_name : type_name(o), t->wrap_struct_name);
    return d->data;
}
#define FL_USER_MASK (((VALUE)0xfffff) << RUBY_FL_USHIFT)
API VALUE
rb_garuby_fl_test(VALUE o, VALUE flags)
{
    if (RB_SPECIAL_CONST_P(o)) return 0;
    const struct gcx_data *const d = api->data(o);
    const VALUE v = d ? d->flags : rb_ivar_get(o, NAME("__fl_user"));
    return ((d ? v : NIL_P(v) ? 0 : (VALUE)FIX2LONG(v)) & flags & FL_USER_MASK) | (api->frozen(o) ? flags & RUBY_FL_FREEZE : 0);
}
static void
fl_put(VALUE o, VALUE flags)
{
    struct gcx_data *const d = api->data(o);
    if (d) d->flags = flags; else rb_ivar_set(o, NAME("__fl_user"), LONG2FIX((long)flags));
}
API void
rb_garuby_fl_set(VALUE o, VALUE flags)
{
    if (flags & FL_USER_MASK) fl_put(o, rb_garuby_fl_test(o, FL_USER_MASK) | (flags & FL_USER_MASK));
    if (flags & RUBY_FL_FREEZE) rb_obj_freeze(o);
}
API void rb_garuby_fl_unset(VALUE o, VALUE flags) { if (flags & FL_USER_MASK) fl_put(o, rb_garuby_fl_test(o, FL_USER_MASK) & ~flags); }

/* ---- C functions as blocks ---- */
/* A T_DATA with the function, and a Ruby block that calls it (src/cext/cext.rb: GarubyCext). */
struct cblock { rb_block_call_func_t func; VALUE data2, tag, self; };   /* tag: what rb_iter_break in it throws to, or 0; self: of its maker */
static void cblock_mark(void *p) { rb_gc_mark(((struct cblock *)p)->data2); rb_gc_mark(((struct cblock *)p)->tag); rb_gc_mark(((struct cblock *)p)->self); }
static const rb_data_type_t cblock_type = { "garuby/cblock", { cblock_mark, RUBY_DEFAULT_FREE, NULL, NULL, { NULL } }, NULL, NULL, 0 };
static VALUE
cblock_call(VALUE mod, VALUE self, VALUE cb, VALUE args, VALUE kw, VALUE blk)
{
    const struct cblock *const b = rb_check_typeddata(cb, &cblock_type);
    const int kws = api->hash_len(kw) > 0;
    if (kws) rb_ary_push(args, kw);
    api->set_keywords(kws);                 /* as the function's own call */
    if (self == mod) api->block_frame(b->self, 0); else api->block_frame(self, 1);
    if (b->tag) api->break_tag(b->tag);
    const int argc = (int)RARRAY_LEN(args);
    const VALUE *const argv = RARRAY_CONST_PTR(args);
    return b->func(argc > 0 ? argv[0] : Qnil, b->data2, argc, argv, blk);
}
static VALUE
cblock_new(rb_block_call_func_t func, VALUE data2, VALUE tag)
{
    const VALUE m = rb_path2class("GarubyCext");
    if (!rb_respond_to(m, rb_intern("call"))) rb_define_singleton_method(m, "call", (void *)cblock_call, 5);
    struct cblock *b;
    const VALUE cb = TypedData_Make_Struct(rb_cObject, struct cblock, &cblock_type, b);
    b->func = func;
    b->data2 = data2;
    b->tag = tag;
    b->self = rb_current_receiver();
    /* its own rb_yield reaches the block of the method that makes it */
    const VALUE own = rb_block_given_p() ? rb_block_proc() : Qnil;
    return SEND2(m, "make", cb, own);
}
static VALUE with_catch(int argc, const VALUE *tag, VALUE blk) { return COREB(rb_mKernel, rb_mKernel, "catch", argc, tag, blk, 0); }
API VALUE rb_proc_new(rb_block_call_func_t func, VALUE val) { return cblock_new(func, val, 0); }
API VALUE rb_catch_obj(VALUE tag, rb_block_call_func_t func, VALUE data) { return with_catch(1, &tag, cblock_new(func, data, 0)); }
API VALUE rb_catch(const char *tag, rb_block_call_func_t func, VALUE data) { return rb_catch_obj(rb_id2sym(rb_intern(tag)), func, data); }
struct iter { VALUE obj; ID mid; int argc; const VALUE *argv; rb_block_call_func_t func; VALUE data2; int kw; };
static VALUE
iterate(RB_BLOCK_CALL_FUNC_ARGLIST(tag, p))
{
    (void)argc; (void)argv; (void)blockarg;
    const struct iter *const it = (const struct iter *)p;
    int n = it->argc;
    const int kw = kw_args(&n, it->argv, it->kw);
    return ck(api->send(it->obj, id_in(it->mid), n, it->argv, cblock_new(it->func, it->data2, tag), kw));
}
API VALUE
rb_block_call_kw(VALUE obj, ID mid, int argc, const VALUE *argv, rb_block_call_func_t func, VALUE data2, int kw)
{
    if (!func) { kw = kw_args(&argc, argv, kw); return ck(api->send(obj, id_in(mid), argc, argv, 1, kw)); }
    const struct iter it = { obj, mid, argc, argv, func, data2, kw };
    /* rb_iter_break throws to the tag of this catch */
    return with_catch(0, NULL, cblock_new(iterate, (VALUE)&it, 0));
}
API VALUE rb_block_call(VALUE obj, ID mid, int argc, const VALUE *argv, rb_block_call_func_t func, VALUE data2) { return rb_block_call_kw(obj, mid, argc, argv, func, data2, 0); }
API VALUE rb_yield_block(RB_BLOCK_CALL_FUNC_ARGLIST(y, data)) { (void)y; (void)data; const int kw = kw_args(&argc, argv, rb_keyword_given_p()); return ck(api->yield_values(argc, argv, blockarg, kw)); }

/* func(obj, arg, recur): recur when it is already running for obj (and paired) in this fiber */
static VALUE rec_body(VALUE p) { const struct recursion *const r = (const struct recursion *)p; return r->func(r->obj, r->arg, 0); }
static VALUE rec_end(VALUE p) { recursions = ((const struct recursion *)p)->prev; return Qnil; }
API VALUE
rb_exec_recursive_paired(VALUE (*func)(VALUE, VALUE, int), VALUE obj, VALUE paired, VALUE arg)
{
    for (const struct recursion *r = recursions; r; r = r->prev)
        if (r->func == func && r->obj == obj && r->paired == paired) return func(obj, arg, 1);
    struct recursion r = { recursions, func, obj, paired, arg };
    recursions = &r;
    return rb_ensure(rec_body, (VALUE)&r, rec_end, (VALUE)&r);
}
API VALUE rb_exec_recursive(VALUE (*func)(VALUE, VALUE, int), VALUE obj, VALUE arg) { return rb_exec_recursive_paired(func, obj, Qundef, arg); }

/* ---- rb_scan_args ---- */
static int
scan_args(int kw_mode, int argc, const VALUE *argv, const char *fmt, va_list ap)
{
    const char *p = fmt;
    int lead = 0, opt = 0, trail = 0, rest = 0, kw = 0, blk = 0;
    if (ISDIGIT(*p)) { lead = *p++ - '0'; if (ISDIGIT(*p)) opt = *p++ - '0'; }
    if (*p == '*') { rest = 1; p++; }
    if (ISDIGIT(*p)) trail = *p++ - '0';
    if (*p == ':') { kw = 1; p++; }
    if (*p == '&') { blk = 1; p++; }
    if (*p) rb_bug("bad scan arg format: %s", fmt);
    VALUE hash = Qnil;
    if (kw && argc > 0) {
        const VALUE last = argv[argc - 1];
        const int given = kw_mode == RB_SCAN_ARGS_KEYWORDS || (kw_mode == RB_SCAN_ARGS_LAST_HASH_KEYWORDS ? RB_TYPE_P(last, T_HASH) : rb_keyword_given_p());
        if (given) { hash = rb_hash_dup(last); argc--; }
    }
    const int req = lead + trail;
    if (argc < req || (!rest && argc > req + opt)) rb_error_arity(argc, req, rest ? UNLIMITED_ARGUMENTS : req + opt);
    int i = 0;
#define PUT(v) do { VALUE *const to_ = va_arg(ap, VALUE *); const VALUE v_ = (v); if (to_) *to_ = v_; } while (0)
    for (int k = 0; k < lead; k++) { PUT(argv[i]); i++; }
    for (int k = 0; k < opt; k++) { const int have = i < argc - trail; PUT(have ? argv[i] : Qnil); i += have; }
    if (rest) { const int n = argc - trail - i; PUT(rb_ary_new_from_values(n, argv + i)); i += n; }
    for (int k = 0; k < trail; k++) { PUT(argv[i]); i++; }
    if (kw) PUT(hash);
    if (blk) PUT(rb_block_given_p() ? rb_block_proc() : Qnil);
#undef PUT
    return argc;
}
API int rb_scan_args(int argc, const VALUE *argv, const char *fmt, ...) { va_list ap; va_start(ap, fmt); const int n = scan_args(0, argc, argv, fmt, ap); va_end(ap); return n; }
API int rb_scan_args_kw(int mode, int argc, const VALUE *argv, const char *fmt, ...) { va_list ap; va_start(ap, fmt); const int n = scan_args(mode, argc, argv, fmt, ap); va_end(ap); return n; }
NORETURN(static void keyword_error(const char *what, VALUE keys));
static void
keyword_error(const char *what, VALUE keys)
{
    const VALUE list = rb_ary_new();
    for (long i = 0; i < RARRAY_LEN(keys); i++) rb_ary_push(list, rb_inspect(rb_ary_entry(keys, i)));
    rb_raise(rb_eArgError, "%s keyword%s: %"PRIsVALUE, what, RARRAY_LEN(keys) > 1 ? "s" : "", rb_ary_join(list, rb_str_new_cstr(", ")));
}
API int
rb_get_kwargs(VALUE hash, const ID *table, int required, int optional, VALUE *values)
{
    const int rest = optional < 0;
    if (rest) optional = -1 - optional;
    VALUE missing = Qnil;
    int found = 0;
    for (int i = 0; i < required + optional; i++) {
        const VALUE key = rb_id2sym(table[i]);
        if (NIL_P(hash) || !RTEST(rb_hash_has_key(hash, key))) {
            if (values) values[i] = Qundef;
            if (i < required) { if (NIL_P(missing)) missing = rb_ary_new(); rb_ary_push(missing, key); }
            continue;
        }
        found++;
        if (values) values[i] = rb_hash_delete(hash, key);
    }
    if (!NIL_P(missing)) keyword_error("missing", missing);
    if (!rest && !NIL_P(hash) && RHASH_SIZE(hash) > (values ? 0 : (size_t)found)) {
        const VALUE left = values ? hash : rb_hash_dup(hash);
        if (!values) for (int i = 0; i < required + optional; i++) rb_hash_delete(left, rb_id2sym(table[i]));
        keyword_error("unknown", rb_hash_keys(left));
    }
    return found;
}
API VALUE
rb_extract_keywords(VALUE *opthash)
{
    const VALUE h = *opthash;
    if (NIL_P(h) || RHASH_SIZE(h) == 0) return Qfalse;
    *opthash = 0;
    return h;
}
API int
rb_opts_exception_p(VALUE opts, int def)
{
    const ID id = rb_intern("exception");
    VALUE v;
    if (NIL_P(opts)) return def;
    rb_get_kwargs(rb_hash_dup(opts), &id, 0, 1, &v);
    if (UNDEF_P(v)) return def;
    if (v != Qtrue && v != Qfalse) rb_raise(rb_eArgError, "expected true or false as exception: %+"PRIsVALUE, v);
    return v == Qtrue;
}

/* ---- globals, eval, require ---- */
API VALUE rb_gv_get(const char *name) { char b[256]; const int n = snprintf(b, sizeof b, "%s%s", *name == '$' ? "" : "$", name); return ck(api->gvar_get(api->intern_name(b, n))); }
API VALUE rb_gv_set(const char *name, VALUE v) { char b[256]; const int n = snprintf(b, sizeof b, "%s%s", *name == '$' ? "" : "$", name); ck(api->gvar_set(api->intern_name(b, n), v)); return v; }
API VALUE rb_ruby_verbose_get(void) { return rb_gv_get("$VERBOSE"); }
API VALUE rb_ruby_debug_get(void) { return rb_gv_get("$DEBUG"); }
API VALUE rb_eval_string(const char *s) { const VALUE b = rb_const_get(rb_cObject, rb_intern("TOPLEVEL_BINDING")); return CORE1(rb_obj_class(b), b, "eval", rb_utf8_str_new_cstr(s)); }
static VALUE eval_string(VALUE s) { return rb_eval_string((const char *)s); }
API VALUE rb_eval_string_protect(const char *s, int *state) { return rb_protect(eval_string, (VALUE)s, state); }
API VALUE rb_require(const char *f) { return ck(api->require(f, (long)strlen(f))); }
API VALUE rb_f_require(VALUE self, VALUE f) { (void)self; const char *const p = StringValueCStr(f); return rb_require(p); }
API void rb_provide(const char *f) { rb_ary_push(rb_gv_get("$LOADED_FEATURES"), rb_utf8_str_new_cstr(f)); }
API void *rb_ext_resolve_symbol(const char *f, const char *s) { return api->resolve(f, (long)strlen(f), s, (long)strlen(s)); }
API void rb_ext_ractor_safe(bool flag) { (void)flag; }
API void ruby_vm_at_exit(void (*f)(ruby_vm_t *)) { (void)f; }

/* ---- Range, Struct, Time, Regexp, IO, Thread, Marshal: through their methods ---- */
API VALUE rb_range_new(VALUE b, VALUE e, int excl) { return OWN3(rb_cRange, "new", b, e, excl ? Qtrue : Qfalse); }
API int
rb_range_values(VALUE r, VALUE *b, VALUE *e, int *excl)
{
    if (RTEST(rb_obj_is_kind_of(r, rb_cRange))) {      /* (whatever a subclass has for them) */
        *b = CORE0(rb_cRange, r, "begin");
        *e = CORE0(rb_cRange, r, "end");
        *excl = RTEST(CORE0(rb_cRange, r, "exclude_end?"));
        return (int)Qtrue;
    }
    if (!(RESPONDS(r, "begin") && RESPONDS(r, "end") && RESPONDS(r, "exclude_end?"))) return 0;
    *b = SEND0(r, "begin");
    *e = SEND0(r, "end");
    *excl = RTEST(SEND0(r, "exclude_end?"));
    return (int)Qtrue;
}
API VALUE
rb_range_beg_len(VALUE range, long *begp, long *lenp, long len, int err)
{
    VALUE b, e;
    int excl;
    if (!rb_range_values(range, &b, &e, &excl)) return Qfalse;
    long beg = NIL_P(b) ? 0 : NUM2LONG(b), end = NIL_P(e) ? -1 : NUM2LONG(e);
    if (NIL_P(e)) excl = 0;
    if (beg < 0 && (beg += len) < 0) goto out;
    if (end < 0) end += len;
    if (!excl) end++;
    if (err == 0 || err == 2) {
        if (beg > len) goto out;
        if (end > len) end = len;
    }
    *begp = beg;
    *lenp = end > beg ? end - beg : 0;
    return Qtrue;
  out:
    if (err) rb_raise(rb_eRangeError, "%+"PRIsVALUE" out of range", range);
    return Qnil;
}
static VALUE
struct_define(VALUE name, va_list ap)
{
    VALUE a[64];
    int n = 0;
    if (!NIL_P(name)) a[n++] = name;
    for (const char *m; n < 64 && (m = va_arg(ap, const char *)) != NULL; ) a[n++] = rb_id2sym(rb_intern(m));
    return OWNV(rb_cStruct, "new", n, a);
}
API VALUE rb_struct_define(const char *name, ...) { va_list ap; va_start(ap, name); const VALUE k = struct_define(name ? rb_str_new_cstr(name) : Qnil, ap); va_end(ap); return k; }
API VALUE rb_struct_define_under(VALUE outer, const char *name, ...) { va_list ap; va_start(ap, name); const VALUE k = struct_define(Qnil, ap); va_end(ap); rb_define_const(outer, name, k); return k; }
API VALUE rb_struct_s_members(VALUE k) { return OWN0(k, "members"); }
API VALUE rb_struct_members(VALUE s) { return CORE0(rb_cStruct, s, "members"); }
API VALUE rb_struct_new(VALUE k, ...) { const long n = RARRAY_LEN(rb_struct_s_members(k)); VARARGS(a, n, k) return rb_class_new_instance((int)n, a, k); }
/* (a Range is a T_STRUCT of begin, end, exclude_end?) */
API VALUE
rb_struct_aref(VALUE s, VALUE i)
{
    if (FIXNUM_P(i) && RTEST(rb_obj_is_kind_of(s, rb_cRange))) return FIX2LONG(i) == 0 ? CORE0(rb_cRange, s, "begin") : FIX2LONG(i) == 1 ? CORE0(rb_cRange, s, "end") : CORE0(rb_cRange, s, "exclude_end?");
    return CORE1(rb_cStruct, s, "[]", i);
}
API VALUE rb_struct_aset(VALUE s, VALUE i, VALUE v) { return CORE2(rb_cStruct, s, "[]=", i, v); }
API VALUE rb_struct_getmember(VALUE s, ID id) { return rb_struct_aref(s, rb_id2sym(id)); }
API VALUE rb_struct_size(VALUE s) { return RTEST(rb_obj_is_kind_of(s, rb_cRange)) ? INT2FIX(3) : CORE0(rb_cStruct, s, "size"); }
API VALUE rb_time_nano_new(time_t sec, long nsec) { return OWN3(rb_cTime, "at", LONG2NUM(sec), LONG2NUM(nsec), SYMBOL("nsec")); }
API VALUE rb_time_new(time_t sec, long usec) { return OWN3(rb_cTime, "at", LONG2NUM(sec), LONG2NUM(usec), SYMBOL("usec")); }
API VALUE
rb_time_timespec_new(const struct timespec *ts, int offset)
{
    const VALUE t = rb_time_nano_new(ts->tv_sec, ts->tv_nsec);
    if (offset == INT_MAX) return t;
    if (offset == INT_MAX - 1) return CORE0(rb_cTime, t, "utc");
    if (offset <= -86400 || offset >= 86400) rb_raise(rb_eArgError, "utc_offset out of range");
    return CORE1(rb_cTime, t, "getlocal", INT2FIX(offset));
}
API VALUE rb_time_num_new(VALUE v, VALUE off) { const VALUE t = OWN1(rb_cTime, "at", v); return NIL_P(off) ? t : CORE1(rb_cTime, t, "getlocal", off); }
API VALUE rb_time_utc_offset(VALUE t) { return CORE0(rb_cTime, t, "utc_offset"); }
API struct timespec
rb_time_timespec(VALUE t)
{
    struct timespec ts = { 0, 0 };
    if (FIXNUM_P(t)) { ts.tv_sec = FIX2LONG(t); return ts; }
    if (RTEST(rb_obj_is_kind_of(t, rb_cTime))) { ts.tv_sec = NUM2TIMET(CORE0(rb_cTime, t, "to_i")); ts.tv_nsec = NUM2LONG(CORE0(rb_cTime, t, "nsec")); return ts; }
    if (!RTEST(rb_obj_is_kind_of(t, rb_cNumeric))) rb_raise(rb_eTypeError, "can't convert %s into exact number", rb_obj_classname(t));
    const double d = NUM2DBL(t), f = floor(d);
    ts.tv_sec = (time_t)f;
    ts.tv_nsec = (long)((d - f) * 1e9);
    return ts;
}
API struct timeval rb_time_timeval(VALUE t) { const struct timespec ts = rb_time_timespec(t); return (struct timeval){ ts.tv_sec, ts.tv_nsec / 1000 }; }
API struct timeval
rb_time_interval(VALUE v)
{
    if (RTEST(rb_obj_is_kind_of(v, rb_cTime))) rb_raise(rb_eTypeError, "can't convert Time into time interval");
    if (RB_INTEGER_TYPE_P(v) ? RTEST(CORE1(rb_cInteger, v, "<", INT2FIX(0))) : RB_FLOAT_TYPE_P(v) ? RFLOAT_VALUE(v) < 0 : RTEST(SEND0(v, "negative?"))) rb_raise(rb_eArgError, "time interval must not be negative");
    return rb_time_timeval(v);
}
API VALUE rb_reg_new_str(VALUE s, int options) { return OWN2(rb_cRegexp, "new", s, INT2FIX(options)); }
API VALUE rb_reg_new(const char *p, long n, int options) { return rb_reg_new_str(rb_str_new(p, n), options); }
API VALUE rb_reg_regcomp(VALUE s) { return rb_reg_new_str(s, 0); }
API VALUE rb_reg_match(VALUE re, VALUE s) { return CORE1(rb_cRegexp, re, "=~", s); }
API VALUE rb_reg_nth_match(int n, VALUE m) { return NIL_P(m) ? Qnil : CORE1(rb_cMatch, m, "[]", INT2FIX(n)); }
API VALUE rb_reg_last_match(VALUE m) { return rb_reg_nth_match(0, m); }
API VALUE rb_backref_get(void) { return api->backref(); }
API void rb_backref_set(VALUE m) { api->set_backref(m); }
API void rb_match_busy(VALUE m) { (void)m; }
API VALUE rb_marshal_load(VALUE port) { return OWN1(rb_path2class("Marshal"), "load", port); }
API VALUE rb_marshal_dump(VALUE o, VALUE port) { return NIL_P(port) ? OWN1(rb_path2class("Marshal"), "dump", o) : OWN2(rb_path2class("Marshal"), "dump", o, port); }
API VALUE rb_io_write(VALUE io, VALUE s) { return SEND1(io, "write", s); }
API VALUE rb_io_addstr(VALUE io, VALUE s) { rb_io_write(io, s); return io; }
/* (an IO's own, whatever a subclass has: its `close` may be what called.  Of no IO, what CRuby would crash with, the method) */
#define IO0(io, name) (RB_TYPE_P(io, T_FILE) ? CORE0(rb_cIO, io, name) : SEND0(io, name))
API VALUE rb_io_flush(VALUE io) { return IO0(io, "flush"); }
API VALUE rb_io_close(VALUE io) { return IO0(io, "close"); }
API VALUE rb_io_closed_p(VALUE io) { return IO0(io, "closed?"); }
API VALUE rb_io_printf(int argc, const VALUE *argv, VALUE io) { rb_io_write(io, rb_f_sprintf(argc, argv)); return Qnil; }
API VALUE
rb_io_puts(int argc, const VALUE *argv, VALUE io)
{
    if (argc == 0) rb_io_write(io, rb_str_new_cstr("\n"));
    for (int i = 0; i < argc; i++) {
        const VALUE ary = RB_TYPE_P(argv[i], T_STRING) ? Qnil : rb_check_array_type(argv[i]);
        if (!NIL_P(ary)) { if (RARRAY_LEN(ary) > 0) rb_io_puts(RARRAY_LENINT(ary), RARRAY_CONST_PTR(ary), io); continue; }
        const VALUE s = rb_obj_as_string(argv[i]);
        const long n = RSTRING_LEN(s);
        const int nl = n > 0 && RSTRING_PTR(s)[n - 1] == '\n';
        rb_io_write(io, s);
        if (!nl) rb_io_write(io, rb_str_new_cstr("\n"));
    }
    return Qnil;
}
API VALUE
rb_io_print(int argc, const VALUE *argv, VALUE io)
{
    const VALUE sep = rb_gv_get("$,"), end = rb_gv_get("$\\");
    VALUE last;
    if (argc == 0) { last = rb_gv_get("$_"); argc = 1; argv = &last; }
    for (int i = 0; i < argc; i++) { if (i > 0 && !NIL_P(sep)) rb_io_write(io, sep); rb_io_write(io, argv[i]); }
    if (!NIL_P(end)) rb_io_write(io, end);
    return Qnil;
}
API VALUE
rb_get_path(VALUE v)
{
    const VALUE p = RB_TYPE_P(v, T_STRING) ? v : rb_check_funcall(v, rb_intern("to_path"), 0, NULL);
    VALUE s = UNDEF_P(p) ? v : p;
    StringValue(s);
    rb_encoding *const e = rb_enc_get(s);
    if (!rb_enc_asciicompat(e)) rb_raise(rb_eEncCompatError, "path name must be ASCII-compatible (%s): %"PRIsVALUE, rb_enc_name(e), rb_str_inspect(s));
    if (memchr(RSTRING_PTR(s), 0, (size_t)RSTRING_LEN(s))) rb_raise(rb_eArgError, "path name contains null byte");
    return rb_str_new_frozen(s);
}
API int rb_cloexec_open(const char *path, int flags, mode_t mode) { return open(path, flags | O_CLOEXEC, mode); }
API VALUE rb_file_open_str(VALUE path, const char *mode) { return OWN2(rb_cFile, "new", rb_get_path(path), rb_str_new_cstr(mode)); }
API void rb_update_max_fd(int fd) { (void)fd; }
API int rb_thread_wait_fd(int fd) { return rb_wait_for_single_fd(fd, RB_WAITFD_IN, NULL); }
API int rb_thread_fd_writable(int fd) { return rb_wait_for_single_fd(fd, RB_WAITFD_OUT, NULL); }
/* (one thread runs Ruby: the function is just called; docs/cext.md 7) */
API void *rb_thread_call_without_gvl(void *(*f)(void *), void *p, rb_unblock_function_t *ubf, void *q) { (void)ubf; (void)q; void *const r = f(p); const int e = errno; rb_thread_check_ints(); errno = e; return r; }
API void *rb_thread_call_without_gvl2(void *(*f)(void *), void *p, rb_unblock_function_t *ubf, void *q) { (void)ubf; (void)q; return f(p); }
API void *rb_nogvl(void *(*f)(void *), void *p, rb_unblock_function_t *ubf, void *q, int flags) {
    (void)ubf; (void)q;
    void *const r = f(p);
    const int e = errno;
    if (!(flags & RB_NOGVL_INTR_FAIL)) rb_thread_check_ints();
    errno = e;
    return r;
}
API void *rb_thread_call_with_gvl(void *(*f)(void *), void *p) { return f(p); }
API int ruby_thread_has_gvl_p(void) { return 1; }
API void rb_thread_check_ints(void) { ck(api->check_ints()); }
API VALUE rb_thread_current(void) { return OWN0(rb_cThread, "current"); }
API void rb_thread_wait_for(struct timeval t) { OWN1(rb_mKernel, "sleep", rb_float_new((double)t.tv_sec + (double)t.tv_usec / 1e6)); }
struct thread_start { VALUE (*f)(void *); void *arg; };
static VALUE
thread_run(RB_BLOCK_CALL_FUNC_ARGLIST(yielded, data))
{
    struct thread_start *const p = (struct thread_start *)(data & ~(VALUE)1), s = *p;
    (void)yielded; (void)argc; (void)argv; (void)blockarg;
    ruby_xfree(p);
    return s.f(s.arg);
}
/* (the block's data is a VALUE: the address with the mark of a Fixnum) */
API VALUE
rb_thread_create(VALUE (*f)(void *), void *arg)
{
    struct thread_start *const p = ruby_xmalloc(sizeof *p);
    *p = (struct thread_start){ f, arg };
    return rb_block_call(rb_cThread, rb_intern("new"), 0, NULL, thread_run, (VALUE)p | 1);
}
API void rb_thread_schedule(void) { OWN0(rb_cThread, "pass"); }
API VALUE rb_thread_local_aref(VALUE th, ID id) { return CORE1(rb_cThread, th, "[]", rb_id2sym(id)); }
API VALUE rb_thread_local_aset(VALUE th, ID id, VALUE v) { return CORE2(rb_cThread, th, "[]=", rb_id2sym(id), v); }

static VALUE mutex_class(void) { static VALUE c; return c ? c : (c = rb_path2class("Thread::Mutex")); }
API VALUE rb_mutex_new(void) { return OWN0(mutex_class(), "new"); }
API VALUE rb_mutex_lock(VALUE m) { return CORE0(mutex_class(), m, "lock"); }
API VALUE rb_mutex_unlock(VALUE m) { return CORE0(mutex_class(), m, "unlock"); }
API VALUE rb_mutex_trylock(VALUE m) { return CORE0(mutex_class(), m, "try_lock"); }
API VALUE rb_mutex_locked_p(VALUE m) { return CORE0(mutex_class(), m, "locked?"); }
API VALUE rb_mutex_sleep(VALUE m, VALUE timeout) { return CORE1(mutex_class(), m, "sleep", timeout); }
API VALUE rb_mutex_synchronize(VALUE m, VALUE (*f)(VALUE), VALUE arg) { rb_mutex_lock(m); return rb_ensure(f, arg, rb_mutex_unlock, m); }

/* one ractor: a key is its slot */
struct rb_ractor_local_key_struct { void *ptr; VALUE val; };
API rb_ractor_local_key_t rb_ractor_local_storage_ptr_newkey(const struct rb_ractor_local_storage_type *t) { (void)t; rb_ractor_local_key_t const k = ruby_xcalloc(1, sizeof *k); k->val = Qnil; return k; }
API void *rb_ractor_local_storage_ptr(rb_ractor_local_key_t k) { return k->ptr; }
API void rb_ractor_local_storage_ptr_set(rb_ractor_local_key_t k, void *p) { k->ptr = p; }
API rb_ractor_local_key_t rb_ractor_local_storage_value_newkey(void) { rb_ractor_local_key_t const k = rb_ractor_local_storage_ptr_newkey(NULL); rb_gc_register_address(&k->val); return k; }
API VALUE rb_ractor_local_storage_value(rb_ractor_local_key_t k) { return k->val; }
API bool rb_ractor_local_storage_value_lookup(rb_ractor_local_key_t k, VALUE *v) { if (NIL_P(k->val)) return false; *v = k->val; return true; }
API void rb_ractor_local_storage_value_set(rb_ractor_local_key_t k, VALUE v) { k->val = v; }

/* An IO by its descriptor: the parts of rb_io_t that extensions which hand a socket to a C library look at. */
API int
rb_io_descriptor(VALUE io)
{
    const long fd = api->io(io, 0);
    if (fd >= 0) return (int)fd;
    if (RB_TYPE_P(io, T_FILE)) rb_io_check_closed(rb_io_get_fptr(io));      /* (raises) */
    const VALUE n = rb_check_funcall(io, rb_intern("fileno"), 0, NULL);
    if (UNDEF_P(n)) rb_raise(rb_eTypeError, "expected IO or #fileno, %"PRIsVALUE" given", rb_obj_class(io));
    return NUM2INT(n);
}
static struct io_copy *
io_copy(VALUE io)
{
    struct io_copy *c = ios;
    while (c && c->f.self != io) c = c->prev;
    if (c) { io_out(); io_look(c, false); return c; }
    c = api->buffer_new(sizeof *c);     /* (as long as the call; it names `io` and the Strings) */
    c->f.self = io;
    c->f.pathv = c->pathv = rust->io_string(io, 0);
    io_look(c, false);
    c->prev = ios;
    return ios = c;
}
API rb_io_t *
rb_io_get_fptr(VALUE io)
{
    const long state = rust->io(io, 5);
    if (state > 0) return &io_copy(io)->f;
    if (state == 0) return NULL;
    /* (no IO, but what has a descriptor: nothing C writes in it is anybody's) */
    const int fd = rb_io_descriptor(io);
    rb_io_t *const f = api->buffer_new(sizeof *f);
    f->self = io;
    f->fd = fd;
    f->mode = FMODE_READWRITE;
    f->pathv = Qnil;
    return f;
}
API rb_io_t *
rb_io_make_open_file(VALUE io)
{
    const long state = api->io(io, 5);
    if (state < 0) rb_raise(rb_eTypeError, "wrong argument type %s (expected File)", rb_obj_classname(io));
    if (state > 0) rb_io_close(io);
    io_out();
    api->io_set(io, 3, 0);
    struct io_copy *const c = io_copy(io);
    c->f.pathv = c->pathv = Qnil;
    return &c->f;
}
API VALUE rb_io_taint_check(VALUE io) { rb_check_frozen(io); return io; }
API void rb_io_check_initialized(rb_io_t *f) { if (!f) rb_raise(rb_eIOError, "uninitialized stream"); }
API void rb_io_check_closed(rb_io_t *f) { rb_io_check_initialized(f); if (f->fd < 0) { rb_thread_check_ints(); rb_raise(rb_eIOError, "closed stream"); } }
API void rb_io_synchronized(rb_io_t *f) { rb_io_check_initialized(f); f->mode |= FMODE_SYNC; }
API VALUE rb_io_ascii8bit_binmode(VALUE io) { return CORE0(rb_cIO, io, "binmode"); }
API int rb_io_mode(VALUE io) { rb_io_t *f; GetOpenFile(io, f); return f->mode; }
API void rb_io_check_readable(rb_io_t *f) { rb_io_check_closed(f); if (!(f->mode & FMODE_READABLE)) rb_raise(rb_eIOError, "not opened for reading"); }
API void rb_io_check_writable(rb_io_t *f) { rb_io_check_closed(f); if (!(f->mode & FMODE_WRITABLE)) rb_raise(rb_eIOError, "not opened for writing"); }
API void rb_io_set_nonblock(rb_io_t *f) { const int fl = fcntl(f->fd, F_GETFL); if (fl >= 0 && !(fl & O_NONBLOCK)) (void)fcntl(f->fd, F_SETFL, fl | O_NONBLOCK); }
API VALUE rb_io_timeout(VALUE io) { return IO0(io, "timeout"); }
API VALUE rb_io_path(VALUE io) { return RB_TYPE_P(io, T_FILE) ? api->io_string(io, 0) : RESPONDS(io, "path") ? SEND0(io, "path") : Qnil; }
/* (the two ends of a popen are one object, whose descriptor is the end that reads: docs/cext.md 9.1) */
API VALUE rb_io_get_write_io(VALUE io) { return io; }
API VALUE rb_io_getbyte(VALUE io) { return IO0(io, "getbyte"); }
static VALUE gets_line(VALUE io) { return RB_TYPE_P(io, T_FILE) ? CORE1(rb_cIO, io, "gets", rb_default_rs) : SEND1(io, "gets", rb_default_rs); }
static VALUE set_last_line(VALUE s) { rb_gv_set("$_", s); return Qnil; }
/* (it is IO#gets that sets `$_`) */
API VALUE rb_io_gets(VALUE io) { return rb_ensure(gets_line, io, set_last_line, rb_gv_get("$_")); }
API int rb_io_read_pending(rb_io_t *f) { io_out(); const long n = api->io(f->self, 2); return n > 0 ? (int)n : 0; }
API void rb_lastline_set(VALUE s) { rb_gv_set("$_", s); }
API int rb_io_oflags_fmode(int o) { static const int m[4] = { FMODE_READABLE, FMODE_WRITABLE, FMODE_READWRITE, 0 }; return m[o & O_ACCMODE] | (o & O_APPEND ? FMODE_APPEND : 0); }
API VALUE rb_io_fdopen(int fd, int flags, const char *path) { return rb_io_open_descriptor(path && strcmp(path, "-") ? rb_cFile : rb_cIO, fd, rb_io_oflags_fmode(flags), path ? rb_str_new_cstr(path) : Qnil, Qnil, NULL); }
static VALUE new_file(VALUE klass) { const VALUE io = rb_obj_alloc(klass); rb_io_make_open_file(io); return io; }
/* (as CRuby: no method is called, and whether the descriptor can do that is not asked.  It is closed if there is no object to
 * have it, unless it is someone else's; from then on it is the object's) */
API VALUE
rb_io_open_descriptor(VALUE klass, int fd, int mode, VALUE path, VALUE timeout, struct rb_io_encoding *encoding)
{
    (void)encoding;
    int state = 0;
    const VALUE io = rb_protect(new_file, klass, &state);
    if (state) { if (!(mode & FMODE_EXTERNAL)) close(fd); rb_jump_tag(state); }
    rb_io_t *const f = rb_io_get_fptr(io);
    f->fd = fd;
    f->mode = mode;
    io_out();
    if (!NIL_P(path)) { StringValue(path); f->pathv = rb_str_new_frozen(path); }
    if (!NIL_P(timeout)) CORE1(rb_cIO, io, "timeout=", timeout);
    return io;
}
static void
ext_int_to_encs(rb_encoding *ext, rb_encoding *intern, rb_encoding **enc, rb_encoding **enc2)
{
    const int is_default = !ext;
    if (is_default) ext = rb_default_external_encoding();
    if (ext == rb_ascii8bit_encoding()) intern = NULL;
    else if (!intern) intern = rb_default_internal_encoding();
    if (!intern || intern == (rb_encoding *)Qnil || intern == ext) { *enc = is_default && intern != ext ? NULL : ext; *enc2 = NULL; }
    else { *enc = intern; *enc2 = ext; }
}
static void unsupported_encoding(VALUE name) { rb_warn("Unsupported encoding %"PRIsVALUE" ignored", name); }
/* "ext" or "ext:int" or "ext:-" (after BOM|, which only an IO heeds) */
static void
parse_encs(VALUE s, rb_encoding **enc, rb_encoding **enc2, enum rb_io_mode *mode)
{
    const char *p = StringValueCStr(s), *const colon = strrchr(p, ':');
    long n = colon ? colon - p : (long)strlen(p);
    if (n > 4 && STRNCASECMP(p, "bom|", 4) == 0) {
        p += 4;
        n -= 4;
        if (STRNCASECMP(p, "utf", 3) != 0) rb_warn("BOM with non-UTF encoding %s is nonsense", p);
        else if (mode) *mode |= 0x00100000;     /* FMODE_SETENC_BY_BOM */
    }
    VALUE name = rb_str_new(p, n);
    rb_encoding *const ext = rb_enc_find(StringValueCStr(name));
    if (!ext) unsupported_encoding(name);
    rb_encoding *intern = NULL;
    if (colon && strcmp(colon + 1, "-") == 0) intern = (rb_encoding *)Qnil;
    else if (colon) {
        intern = rb_enc_find(colon + 1);
        if (!intern) unsupported_encoding(rb_str_new_cstr(colon + 1));
        else if (intern == ext) intern = (rb_encoding *)Qnil;
    }
    ext_int_to_encs(ext, intern, enc, enc2);
    RB_GC_GUARD(s);
}
API int
rb_io_extract_encoding_option(VALUE opt, rb_encoding **enc, rb_encoding **enc2, enum rb_io_mode *mode)
{
    if (NIL_P(opt)) return 0;
    VALUE both = rb_hash_lookup2(opt, SYMBOL("encoding"), Qnil), ext = rb_hash_lookup2(opt, SYMBOL("external_encoding"), Qundef);
    const VALUE intern = rb_hash_lookup2(opt, SYMBOL("internal_encoding"), Qundef);
    if (NIL_P(ext)) ext = Qundef;
    if ((!UNDEF_P(ext) || !UNDEF_P(intern)) && !NIL_P(both)) {
        if (!NIL_P(rb_gv_get("$VERBOSE"))) {
            const int i = rb_to_encoding_index(both);
            if (i >= 0) both = rb_enc_from_encoding(rb_enc_from_index(i));
            rb_warn("Ignoring encoding parameter '%"PRIsVALUE"': %s_encoding is used", both, UNDEF_P(ext) ? "internal" : "external");
        }
        both = Qnil;
    }
    rb_encoding *e = UNDEF_P(ext) ? NULL : rb_to_encoding(ext), *i = NULL;
    if (!UNDEF_P(intern)) {
        const VALUE s = NIL_P(intern) ? Qnil : rb_check_string_type(intern);
        i = NIL_P(intern) || (!NIL_P(s) && RSTRING_LEN(s) == 1 && *RSTRING_PTR(s) == '-') ? (rb_encoding *)Qnil : rb_to_encoding(intern);
        if (e == i) i = (rb_encoding *)Qnil;
    }
    if (!NIL_P(both)) {
        const VALUE s = rb_check_string_type(both);
        if (NIL_P(s)) ext_int_to_encs(rb_to_encoding(both), NULL, enc, enc2); else parse_encs(s, enc, enc2, mode);
        return 1;
    }
    if (UNDEF_P(ext) && UNDEF_P(intern)) return 0;
    ext_int_to_encs(e, i, enc, enc2);
    return 1;
}
API VALUE
rb_io_maybe_wait(int error, VALUE io, VALUE events, VALUE timeout)
{
    rb_io_check_closed(rb_io_get_fptr(io));
    if (error == EINTR) { rb_thread_check_ints(); return events; }
    if (error != EAGAIN) return Qnil;
    const VALUE r = rb_io_wait(io, events, timeout);
    errno = error;
    return r;
}
static int
maybe_wait(int error, VALUE io, int events, VALUE timeout, const char *what)
{
    const VALUE r = rb_io_maybe_wait(error, io, INT2FIX(events), timeout);
    if (r == Qfalse) rb_raise(rb_eIOTimeoutError, "Timed out waiting for IO to become %s!", what);
    return RTEST(r) ? NUM2INT(r) : 0;
}
API int rb_io_maybe_wait_readable(int error, VALUE io, VALUE timeout) { return maybe_wait(error, io, RUBY_IO_READABLE, timeout, "readable"); }
API int rb_io_maybe_wait_writable(int error, VALUE io, VALUE timeout) { return maybe_wait(error, io, RUBY_IO_WRITABLE, timeout, "writable"); }

API void rb_str_make_heap(VALUE s) { rb_str_modify(s); }     /* (RSTRING_PTR moves it to where it stays) */
API VALUE rb_str_no_gvl_safe_acquire(VALUE s) { return rb_str_new_frozen(s); }
API void rb_str_no_gvl_safe_release(VALUE s, VALUE tmp) { (void)s; (void)tmp; }

API VALUE rb_str_dump(VALUE s) { return CORE0(rb_cString, s, "dump"); }
API VALUE
rb_check_to_integer(VALUE v, const char *method)
{
    if (RB_INTEGER_TYPE_P(v)) return v;
    const VALUE r = rb_check_funcall(v, rb_intern(method), 0, NULL);
    return !UNDEF_P(r) && RB_INTEGER_TYPE_P(r) ? r : Qnil;
}

/* By descriptors: an Array of what poll(2) says of each, or nil when the time is over. */
static VALUE
wait_fds(const VALUE *fds, long n, const struct timeval *time)
{
    return ck(api->poll(fds, n, time ? (long)time->tv_sec * 1000000 + time->tv_usec : -1));
}
#define IS_IN  (POLLRDNORM | POLLRDBAND | POLLIN | POLLHUP | POLLERR)
#define IS_OUT (POLLWRBAND | POLLWRNORM | POLLOUT | POLLERR)
API int
rb_wait_for_single_fd(int fd, int events, struct timeval *timeout)
{
    const VALUE p[2] = { INT2FIX(fd), INT2FIX(events) };      /* (RB_WAITFD_* are POLLIN, POLLPRI, POLLOUT) */
    const VALUE got = wait_fds(p, 1, timeout);
    if (NIL_P(got)) return 0;
    const int r = FIX2INT(rb_ary_entry(got, 0));
    if (r & POLLNVAL) { errno = EBADF; return -1; }
    /* (also what was not asked for: a hang up is readable) */
    return (r & IS_IN ? RB_WAITFD_IN : 0) | (r & IS_OUT ? RB_WAITFD_OUT : 0) | (r & POLLPRI ? RB_WAITFD_PRI : 0);
}
/* (what was read ahead does not count.  The end of a popen that writes is not its descriptor: `IO#wait`) */
API VALUE
rb_io_wait(VALUE io, VALUE events, VALUE timeout)
{
    rb_io_t *f;
    RB_IO_POINTER(io, f);
    const int ev = NUM2INT(events);
    if (f->mode & FMODE_DUPLEX && ev == RUBY_IO_WRITABLE) { const VALUE r = CORE2(rb_cIO, io, "wait", events, timeout); return NIL_P(r) ? Qfalse : r; }
    if (NIL_P(timeout) || UNDEF_P(timeout)) timeout = rb_io_timeout(io);
    struct timeval tv;
    if (!NIL_P(timeout)) tv = rb_time_interval(timeout);
    const int r = rb_wait_for_single_fd(f->fd, ev, NIL_P(timeout) ? NULL : &tv);
    if (r < 0) rb_sys_fail(0);
    rb_io_check_closed(f);
    return r ? INT2FIX(r) : Qfalse;
}
static int
wait_fd(int fd, int events)
{
    const int e = errno;
    if (fd < 0) { rb_thread_check_ints(); rb_raise(rb_eIOError, "closed stream"); }
    if (e == EINTR) rb_thread_check_ints();
    else if (e == EAGAIN) rb_wait_for_single_fd(fd, events, NULL);
    else return 0;
    return 1;
}
API int rb_io_wait_readable(int fd) { return wait_fd(fd, RB_WAITFD_IN); }
API int rb_io_wait_writable(int fd) { return wait_fd(fd, RB_WAITFD_OUT); }

/* rb_fdset_t: fd_set of any size */
static size_t fd_bytes(int max) { const size_t n = (size_t)(max + NFDBITS - 1) / NFDBITS * sizeof(fd_mask); return n < sizeof(fd_set) ? sizeof(fd_set) : n; }
API void rb_fd_init(rb_fdset_t *s) { s->maxfd = 0; s->fdset = ruby_xcalloc(1, sizeof(fd_set)); }
API void rb_fd_term(rb_fdset_t *s) { ruby_xfree(s->fdset); s->maxfd = 0; s->fdset = NULL; }
API void rb_fd_zero(rb_fdset_t *s) { if (s->fdset) memset(s->fdset, 0, fd_bytes(s->maxfd)); }
API void
rb_fd_set(int fd, rb_fdset_t *s)
{
    const size_t had = fd_bytes(s->maxfd), need = fd_bytes(fd + 1);
    if (need > had) { s->fdset = ruby_xrealloc(s->fdset, need); memset((char *)s->fdset + had, 0, need - had); }
    if (fd >= s->maxfd) s->maxfd = fd + 1;
    ((fd_mask *)s->fdset)[fd / NFDBITS] |= (fd_mask)(1UL << fd % NFDBITS);
}
API void rb_fd_clr(int fd, rb_fdset_t *s) { if (fd < s->maxfd) ((fd_mask *)s->fdset)[fd / NFDBITS] &= (fd_mask)~(1UL << fd % NFDBITS); }
API int rb_fd_isset(int fd, const rb_fdset_t *s) { return fd < s->maxfd && (((const fd_mask *)s->fdset)[fd / NFDBITS] >> fd % NFDBITS & 1); }
API void rb_fd_dup(rb_fdset_t *to, const rb_fdset_t *from) { const size_t n = fd_bytes(from->maxfd); to->fdset = ruby_xrealloc(to->fdset, n); memcpy(to->fdset, from->fdset, n); to->maxfd = from->maxfd; }
API int
rb_thread_fd_select(int max, rb_fdset_t *rs, rb_fdset_t *ws, rb_fdset_t *es, struct timeval *timeout)
{
    VALUE tmp = 0;
    VALUE *const p = ALLOCV_N(VALUE, tmp, 2 * (size_t)(max > 0 ? max : 1));
    long n = 0;
    for (int fd = 0; fd < max; fd++) {
        const int ev = (rs && rb_fd_isset(fd, rs) ? POLLIN : 0) | (ws && rb_fd_isset(fd, ws) ? POLLOUT : 0) | (es && rb_fd_isset(fd, es) ? POLLPRI : 0);
        if (ev) { p[2 * n] = INT2FIX(fd); p[2 * n + 1] = INT2FIX(ev); n++; }
    }
    const VALUE got = wait_fds(p, n, timeout);
    for (long i = 0; !NIL_P(got) && i < n; i++) if (FIX2INT(rb_ary_entry(got, i)) & POLLNVAL) { ALLOCV_END(tmp); errno = EBADF; return -1; }
    if (rs) rb_fd_zero(rs);
    if (ws) rb_fd_zero(ws);
    if (es) rb_fd_zero(es);
    int found = 0;
    for (long i = 0; !NIL_P(got) && i < n; i++) {
        const int fd = FIX2INT(p[2 * i]), ev = FIX2INT(p[2 * i + 1]), r = FIX2INT(rb_ary_entry(got, i));
        if (ev & POLLIN && r & IS_IN) { rb_fd_set(fd, rs); found++; }
        if (ev & POLLOUT && r & IS_OUT) { rb_fd_set(fd, ws); found++; }
        if (ev & POLLPRI && r & POLLPRI) { rb_fd_set(fd, es); found++; }
    }
    ALLOCV_END(tmp);
    return found;
}

/* (a socket of the extension's does not block: EAGAIN, and it waits with the functions above) */
API VALUE
rb_io_blocking_region(rb_io_t *f, rb_blocking_function_t *func, void *arg)
{
    (void)f;
    rb_thread_check_ints();
    errno = 0;
    const VALUE r = (VALUE)func(arg);
    const int e = errno;
    rb_thread_check_ints();
    if (e == ETIMEDOUT) rb_raise(rb_eIOTimeoutError, "Blocking operation timed out!");
    errno = e;
    return r;
}
API int rb_gc_for_fd(int e) { if (e != EMFILE && e != ENFILE && e != ENOMEM) return 0; rb_gc(); return 1; }
API void
rb_maygvl_fd_fix_cloexec(int fd)
{
    const int had = fcntl(fd, F_GETFD), want = fd <= 2 ? had & ~FD_CLOEXEC : had | FD_CLOEXEC;
    if (had < 0 || (had != want && fcntl(fd, F_SETFD, want) != 0)) rb_bug("rb_maygvl_fd_fix_cloexec: fcntl(%d) failed: %s", fd, strerror(errno));
}
API void rb_fd_fix_cloexec(int fd) { rb_maygvl_fd_fix_cloexec(fd); }
API int rb_reserved_fd_p(int fd) { (void)fd; return 0; }

API void
rb_readwrite_syserr_fail(enum rb_io_wait_readwrite waiting, int n, const char *msg)
{
    const VALUE m = msg ? rb_str_new_cstr(msg) : Qnil;
    const int w = waiting == RB_IO_WAIT_WRITABLE;
    if (n == EAGAIN || n == EINPROGRESS) {
        const char *const c = n == EAGAIN ? w ? "IO::EAGAINWaitWritable" : "IO::EAGAINWaitReadable" : w ? "IO::EINPROGRESSWaitWritable" : "IO::EINPROGRESSWaitReadable";
        rb_exc_raise(rb_class_new_instance(1, &m, rb_path2class(c)));
    }
    const VALUE e = rb_syserr_new_str(n, m);
    rb_extend_object(e, w ? rb_mWaitWritable : rb_mWaitReadable);
    rb_exc_raise(e);
}
API void rb_readwrite_sys_fail(enum rb_io_wait_readwrite waiting, const char *msg) { rb_readwrite_syserr_fail(waiting, errno, msg); }
API void rb_syserr_fail_path_in(const char *func, int n, VALUE path) { rb_exc_raise(OWN3(rb_eSystemCallError, "new", path ? path : Qnil, INT2FIX(n), rb_str_new_cstr(func))); }
API void rb_sys_fail_path_in(const char *func, VALUE path) { rb_syserr_fail_path_in(func, errno, path); }

/* what ext/socket calls in place of the system's (ruby/garuby_socket.h) */
static int blocks(int fd) { const int e = errno, f = fcntl(fd, F_GETFL); errno = e; return f >= 0 && !(f & O_NONBLOCK); }
API int
rb_gcx_accept4(int fd, struct sockaddr *addr, socklen_t *len, int flags)
{
    struct pollfd p = { fd, POLLIN, 0 };
    if (blocks(fd) && poll(&p, 1, 0) == 0) { errno = EAGAIN; return -1; }
    return accept4(fd, addr, len, flags);
}
/* MSG_WAITALL on a stream that blocks: `got` bytes of `n` are there; the rest, or what comes before the end or an error */
static ssize_t
recv_rest(int fd, char *buf, ssize_t got, size_t n, int flags)
{
    int type = 0;
    socklen_t len = sizeof type;
    if (got <= 0 || !(flags & MSG_WAITALL) || flags & (MSG_DONTWAIT | MSG_PEEK) || !blocks(fd) || getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &len) != 0 || type != SOCK_STREAM) return got;
    while ((size_t)got < n) {
        const ssize_t r = recv(fd, buf + got, n - (size_t)got, flags | MSG_DONTWAIT);
        if (r > 0) got += r;
        else if (r == 0 || errno != EAGAIN) break;
        else rb_wait_for_single_fd(fd, RB_WAITFD_IN, NULL);
    }
    return got;
}
API ssize_t rb_gcx_recvfrom(int fd, void *buf, size_t n, int flags, struct sockaddr *from, socklen_t *len) { return recv_rest(fd, buf, recvfrom(fd, buf, n, flags | MSG_DONTWAIT, from, len), n, flags); }
API ssize_t
rb_gcx_recvmsg(int fd, struct msghdr *msg, int flags)
{
    const ssize_t r = recvmsg(fd, msg, flags | MSG_DONTWAIT);
    return msg->msg_iovlen == 1 && msg->msg_controllen == 0 ? recv_rest(fd, msg->msg_iov[0].iov_base, r, msg->msg_iov[0].iov_len, flags) : r;
}
API ssize_t rb_gcx_sendto(int fd, const void *buf, size_t n, int flags, const struct sockaddr *to, socklen_t len) { return sendto(fd, buf, n, flags | MSG_DONTWAIT, to, len); }
API ssize_t rb_gcx_sendmsg(int fd, const struct msghdr *msg, int flags) { return sendmsg(fd, msg, flags | MSG_DONTWAIT); }
API ssize_t
rb_gcx_send(int fd, const void *buf, size_t n, int flags)
{
    const int all = !(flags & MSG_DONTWAIT) && blocks(fd);
    size_t done = 0;
    for (;;) {
        const ssize_t r = send(fd, (const char *)buf + done, n - done, flags | MSG_DONTWAIT);
        if (r >= 0) done += (size_t)r;
        /* (one that blocks sends all of it) */
        if (!all || done >= n || (r < 0 && (done == 0 || errno != EAGAIN))) return done > 0 || r >= 0 ? (ssize_t)done : -1;
        if (r < 0) rb_wait_for_single_fd(fd, RB_WAITFD_OUT, NULL);
    }
}
API int
rb_gcx_pthread_create(pthread_t *thread, const pthread_attr_t *attr, void *(*f)(void *), void *arg)
{
    sigset_t all, old;
    sigfillset(&all);
    pthread_sigmask(SIG_SETMASK, &all, &old);
    const int r = pthread_create(thread, attr, f, arg);
    pthread_sigmask(SIG_SETMASK, &old, NULL);
    return r;
}

/* ruby/thread_native.h */
static void native_ck(const char *what, int r) { if (r) { fprintf(stderr, "garuby: %s: %s\n", what, strerror(r)); abort(); } }
API rb_nativethread_id_t rb_nativethread_self(void) { return pthread_self(); }
API void rb_nativethread_lock_initialize(rb_nativethread_lock_t *l) { native_ck("pthread_mutex_init", pthread_mutex_init(l, NULL)); }
API void rb_nativethread_lock_destroy(rb_nativethread_lock_t *l) { native_ck("pthread_mutex_destroy", pthread_mutex_destroy(l)); }
API void rb_nativethread_lock_lock(rb_nativethread_lock_t *l) { native_ck("pthread_mutex_lock", pthread_mutex_lock(l)); }
API void rb_nativethread_lock_unlock(rb_nativethread_lock_t *l) { native_ck("pthread_mutex_unlock", pthread_mutex_unlock(l)); }
API int rb_native_mutex_trylock(rb_nativethread_lock_t *l) { const int r = pthread_mutex_trylock(l); if (r != EBUSY) native_ck("pthread_mutex_trylock", r); return r; }
API void
rb_native_cond_initialize(rb_nativethread_cond_t *c)
{
    pthread_condattr_t a;
    native_ck("pthread_condattr_init", pthread_condattr_init(&a));
    native_ck("pthread_condattr_setclock", pthread_condattr_setclock(&a, CLOCK_MONOTONIC));
    native_ck("pthread_cond_init", pthread_cond_init(c, &a));
    pthread_condattr_destroy(&a);
}
API void rb_native_cond_destroy(rb_nativethread_cond_t *c) { native_ck("pthread_cond_destroy", pthread_cond_destroy(c)); }
API void rb_native_cond_signal(rb_nativethread_cond_t *c) { native_ck("pthread_cond_signal", pthread_cond_signal(c)); }
API void rb_native_cond_broadcast(rb_nativethread_cond_t *c) { native_ck("pthread_cond_broadcast", pthread_cond_broadcast(c)); }
API void rb_native_cond_wait(rb_nativethread_cond_t *c, rb_nativethread_lock_t *l) { native_ck("pthread_cond_wait", pthread_cond_wait(c, l)); }
API void
rb_native_cond_timedwait(rb_nativethread_cond_t *c, rb_nativethread_lock_t *l, unsigned long msec)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    t.tv_sec += (time_t)(msec / 1000);
    t.tv_nsec += (long)(msec % 1000) * 1000000;
    if (t.tv_nsec >= 1000000000) { t.tv_sec++; t.tv_nsec -= 1000000000; }
    int r;
    do r = pthread_cond_timedwait(c, l, &t); while (r == EINTR);
    if (r != ETIMEDOUT) native_ck("pthread_cond_timedwait", r);
}
/* (garuby forks only to exec: nothing of such a thread is seen in a child) */
API void *rb_thread_prevent_fork(void *(*f)(void *), void *p) { return f(p); }
/* (it is joinable, and nobody has its id: CRuby joins it from the next one) */
API void rb_thread_register_exiting(void) { pthread_detach(pthread_self()); }

API VALUE rb_fiber_scheduler_current(void) { return Qnil; }
API VALUE rb_fiber_scheduler_address_resolve(VALUE scheduler, VALUE host) { (void)scheduler; (void)host; return Qundef; }

/* ---- st_table: entries in order, and an index of entry numbers + 1 by linear probing.  A
 * deleted entry stays until the table grows, so a callback of st_foreach may insert. ---- */
struct st_table_entry { st_index_t hash; st_data_t key, record; bool deleted; };
API int rb_st_numcmp(st_data_t a, st_data_t b) { return a != b; }
API st_index_t rb_st_numhash(st_data_t n) { n ^= n >> 33; n *= 0xff51afd7ed558ccdULL; return n ^ n >> 33; }
API st_index_t
rb_st_hash(const void *p, size_t n, st_index_t h)
{
    const unsigned char *const b = p;
    h ^= 0xcbf29ce484222325ULL;
    for (size_t i = 0; i < n; i++) { h ^= b[i]; h *= 0x100000001b3ULL; }
    return h;
}
static int st_scmp(st_data_t a, st_data_t b) { return strcmp((const char *)a, (const char *)b); }
static st_index_t st_shash(st_data_t s) { return rb_st_hash((const char *)s, strlen((const char *)s), 0); }
static int st_ccmp(st_data_t a, st_data_t b) { return STRCASECMP((const char *)a, (const char *)b); }
static st_index_t st_chash(st_data_t s) { st_index_t h = 0; for (const char *p = (const char *)s; *p; p++) h = (h ^ (st_index_t)TOLOWER((unsigned char)*p)) * 0x100000001b3ULL; return h; }
static const struct st_hash_type st_num = { rb_st_numcmp, rb_st_numhash }, st_str = { st_scmp, st_shash }, st_case = { st_ccmp, st_chash };
static void st_put(st_table *t, st_index_t e) { st_index_t i = t->entries[e].hash & t->bins_mask; while (t->bins[i]) i = (i + 1) & t->bins_mask; t->bins[i] = e + 1; }
static void
st_grow(st_table *t, st_index_t capa)
{
    st_index_t bins = 8;
    while (bins < capa * 2) bins *= 2;
    t->entries = ruby_xrealloc2(t->entries, capa, sizeof *t->entries);
    t->entries_capa = capa;
    ruby_xfree(t->bins);
    t->bins = ruby_xcalloc(bins, sizeof *t->bins);
    t->bins_mask = bins - 1;
    for (st_index_t e = 0; e < t->entries_bound; e++) st_put(t, e);
}
API st_table *rb_st_init_table_with_size(const struct st_hash_type *type, st_index_t n) { st_table *const t = ruby_xcalloc(1, sizeof *t); t->type = type; st_grow(t, n < 4 ? 4 : n); return t; }
API st_table *rb_st_init_table(const struct st_hash_type *type) { return rb_st_init_table_with_size(type, 0); }
API st_table *rb_st_init_numtable_with_size(st_index_t n) { return rb_st_init_table_with_size(&st_num, n); }
API st_table *rb_st_init_numtable(void) { return rb_st_init_numtable_with_size(0); }
API st_table *rb_st_init_strtable_with_size(st_index_t n) { return rb_st_init_table_with_size(&st_str, n); }
API st_table *rb_st_init_strtable(void) { return rb_st_init_strtable_with_size(0); }
API st_table *rb_st_init_strcasetable_with_size(st_index_t n) { return rb_st_init_table_with_size(&st_case, n); }
API st_table *rb_st_init_strcasetable(void) { return rb_st_init_strcasetable_with_size(0); }
API void rb_st_free_table(st_table *t) { ruby_xfree(t->entries); ruby_xfree(t->bins); ruby_xfree(t); }
API void rb_st_clear(st_table *t) { t->num_entries = t->entries_bound = 0; memset(t->bins, 0, (t->bins_mask + 1) * sizeof *t->bins); }
static struct st_table_entry *
st_find(const st_table *t, st_data_t key)
{
    const st_index_t h = t->type->hash(key);
    for (st_index_t i = h & t->bins_mask; t->bins[i]; i = (i + 1) & t->bins_mask) {
        struct st_table_entry *const e = &t->entries[t->bins[i] - 1];
        if (!e->deleted && e->hash == h && (e->key == key || t->type->compare(e->key, key) == 0)) return e;
    }
    return NULL;
}
API void
rb_st_add_direct(st_table *t, st_data_t key, st_data_t value)
{
    if (t->entries_bound == t->entries_capa) st_grow(t, t->entries_capa * 2);
    t->entries[t->entries_bound] = (struct st_table_entry){ t->type->hash(key), key, value, false };
    st_put(t, t->entries_bound++);
    t->num_entries++;
}
API int rb_st_lookup(st_table *t, st_data_t k, st_data_t *v) { const struct st_table_entry *const e = st_find(t, k); if (e && v) *v = e->record; return e != NULL; }
API int rb_st_get_key(st_table *t, st_data_t k, st_data_t *r) { const struct st_table_entry *const e = st_find(t, k); if (e && r) *r = e->key; return e != NULL; }
API int rb_st_insert2(st_table *t, st_data_t k, st_data_t v, st_data_t (*f)(st_data_t)) { struct st_table_entry *const e = st_find(t, k); if (e) { e->record = v; return 1; } rb_st_add_direct(t, f ? f(k) : k, v); return 0; }
API int rb_st_insert(st_table *t, st_data_t k, st_data_t v) { return rb_st_insert2(t, k, v, NULL); }
API int rb_st_delete(st_table *t, st_data_t *k, st_data_t *v) { struct st_table_entry *const e = st_find(t, *k); if (v) *v = e ? e->record : 0; if (!e) return 0; *k = e->key; e->deleted = true; t->num_entries--; return 1; }
API int
rb_st_update(st_table *t, st_data_t key, st_update_callback_func *f, st_data_t arg)
{
    struct st_table_entry *e = st_find(t, key);
    const int existing = e != NULL;
    st_data_t k = e ? e->key : key, v = e ? e->record : 0;
    const int r = f(&k, &v, arg, existing);
    e = existing ? st_find(t, key) : NULL;   /* (the callback may have grown the table) */
    if (r == ST_CONTINUE) { if (e) { e->key = k; e->record = v; } else rb_st_add_direct(t, k, v); }
    else if (r == ST_DELETE && e) { e->deleted = true; t->num_entries--; }
    return existing;
}
API int
rb_st_foreach(st_table *t, st_foreach_callback_func *f, st_data_t arg)
{
    for (st_index_t i = 0; i < t->entries_bound; i++) {
        if (t->entries[i].deleted) continue;
        const int r = f(t->entries[i].key, t->entries[i].record, arg);
        if (r == ST_STOP) break;
        if (r == ST_DELETE && !t->entries[i].deleted) { t->entries[i].deleted = true; t->num_entries--; }
    }
    return 0;
}
API void rb_st_foreach_safe(st_table *t, st_foreach_callback_func *f, st_data_t arg) { rb_st_foreach(t, f, arg); }
API int rb_st_foreach_check(st_table *t, st_foreach_callback_func *f, st_data_t arg, st_data_t never) { (void)never; return rb_st_foreach(t, f, arg); }
API st_table *
rb_st_copy(st_table *old)
{
    st_table *const t = rb_st_init_table_with_size(old->type, old->num_entries);
    for (st_index_t i = 0; i < old->entries_bound; i++) if (!old->entries[i].deleted) rb_st_add_direct(t, old->entries[i].key, old->entries[i].record);
    return t;
}
API size_t rb_st_memsize(const st_table *t) { return sizeof *t + t->entries_capa * sizeof *t->entries + (t->bins_mask + 1) * sizeof *t->bins; }
static int mark_value(st_data_t k, st_data_t v, st_data_t a) { (void)k; (void)a; rb_gc_mark((VALUE)v); return ST_CONTINUE; }
static int mark_key(st_data_t k, st_data_t v, st_data_t a) { (void)v; (void)a; rb_gc_mark((VALUE)k); return ST_CONTINUE; }
static int mark_both(st_data_t k, st_data_t v, st_data_t a) { mark_key(k, v, a); return mark_value(k, v, a); }
API void rb_mark_tbl(st_table *t) { if (t) rb_st_foreach(t, mark_value, 0); }
API void rb_mark_set(st_table *t) { if (t) rb_st_foreach(t, mark_key, 0); }
API void rb_mark_hash(st_table *t) { if (t) rb_st_foreach(t, mark_both, 0); }

/* digits of `base` from `str` (no sign): their value, and how many in *retlen; len < 0: to the NUL */
API unsigned long
ruby_scan_digits(const char *str, ssize_t len, int base, size_t *retlen, int *overflow)
{
    const char *p = str;
    unsigned long n = 0;
    *overflow = 0;
    for (; len < 0 || p < str + len; p++) {
        const int d = ruby_digit36_to_number_table[(unsigned char)*p];
        if (d < 0 || d >= base) break;
        if (__builtin_mul_overflow(n, (unsigned long)base, &n) | __builtin_add_overflow(n, (unsigned long)d, &n)) *overflow = 1;
    }
    *retlen = (size_t)(p - str);
    return n;
}
