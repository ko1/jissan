/* signals while C runs (int.rb) */
#include <ruby.h>
#include <ruby/thread.h>
static int cleaned;
static VALUE clean(VALUE x) { cleaned++; return Qnil; }
static VALUE plain(VALUE self) { const VALUE r = rb_yield(INT2FIX(1)); return rb_ary_new_from_args(2, r, self); }
static VALUE ens(VALUE self) { return rb_ensure(rb_yield, Qnil, clean, Qnil); }
static VALUE cleanups(VALUE self) { return INT2FIX(cleaned); }
static VALUE prot(VALUE self) { int st; const VALUE r = rb_protect(rb_yield, Qnil, &st); const VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); return rb_ary_new_from_args(3, r, st ? Qtrue : Qfalse, e); }
static VALUE handled(VALUE x, VALUE e) { return e; }
static VALUE resc(VALUE self) { return rb_rescue(rb_yield, Qnil, handled, Qnil); }
/* until `flag` has an element: a loop of C that only looks for signals */
static VALUE spin(VALUE self, VALUE flag) { long n = 0; while (RARRAY_LEN(flag) == 0) { rb_thread_check_ints(); if (++n > 2000000000L) return Qnil; } return Qtrue; }
static VALUE many(VALUE self, VALUE n) { VALUE s = INT2FIX(0); for (long i = 0; i < NUM2LONG(n); i++) s = rb_funcall(s, '+', 1, rb_yield(LONG2FIX(i))); return s; }
void
Init_int(void)
{
    const VALUE m = rb_define_module("IntT");
#define F(n, a) rb_define_singleton_method(m, #n, n, a)
    F(plain, 0); F(ens, 0); F(cleanups, 0); F(prot, 0); F(resc, 0); F(spin, 1); F(many, 1);
}
