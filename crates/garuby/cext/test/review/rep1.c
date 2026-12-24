#include <ruby.h>
static VALUE symptr(VALUE self, VALUE sym, VALUE n){ const char *p = RSTRING_PTR(rb_sym2str(sym)); VALUE keep = rb_ary_new(); for (long i=0;i<NUM2LONG(n);i++) { char zb[5]; memset(zb, 90, 4); zb[4] = 0; VALUE s = rb_str_new(zb, 4); (void)RSTRING_PTR(s); if (i%50==0) rb_ary_push(keep, s); } rb_gc_start(); for (int i=0;i<2000;i++) { char zb[5]; memset(zb, 90, 4); zb[4] = 0; VALUE s = rb_str_new(zb, 4); (void)RSTRING_PTR(s); rb_ary_push(keep, s); } return rb_str_new_cstr(p); }
static VALUE sameobj(VALUE self, VALUE sym){ return rb_sym2str(sym) == rb_sym2str(sym) ? Qtrue : Qfalse; }
static VALUE interned(VALUE self){ return rb_interned_str_cstr("abc") == rb_interned_str_cstr("abc") ? Qtrue : Qfalse; }
static VALUE lit(VALUE self){ static const char *p; p = rb_id2name(rb_intern("late_symbol")); rb_gc_start(); return rb_str_new_cstr(p); }
static VALUE err_after(VALUE self){ int st; rb_protect(rb_yield, Qnil, &st); return NIL_P(rb_errinfo()) ? Qnil : Qtrue; }
static VALUE step(VALUE self){ if (rb_errinfo() != Qnil) { VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); rb_exc_raise(e); } return rb_str_new_cstr("row"); }
static VALUE ens_raise(VALUE x){ rb_raise(rb_eRuntimeError, "cleanup failed"); }
static VALUE ens(VALUE self){ return rb_ensure(rb_yield, Qnil, ens_raise, Qnil); }
static VALUE twice(VALUE self){ static VALUE g = Qnil; rb_gc_register_address(&g); rb_gc_register_address(&g); rb_gc_unregister_address(&g); g = rb_sprintf("alive %d", 1); rb_gc_start(); for (int i=0;i<5000;i++) rb_sprintf("%d", i); rb_gc_start(); return rb_str_dup(g); }
static VALUE splat(VALUE self, VALUE v){ return rb_yield_splat(v); }
static VALUE chk(VALUE self, VALUE v){ return rb_check_id(&v) ? Qtrue : Qfalse; }
void Init_rep1(void){ VALUE m = rb_define_module("Rep1"); 
#define F(n,a) rb_define_singleton_method(m,#n,n,a)
F(symptr,2);F(sameobj,1);F(interned,0);F(lit,0);F(err_after,0);F(step,0);F(ens,0);F(twice,0);F(splat,1);F(chk,1); }
