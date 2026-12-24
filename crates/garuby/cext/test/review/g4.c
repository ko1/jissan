#include <ruby.h>
#include <errno.h>
#define DEF(n, a) rb_define_singleton_method(m, #n, (VALUE(*)(ANYARGS))f_##n, a)
static VALUE f_fill(VALUE s) { VALUE x = rb_str_buf_new(100); for (int i = 0; i < 6; i++) RSTRING_PTR(x)[i] = (char)('a' + i); rb_str_set_len(x, 6); return x; }
static VALUE f_fill2(VALUE s, VALUE x) { long n = RSTRING_LEN(x); rb_str_modify_expand(x, 10); memcpy(RSTRING_PTR(x) + n, "123", 3); memcpy(RSTRING_PTR(x) + n + 3, "456", 3); rb_str_set_len(x, n + 6); return x; }
static VALUE f_bigbuf(VALUE s) { return rb_str_buf_new(1L << 46); }
static VALUE f_bigstr(VALUE s) { return rb_str_new(NULL, 1L << 46); }
static VALUE f_bigres(VALUE s) { return rb_str_resize(rb_str_new_cstr("a"), 1L << 46); }
static VALUE f_bigmal(VALUE s) { void *p = xmalloc((size_t)1 << 50); xfree(p); return Qnil; }
static VALUE f_bigexp(VALUE s) { VALUE x = rb_str_new_cstr("abc"); rb_str_modify_expand(x, LONG_MAX); return x; }
static VALUE f_tmpneg(VALUE s) { VALUE v; ALLOCV(v, -1); ALLOCV_END(v); return Qnil; }
static VALUE f_chk(VALUE s, VALUE o) { return rb_ary_new_from_args(3, rb_check_array_type(o), rb_check_string_type(o), rb_check_hash_type(o)); }
static VALUE f_cf(VALUE s, VALUE o) { VALUE r = rb_check_funcall(o, rb_intern("zork"), 0, 0); return r == Qundef ? ID2SYM(rb_intern("undef")) : r; }
static VALUE f_sing(VALUE s, VALUE o) { return RTEST(rb_singleton_class(o)) ? Qtrue : Qfalse; }
static VALUE f_ivc(VALUE s, VALUE o) { rb_iv_set(o, "@a", Qtrue); return LONG2NUM(rb_ivar_count(o)); }
static VALUE f_defc(VALUE s, VALUE sup) { rb_define_class_under(s, "Made", sup); return Qnil; }
static VALUE f_twice(VALUE s) { static VALUE v; v = rb_str_new_cstr("tw"); rb_gc_register_address(&v); rb_gc_register_address(&v); rb_gc_unregister_address(&v); return Qnil; }
static VALUE f_dalloc(VALUE s, VALUE k);
static const rb_data_type_t dt = { "g4", { 0, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE al(VALUE k) { int *p; return TypedData_Make_Struct(k, int, &dt, p); }
static VALUE f_dalloc(VALUE s, VALUE k) { rb_define_alloc_func(k, al); return k; }
static VALUE f_isd(VALUE s, VALUE o) { return RB_TYPE_P(o, T_DATA) ? Qtrue : Qfalse; }
static VALUE call0(VALUE p) { return rb_funcall(p, rb_intern("call"), 0); }
static VALUE f_jt(VALUE s, VALUE p) { int st; rb_protect(call0, p, &st); rb_set_errinfo(Qnil); return INT2FIX(st); }
static VALUE f_cstr(VALUE s, VALUE a) { char *p = RSTRING_PTR(a); rb_str_cat(a, "xyz", 3); return INT2FIX((int)strlen(RSTRING_PTR(a))); }
static VALUE f_errno(VALUE s) { errno = ENOENT; rb_sys_fail("zz"); return Qnil; }
static VALUE f_sysex(VALUE s) { rb_exit(3); return Qnil; }
static VALUE f_ary_neg(VALUE s) { return rb_ary_new_capa(1L << 60); }
static VALUE f_const(VALUE s) { return rb_const_get(rb_path2class("String"), rb_intern("Integer")); }
static VALUE f_sprintf(VALUE s) { return rb_sprintf("%+d % d %#x %-8s| %.3s| %5.1f %e %c%% %lu %lld %zu", 5, 6, 255, "ab", "abcdef", 3.14159, 1234.5, 'z', 7UL, -8LL, (size_t)9); }
static VALUE f_hidden(VALUE s, VALUE o) { rb_ivar_set(o, rb_intern("hid"), INT2FIX(5)); return rb_ivar_get(rb_obj_clone(o), rb_intern("hid")); }
static VALUE f_frozeniv(VALUE s, VALUE o) { rb_iv_set(o, "@q", Qtrue); return o; }
static VALUE f_deff(VALUE s, VALUE k) { rb_define_method(k, "x", f_errno, 0); return k; }
void Init_g4(void) { VALUE m = rb_define_module("G4");
 DEF(fill, 0); DEF(fill2, 1); DEF(bigbuf, 0); DEF(bigstr, 0); DEF(bigres, 0); DEF(bigmal, 0); DEF(bigexp, 0); DEF(tmpneg, 0); DEF(chk, 1); DEF(cf, 1); DEF(sing, 1); DEF(ivc, 1); DEF(defc, 1); DEF(twice, 0); DEF(dalloc, 1); DEF(isd, 1); DEF(jt, 1); DEF(cstr, 1); DEF(errno, 0); DEF(sysex, 0); DEF(ary_neg, 0); DEF(const, 0); DEF(sprintf, 0); DEF(hidden, 1); DEF(frozeniv, 1); DEF(deff, 1); }
