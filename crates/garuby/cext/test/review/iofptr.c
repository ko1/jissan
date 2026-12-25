/* rb_io_t as an extension writes it: docs/cext.md 10.1 */
#include <ruby.h>
#include <ruby/io.h>
#include <ruby/thread.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#ifndef FMODE_DUPLEX
# define FMODE_DUPLEX 0x20
#endif
#define NOLOOK 0x100
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
VALUE rb_io_blocking_region(struct rb_io *, VALUE (*)(void *), void *);     /* (internal in CRuby) */
int rb_gc_for_fd(int);

/* gives io the descriptor, then: 0 returns, 1 raises, 2 throws, 3 yields and returns the mode bit */
static VALUE
init(VALUE self, VALUE io, VALUE fd, VALUE how)
{
    rb_io_t *f;
    MakeOpenFile(io, f);
    f->fd = NUM2INT(fd);
    f->mode = FMODE_READWRITE | FMODE_DUPLEX;
    if (how == INT2FIX(1)) rb_raise(rb_eKeyError, "after the descriptor");
    if (how == INT2FIX(2)) rb_throw("out", INT2FIX(7));
    rb_io_ascii8bit_binmode(io);
    f->mode |= NOLOOK;
    rb_io_synchronized(f);
    if (how == INT2FIX(3)) return rb_yield(io);
    return io;
}
static VALUE mode(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); return INT2FIX(f->mode & (FMODE_READWRITE | FMODE_SYNC | NOLOOK)); }
/* clears (or sets) bits, and leaves in some way */
static VALUE
set_mode(VALUE self, VALUE io, VALUE set, VALUE clear, VALUE raise)
{
    rb_io_t *f;
    GetOpenFile(io, f);
    f->mode |= NUM2INT(set);
    f->mode &= ~NUM2INT(clear);
    if (RTEST(raise)) rb_raise(rb_eKeyError, "after the mode");
    return Qnil;
}
/* the same struct for the same IO, and what C sees after the block did something to it */
static VALUE
around(VALUE self, VALUE io)
{
    rb_io_t *f, *g;
    GetOpenFile(io, f);
    const int fd = f->fd;
    f->mode |= NOLOOK;
    const VALUE r = rb_yield(io);
    const int now = f->fd, bits = f->mode & NOLOOK;
    g = RFILE(io)->fptr;
    return rb_ary_new_from_args(5, r, f == g ? Qtrue : Qfalse, now == fd ? ID2SYM(rb_intern("same")) : now < 0 ? ID2SYM(rb_intern("closed")) : ID2SYM(rb_intern("other")), bits ? Qtrue : Qfalse, f->self == io ? Qtrue : Qfalse);
}
static VALUE check(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); rb_yield(io); rb_io_check_closed(f); return Qtrue; }
static VALUE null_p(VALUE self, VALUE io) { return RFILE(io)->fptr ? Qfalse : Qtrue; }
static VALUE set_path(VALUE self, VALUE io, VALUE path) { rb_io_t *f; GetOpenFile(io, f); f->pathv = rb_str_new_frozen(path); return Qnil; }
static VALUE get_path(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); return f->pathv; }
static VALUE wait1(VALUE self, VALUE fd, VALUE ev, VALUE sec) { struct timeval tv = rb_time_interval(NIL_P(sec) ? INT2FIX(0) : sec); const int r = rb_wait_for_single_fd(NUM2INT(fd), NUM2INT(ev), NIL_P(sec) ? NULL : &tv); return r < 0 ? INT2FIX(-errno) : INT2FIX(r); }
static VALUE
sel(VALUE self, VALUE rs, VALUE ws, VALUE sec)
{
    rb_fdset_t r, w;
    int max = 0;
    rb_fd_init(&r);
    rb_fd_init(&w);
    for (long i = 0; i < RARRAY_LEN(rs); i++) { const int fd = NUM2INT(rb_ary_entry(rs, i)); rb_fd_set(fd, &r); if (fd >= max) max = fd + 1; }
    for (long i = 0; i < RARRAY_LEN(ws); i++) { const int fd = NUM2INT(rb_ary_entry(ws, i)); rb_fd_set(fd, &w); if (fd >= max) max = fd + 1; }
    struct timeval tv = rb_time_interval(NIL_P(sec) ? INT2FIX(0) : sec);
    const int n = rb_thread_fd_select(max, &r, &w, NULL, NIL_P(sec) ? NULL : &tv), e = errno;
    const VALUE a = rb_ary_new_from_args(1, INT2FIX(n < 0 ? -e : n));
    for (int fd = 0; n >= 0 && fd < max; fd++) { if (rb_fd_isset(fd, &r)) rb_ary_push(a, rb_sprintf("r%d", fd)); if (rb_fd_isset(fd, &w)) rb_ary_push(a, rb_sprintf("w%d", fd)); }
    rb_fd_clr(0, &r);
    rb_fd_term(&r);
    rb_fd_term(&w);
    return a;
}
static VALUE maybe(VALUE self, VALUE e, VALUE io, VALUE t) { errno = 0; const int r = rb_io_maybe_wait_readable(NUM2INT(e), io, t); return INT2FIX(r); }
static VALUE fdopen_(VALUE self, VALUE fd, VALUE fl, VALUE path) { return rb_io_fdopen(NUM2INT(fd), NUM2INT(fl), NIL_P(path) ? NULL : StringValueCStr(path)); }
static VALUE fail(VALUE self, VALUE w, VALUE e, VALUE m) { rb_readwrite_syserr_fail(RTEST(w) ? RB_IO_WAIT_WRITABLE : RB_IO_WAIT_READABLE, NUM2INT(e), NIL_P(m) ? NULL : StringValueCStr(m)); return Qnil; }
static VALUE bad_read(void *p) { return (VALUE)read(*(int *)p, p, 1); }
static VALUE region(VALUE self, VALUE io) { rb_io_t *f; int fd = -1; GetOpenFile(io, f); const VALUE r = rb_io_blocking_region(f, bad_read, &fd); return rb_ary_new_from_args(2, INT2FIX((int)r), INT2FIX(errno)); }
/* what is read ahead after the block, which may raise, and takes one byte of it */
static VALUE
ahead(VALUE self, VALUE io)
{
    rb_io_t *f;
    int state;
    GetOpenFile(io, f);
    rb_protect(rb_yield, io, &state);
    const VALUE e = rb_errinfo();
    rb_set_errinfo(Qnil);
    GetOpenFile(io, f);
    const VALUE s = f->rbuf.len > 0 ? rb_str_new(f->rbuf.ptr + f->rbuf.off, f->rbuf.len) : Qnil;
    if (f->rbuf.len > 0) { f->rbuf.off++; f->rbuf.len--; }
    return rb_ary_new_from_args(2, s, NIL_P(e) ? Qnil : rb_funcall(e, rb_intern("message"), 0));
}
/* a FrozenError whose message asks the object, whose `inspect` looks at the IO: [error, message, is it closed] */
static VALUE push(VALUE o) { return rb_ary_push(o, Qnil); }
static VALUE cat(VALUE o) { return rb_str_cat(o, "x", 1); }
static VALUE ivar(VALUE o) { return rb_ivar_set(o, rb_intern("@x"), Qnil); }
static VALUE
frozen(VALUE self, VALUE io, VALUE o)
{
    rb_io_t *f;
    int state;
    GetOpenFile(io, f);
    const int fd = f->fd;
    f->mode &= ~FMODE_SYNC;
    rb_protect(RB_TYPE_P(o, T_ARRAY) ? push : RB_TYPE_P(o, T_STRING) ? cat : ivar, o, &state);
    const int now = f->fd;      /* (before any other call) */
    const VALUE e = rb_errinfo();
    rb_set_errinfo(Qnil);
    return rb_ary_new_from_args(3, rb_obj_class(e), rb_funcall(e, rb_intern("message"), 0), now == fd ? ID2SYM(rb_intern("same")) : now < 0 ? Qtrue : Qfalse);
}
static VALUE gcfd(VALUE self, VALUE e) { return INT2FIX(rb_gc_for_fd(NUM2INT(e))); }

void
Init_iofptr(void)
{
    const VALUE m = rb_define_module("Fptr");
    rb_define_module_function(m, "init", init, 3);
    rb_define_module_function(m, "mode", mode, 1);
    rb_define_module_function(m, "set_mode", set_mode, 4);
    rb_define_module_function(m, "around", around, 1);
    rb_define_module_function(m, "check", check, 1);
    rb_define_module_function(m, "null?", null_p, 1);
    rb_define_module_function(m, "set_path", set_path, 2);
    rb_define_module_function(m, "get_path", get_path, 1);
    rb_define_module_function(m, "wait1", wait1, 3);
    rb_define_module_function(m, "sel", sel, 3);
    rb_define_module_function(m, "maybe", maybe, 3);
    rb_define_module_function(m, "fdopen", fdopen_, 3);
    rb_define_module_function(m, "fail", fail, 3);
    rb_define_module_function(m, "region", region, 1);
    rb_define_module_function(m, "ahead", ahead, 1);
    rb_define_module_function(m, "frozen", frozen, 2);
    rb_define_module_function(m, "gcfd", gcfd, 1);
}
