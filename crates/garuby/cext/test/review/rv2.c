#include <ruby.h>
#include <ruby/io.h>
#include <ruby/thread.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <poll.h>
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
#ifndef FMODE_DUPLEX
# define FMODE_DUPLEX 0x20
#endif
static VALUE buf(rb_io_t *f) { return f->rbuf.len > 0 ? rb_str_new(f->rbuf.ptr + f->rbuf.off, f->rbuf.len) : Qnil; }
/* the read-ahead before and after a block, by the same pointer */
static VALUE stale(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); const VALUE a = buf(f); rb_yield(io); return rb_ary_new_from_args(2, a, buf(f)); }
/* the same, but the pointer is asked again */
static VALUE stale2(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); const VALUE a = buf(f); rb_yield(io); GetOpenFile(io, f); return rb_ary_new_from_args(2, a, buf(f)); }
struct en { rb_io_t *f; VALUE seen; };
static VALUE en_body(VALUE p) { return rb_yield(Qnil); }
static VALUE en_after(VALUE p) { struct en *e = (struct en *)p; e->seen = INT2FIX(e->f->rbuf.len); rb_gv_set("$seen", e->seen); return Qnil; }
static VALUE ens(VALUE self, VALUE io) { struct en e; GetOpenFile(io, e.f); return rb_ensure(en_body, (VALUE)&e, en_after, (VALUE)&e); }
static VALUE prot(VALUE self, VALUE io) { rb_io_t *f; int st; GetOpenFile(io, f); rb_protect(rb_yield, Qnil, &st); const int n = f->rbuf.len; rb_set_errinfo(Qnil); return INT2FIX(n); }
/* fd written, then rb_io_descriptor at once */
static VALUE desc(VALUE self, VALUE io, VALUE fd) { rb_io_t *f; MakeOpenFile(io, f); f->fd = NUM2INT(fd); f->mode = FMODE_READWRITE; return INT2NUM(rb_io_descriptor(io)); }
/* takes all that is read ahead: is anything pending? */
static VALUE pend(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); const int a = rb_io_read_pending(f); f->rbuf.off += f->rbuf.len; f->rbuf.len = 0; return rb_ary_new_from_args(2, INT2FIX(a), INT2FIX(rb_io_read_pending(f))); }
/* C closes the descriptor itself */
static VALUE steal(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); const int fd = f->fd; f->fd = -1; return INT2FIX(fd); }
static struct timeval tv_of(VALUE a) { return (struct timeval){ NUM2LONG(rb_ary_entry(a, 0)), NUM2LONG(rb_ary_entry(a, 1)) }; }
static VALUE wait1(VALUE self, VALUE fd, VALUE ev, VALUE t) { struct timeval tv; if (!NIL_P(t)) tv = tv_of(t); errno = 0; const int r = rb_wait_for_single_fd(NUM2INT(fd), NUM2INT(ev), NIL_P(t) ? NULL : &tv); return rb_ary_new_from_args(2, INT2FIX(r), INT2FIX(r < 0 ? errno : 0)); }
static VALUE sel(VALUE self, VALUE max, VALUE rs, VALUE ws, VALUE es, VALUE t)
{
    rb_fdset_t s[3], *p[3]; const VALUE a[3] = { rs, ws, es }; struct timeval tv; int m = NUM2INT(max);
    for (int k = 0; k < 3; k++) { p[k] = NIL_P(a[k]) ? NULL : &s[k]; if (p[k]) { rb_fd_init(p[k]); for (long i = 0; i < RARRAY_LEN(a[k]); i++) rb_fd_set(NUM2INT(rb_ary_entry(a[k], i)), p[k]); } }
    if (!NIL_P(t)) tv = tv_of(t);
    const int n = rb_thread_fd_select(m, p[0], p[1], p[2], NIL_P(t) ? NULL : &tv), e = errno;
    const VALUE r = rb_ary_new_from_args(2, INT2FIX(n), INT2FIX(n < 0 ? e : 0));
    for (int k = 0; k < 3; k++) if (p[k]) { const VALUE x = rb_ary_new(); for (int i = 0; n >= 0 && i < m; i++) if (rb_fd_isset(i, p[k])) rb_ary_push(x, INT2FIX(i)); rb_ary_push(r, x); rb_fd_term(p[k]); }
    return r;
}
static VALUE opend(VALUE self, VALUE k, VALUE fd, VALUE mode, VALUE path, VALUE timeout) { return rb_io_open_descriptor(k, NUM2INT(fd), NUM2INT(mode), path, timeout, NULL); }
static VALUE fdo(VALUE self, VALUE fd, VALUE fl, VALUE path) { return rb_io_fdopen(NUM2INT(fd), NUM2INT(fl), NIL_P(path) ? NULL : StringValueCStr(path)); }
static VALUE getpath(VALUE self, VALUE p) { return rb_get_path(p); }
static VALUE closeit(VALUE self, VALUE io) { return rb_io_close(io); }
static VALUE waitio(VALUE self, VALUE io, VALUE ev, VALUE t) { return rb_io_wait(io, ev, t); }
static VALUE maybe(VALUE self, VALUE e, VALUE io, VALUE t) { return INT2FIX(rb_io_maybe_wait_readable(NUM2INT(e), io, t)); }
static VALUE rmode(VALUE self, VALUE io) { return INT2FIX(rb_io_mode(io) & 0xffff); }
static VALUE setpath(VALUE self, VALUE io, VALUE p) { rb_io_t *f; GetOpenFile(io, f); f->pathv = p; return Qnil; }
void
Init_rv2(void)
{
    const VALUE m = rb_define_module("R");
#define D(n, f, a) rb_define_module_function(m, n, f, a)
    D("stale", stale, 1); D("stale2", stale2, 1); D("ens", ens, 1); D("prot", prot, 1); D("desc", desc, 2); D("pend", pend, 1); D("steal", steal, 1);
    D("wait1", wait1, 3); D("sel", sel, 5); D("opend", opend, 5); D("fdo", fdo, 3); D("getpath", getpath, 1); D("closeit", closeit, 1); D("waitio", waitio, 3); D("maybe", maybe, 3); D("rmode", rmode, 1); D("setpath", setpath, 2);
}
