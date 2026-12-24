#include <ruby.h>
#define DEF(n, a) rb_define_singleton_method(m, #n, (VALUE(*)(ANYARGS))f_##n, a)
static VALUE f_sum(VALUE s, VALUE a) { long n = 0; for (long i = 0; i < RARRAY_LEN(a); i++) n += FIX2LONG(RARRAY_CONST_PTR(a)[i]); return LONG2NUM(n); }
struct d { VALUE v; };
static void dm(void *p) { rb_gc_mark(((struct d *)p)->v); }
static const rb_data_type_t dt = { "d", { dm, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE al(VALUE k) { struct d *p; VALUE o = TypedData_Make_Struct(k, struct d, &dt, p); p->v = Qnil; return o; }
static VALUE d_init(int argc, VALUE *argv, VALUE self) { struct d *p; TypedData_Get_Struct(self, struct d, &dt, p); p->v = argc > 0 ? argv[0] : Qnil; return Qnil; }
static VALUE d_v(VALUE self) { struct d *p; TypedData_Get_Struct(self, struct d, &dt, p); return p->v; }
static VALUE d_ic(VALUE self, VALUE o) { struct d *p, *q; rb_call_super(1, &o); TypedData_Get_Struct(self, struct d, &dt, p); TypedData_Get_Struct(o, struct d, &dt, q); p->v = q->v; return self; }
static VALUE f_data(VALUE s, VALUE k) { return al(k); }
static VALUE fnd(VALUE self) { rb_raise(rb_eTypeError, "alloc raised"); }
static VALUE f_raise_alloc(VALUE s, VALUE k) { rb_define_alloc_func(k, fnd); return k; }
static VALUE f_alloc(VALUE s, VALUE k) { return rb_obj_alloc(k); }
static VALUE f_new(int c, VALUE *v, VALUE s) { return rb_class_new_instance(c - 1, v + 1, v[0]); }
static VALUE blk(RB_BLOCK_CALL_FUNC_ARGLIST(x, d)) { return rb_ary_new_from_args(5, x, d, INT2FIX(argc), blockarg, rb_block_given_p() ? Qtrue : Qfalse); }
static VALUE f_bcall(VALUE s, VALUE o) { return rb_block_call(o, rb_intern("go"), 0, 0, blk, INT2FIX(7)); }
static VALUE f_pnew(VALUE s) { return rb_proc_new(blk, INT2FIX(8)); }
static VALUE a2(VALUE s, VALUE args) { return rb_ary_new_from_args(2, args, rb_keyword_given_p() ? Qtrue : Qfalse); }
static VALUE inh(VALUE s, VALUE k) { rb_call_super(1, &k); rb_iv_set(s, "@last", k); return Qnil; }
static VALUE f_inh(VALUE s, VALUE k) { rb_define_singleton_method(k, "inherited", inh, 1); return k; }
static VALUE f_wmeth(VALUE s, VALUE k) { rb_define_method(k, "a2", a2, -2); rb_define_method(k, "a2", a2, -2); return k; }
static VALUE thr(RB_BLOCK_CALL_FUNC_ARGLIST(tag, d)) { rb_throw_obj(tag, d); return Qnil; }
static VALUE f_catch(VALUE s) { VALUE t = rb_obj_alloc(rb_cObject); return rb_catch_obj(t, thr, INT2FIX(3)); }
static VALUE call0(VALUE p) { return rb_funcall(p, rb_intern("call"), 0); }
static VALUE f_prot2(VALUE s, VALUE p) { int st; VALUE r = rb_protect(call0, p, &st); if (st) rb_jump_tag(st); return r; }
static VALUE f_prot_swallow(VALUE s, VALUE p) { int st; rb_protect(call0, p, &st); if (st) rb_set_errinfo(Qnil); return INT2FIX(st); }
static VALUE f_verb(VALUE s) { rb_warn("w%d", 1); rb_warning("x"); return Qnil; }
static VALUE f_str2(VALUE s, VALUE a) { char *p = RSTRING_PTR(a); long n = RSTRING_LEN(a); for (long i = 0; i < n; i++) p[i]++; return a; }
static VALUE f_ctx(VALUE s) { return rb_eval_string("[self.inspect, __method__]"); }
void Init_g3(void) { VALUE m = rb_define_module("G3");
  VALUE k = rb_define_class_under(m, "D", rb_cObject); rb_define_alloc_func(k, al); rb_define_method(k, "initialize", d_init, -1); rb_define_method(k, "v", d_v, 0); rb_define_method(k, "initialize_copy", d_ic, 1);
  DEF(sum, 1); DEF(data, 1); DEF(raise_alloc, 1); DEF(alloc, 1); DEF(new, -1); DEF(bcall, 1); DEF(pnew, 0); DEF(inh, 1); DEF(wmeth, 1); DEF(catch, 0); DEF(prot2, 1); DEF(prot_swallow, 1); DEF(verb, 0); DEF(str2, 1); DEF(ctx, 0); }
