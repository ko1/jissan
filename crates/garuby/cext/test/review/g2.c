#include <ruby.h>
#define DEF(n, a) rb_define_singleton_method(m, #n, (VALUE(*)(ANYARGS))f_##n, a)
static VALUE f_argv(int argc, VALUE *argv, VALUE self) {
  for (int i = 0; i < argc; i++) StringValue(argv[i]);
  for (int i = 0; i < 20; i++) { rb_ary_new_from_args(2, rb_str_new_cstr("garbage1"), rb_str_new_cstr("garbage2")); rb_gc_start(); }
  VALUE r = rb_ary_new(); for (int i = 0; i < argc; i++) rb_ary_push(r, argv[i]); return r; }
static VALUE f_argv_local(int argc, VALUE *argv, VALUE self) {
  argv[0] = rb_sprintf("made %d", argc); rb_gc_start(); rb_str_new_cstr("other"); rb_gc_start(); return argv[0]; }
struct reg { VALUE v; }; static int freed;
static void reg_free(void *p) { rb_gc_unregister_address(&((struct reg *)p)->v); xfree(p); freed++; }
static const rb_data_type_t regt = { "reg", { 0, reg_free, 0 }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static VALUE f_reg(VALUE s) { struct reg *r = ALLOC(struct reg); r->v = Qnil; rb_gc_register_address(&r->v); r->v = rb_str_new_cstr("kept"); return TypedData_Wrap_Struct(rb_cObject, &regt, r); }
static VALUE f_freed(VALUE s) { return freed > 0 ? Qtrue : Qfalse; }
struct arr { VALUE a; };
static void arr_mark(void *p) { VALUE a = ((struct arr *)p)->a; rb_gc_mark(a); for (long i = 0; i < RARRAY_LEN(a); i++) rb_gc_mark(rb_ary_entry(a, i)); }
static const rb_data_type_t arrt = { "arr", { arr_mark, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE f_arr(VALUE s, VALUE a) { struct arr *r = ALLOC(struct arr); r->a = a; return TypedData_Wrap_Struct(rb_cObject, &arrt, r); }
static VALUE kept_class;
static VALUE f_zz(VALUE s) { return Qtrue; }
static VALUE f_keep_sing(VALUE s) { VALUE o = rb_obj_alloc(rb_cObject); kept_class = rb_singleton_class(o); rb_gc_register_mark_object(kept_class); rb_define_method(kept_class, "zz", f_zz, 0); return Qnil; }
static VALUE f_kept(VALUE s) { return rb_funcall(kept_class, rb_intern("instance_methods"), 1, Qfalse); }
static VALUE f_pass(VALUE s, VALUE o) { return rb_funcall_passing_block(o, rb_intern("priv"), 0, 0); }
static VALUE f_withb(VALUE s, VALUE o, VALUE b) { return rb_funcall_with_block(o, rb_intern("priv"), 0, 0, b); }
static VALUE f_withsym(VALUE s, VALUE o) { return rb_funcall_with_block(o, rb_intern("map"), 0, 0, ID2SYM(rb_intern("to_s"))); }
static VALUE rec_i(VALUE o, VALUE arg, int recur) { if (recur) return ID2SYM(rb_intern("recursive")); return rb_funcall(arg, rb_intern("call"), 1, o); }
static VALUE f_rec(VALUE s, VALUE o, VALUE p) { return rb_exec_recursive(rec_i, o, p); }
static VALUE f_nothing(VALUE s, VALUE o) { return o; }
static VALUE init(int argc, VALUE *argv, VALUE self) { rb_obj_call_init(rb_iv_get(self, "@o"), argc, argv); return Qnil; }
static VALUE f_init(VALUE s, VALUE k) { rb_define_method(k, "go", init, -1); return k; }
static VALUE f_deep(VALUE s, VALUE n) { long v = NUM2LONG(n); return v == 0 ? Qnil : rb_funcall(s, rb_intern("deep"), 1, LONG2NUM(v + 1)); }
static VALUE f_strs(VALUE s, VALUE n) { VALUE a = rb_ary_new(); for (long i = 0; i < NUM2LONG(n); i++) { VALUE x = rb_str_buf_new(3); char *p = RSTRING_PTR(x); for (int j = 0; j < 20; j++) rb_str_cat(x, "abcdefg", 7); rb_ary_push(a, x); } return a; }
static VALUE f_name(VALUE s) { return rb_str_new_cstr(rb_id2name(rb_frame_this_func())); }
void Init_g2(void) { VALUE m = rb_define_module("G2");
  DEF(argv, -1); DEF(argv_local, -1); DEF(reg, 0); DEF(freed, 0); DEF(arr, 1); DEF(keep_sing, 0); DEF(kept, 0); DEF(pass, 1); DEF(withb, 2); DEF(withsym, 1); DEF(rec, 2); DEF(nothing, 1); DEF(init, 1); DEF(deep, 1); DEF(strs, 1); DEF(name, 0); }
