#include <ruby.h>
#include <ruby/encoding.h>
#define DEF(n, a) rb_define_singleton_method(m, #n, (VALUE(*)(ANYARGS))f_##n, a)
/* recursion list across fibers */
static VALUE rec_i(VALUE o, VALUE arg, int recur) { if (recur) return ID2SYM(rb_intern("recursive")); return rb_funcall(arg, rb_intern("call"), 1, o); }
static VALUE f_rec(VALUE s, VALUE o, VALUE p) { return rb_exec_recursive(rec_i, o, p); }
/* rb_iter_break through a C each that itself uses rb_block_call */
static VALUE yield_i(RB_BLOCK_CALL_FUNC_ARGLIST(x, d)) { return rb_yield(x); }
static VALUE coll_each(VALUE self) { rb_block_call(rb_ivar_get(self, rb_intern("@a")), rb_intern("each"), 0, 0, yield_i, Qnil); return ID2SYM(rb_intern("each_went_on")); }
static VALUE brk_i(RB_BLOCK_CALL_FUNC_ARGLIST(x, d)) { rb_ary_push(d, x); if (x == INT2FIX(2)) rb_iter_break_value(ID2SYM(rb_intern("broke"))); return Qnil; }
static VALUE f_find2(VALUE s, VALUE coll) { VALUE seen = rb_ary_new(); VALUE r = rb_block_call(coll, rb_intern("each"), 0, 0, brk_i, seen); return rb_assoc_new(r, seen); }
/* RARRAY_PTR / CONST_PTR in a loop */
static VALUE f_sum_ptr(VALUE s, VALUE a) { long n = 0; for (long i = 0; i < RARRAY_LEN(a); i++) n += FIX2LONG(RARRAY_CONST_PTR(a)[i]); return LONG2NUM(n); }
/* alloc */
static VALUE f_undef_alloc(VALUE s, VALUE k) { rb_undef_alloc_func(k); return k; }
static VALUE bad_alloc(VALUE k) { return rb_str_new_cstr("not one"); }
static VALUE f_bad_alloc(VALUE s, VALUE k) { rb_define_alloc_func(k, bad_alloc); return k; }
static const rb_data_type_t dt = { "rv", { 0, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE dalloc(VALUE k) { int *p; return TypedData_Make_Struct(k, int, &dt, p); }
static VALUE f_def_alloc(VALUE s, VALUE k) { rb_define_alloc_func(k, dalloc); return k; }
static VALUE f_wrap(VALUE s, VALUE k) { return dalloc(k); }
static VALUE f_get(VALUE s, VALUE o) { int *p; TypedData_Get_Struct(o, int, &dt, p); return INT2FIX((*p)++); }
/* strings */
static VALUE f_resize(VALUE s, VALUE str, VALUE n) { return rb_str_resize(str, NUM2LONG(n)); }
static VALUE f_expand(VALUE s, VALUE str, VALUE n) { rb_str_modify_expand(str, NUM2LONG(n)); return str; }
static VALUE f_setlen(VALUE s, VALUE str, VALUE n) { rb_str_modify(str); rb_str_set_len(str, NUM2LONG(n)); return str; }
static VALUE f_lock(VALUE s, VALUE str) { rb_str_locktmp(str); int st; rb_protect(rb_str_locktmp, str, &st); if (st) { VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); rb_str_unlocktmp(str); return rb_obj_class(e); } return Qnil; }
static VALUE f_append(VALUE s, VALUE a, VALUE b) { return rb_str_append(a, b); }
static VALUE f_plus(VALUE s, VALUE a, VALUE b) { return rb_str_plus(a, b); }
static VALUE f_substr(VALUE s, VALUE a, VALUE b, VALUE l) { return rb_str_substr(a, NUM2LONG(b), NUM2LONG(l)); }
static VALUE f_aset(VALUE s, VALUE h, VALUE k, VALUE v) { return rb_hash_aset(h, k, v); }
static VALUE f_aref(VALUE s, VALUE h, VALUE k) { return rb_hash_aref(h, k); }
static VALUE f_hdel(VALUE s, VALUE h, VALUE k) { return rb_hash_delete(h, k); }
static VALUE f_hclear(VALUE s, VALUE h) { return rb_hash_clear(h); }
static VALUE f_lookup(VALUE s, VALUE h, VALUE k) { return rb_hash_lookup(h, k); }
static VALUE f_ary_store(VALUE s, VALUE a, VALUE i, VALUE v) { rb_ary_store(a, NUM2LONG(i), v); return a; }
static VALUE f_ary_pop(VALUE s, VALUE a) { return rb_ary_pop(a); }
static VALUE f_ary_entry(VALUE s, VALUE a, VALUE i) { return rb_ary_entry(a, NUM2LONG(i)); }
static VALUE f_fmt(VALUE s, VALUE v) { VALUE r = rb_ary_new(); rb_ary_push(r, rb_sprintf("[%10"PRIsVALUE"]", v)); rb_ary_push(r, rb_sprintf("[%-10"PRIsVALUE"]", v)); rb_ary_push(r, rb_sprintf("[%.2"PRIsVALUE"]", v)); rb_ary_push(r, rb_sprintf("[%*"PRIsVALUE"]", 8, v)); rb_ary_push(r, rb_sprintf("[%5s|%c|%05d|%s]", "ab", 'x', 42, (char *)0)); return r; }
static VALUE f_long(VALUE s, VALUE v) { return LONG2NUM(NUM2LONG(v)); }
static VALUE f_ulong(VALUE s, VALUE v) { return ULONG2NUM(NUM2ULONG(v)); }
static VALUE f_uint(VALUE s, VALUE v) { return UINT2NUM(NUM2UINT(v)); }
static VALUE f_dbl(VALUE s, VALUE v) { return DBL2NUM(NUM2DBL(v)); }
static VALUE f_kwnull(VALUE s, VALUE h) { ID t[1]; t[0] = rb_intern("a"); return INT2FIX(rb_get_kwargs(h, t, 0, 1, NULL)); }
static VALUE f_pack(VALUE s, VALUE v) { long w = 0; int r = rb_integer_pack(v, &w, 1, 8, 0, INTEGER_PACK_NATIVE_BYTE_ORDER|INTEGER_PACK_LSWORD_FIRST|INTEGER_PACK_2COMP); return rb_ary_new_from_args(2, INT2FIX(r), LONG2NUM(w)); }
/* protect / jump */
static VALUE call0(VALUE p) { return rb_funcall(p, rb_intern("call"), 0); }
static VALUE f_state(VALUE s, VALUE p) { int st = 0; rb_protect(call0, p, &st); VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); return rb_ary_new_from_args(2, INT2FIX(st), st == 6 ? rb_obj_class(e) : Qnil); }
static VALUE f_prot_jump(VALUE s, VALUE p, VALUE q) { int st = 0; VALUE r = rb_protect(call0, p, &st); rb_funcall(q, rb_intern("call"), 0); if (st) rb_jump_tag(st); return r; }
static VALUE ens(VALUE q) { return rb_funcall(q, rb_intern("call"), 0); }
static VALUE f_ensure2(VALUE s, VALUE p, VALUE q) { return rb_ensure(call0, p, ens, q); }
static VALUE res(VALUE q, VALUE e) { return rb_funcall(q, rb_intern("call"), 1, e); }
static VALUE f_rescue(VALUE s, VALUE p, VALUE q) { return rb_rescue2(call0, p, res, q, rb_eStandardError, (VALUE)0); }
static VALUE f_errinfo(VALUE s) { return rb_errinfo(); }
static VALUE f_exc_raise(VALUE s, VALUE e) { rb_exc_raise(e); return Qnil; }
/* super */
static VALUE cs(int argc, VALUE *argv, VALUE self) { return rb_ary_new_from_args(2, ID2SYM(rb_frame_this_func()), rb_call_super(argc, argv)); }
static VALUE f_defsuper(VALUE s, VALUE k, VALUE name) { rb_define_method_id(k, SYM2ID(name), cs, -1); return k; }
static VALUE f_kwgiven(int argc, VALUE *argv, VALUE self) { return rb_ary_new_from_args(2, rb_keyword_given_p() ? Qtrue : Qfalse, INT2FIX(argc)); }
/* keep */
static VALUE kept_class;
static VALUE f_keep_sing(VALUE s) { VALUE o = rb_obj_alloc(rb_cObject); kept_class = rb_singleton_class(o); rb_gc_register_mark_object(kept_class); rb_define_method(kept_class, "zz", f_errinfo, 0); return Qnil; }
static VALUE f_kept(VALUE s) { return rb_funcall(kept_class, rb_intern("instance_methods"), 1, Qfalse); }
/* dfree with unregister */
struct reg { VALUE v; };
static int freed;
static void reg_free(void *p) { rb_gc_unregister_address(&((struct reg *)p)->v); xfree(p); freed++; }
static const rb_data_type_t regt = { "reg", { 0, reg_free, 0 }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static VALUE f_reg(VALUE s) { struct reg *r = ALLOC(struct reg); r->v = Qnil; rb_gc_register_address(&r->v); r->v = rb_str_new_cstr("kept"); return TypedData_Wrap_Struct(rb_cObject, &regt, r); }
static VALUE f_freed(VALUE s) { return INT2FIX(freed > 0); }
/* dmark over an array with its length */
struct arr { VALUE a; };
static void arr_mark(void *p) { VALUE a = ((struct arr *)p)->a; rb_gc_mark(a); for (long i = 0; i < RARRAY_LEN(a); i++) rb_gc_mark(rb_ary_entry(a, i)); }
static const rb_data_type_t arrt = { "arr", { arr_mark, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE f_arr(VALUE s, VALUE a) { struct arr *r = ALLOC(struct arr); r->a = a; return TypedData_Wrap_Struct(rb_cObject, &arrt, r); }
static VALUE f_idx(VALUE s, VALUE i) { return rb_ary_entry(rb_ary_new_from_args(2, INT2FIX(1), INT2FIX(2)), NUM2LONG(i)); }
static VALUE f_num2int_ivar(VALUE s, VALUE o) { rb_iv_set(o, "hidden", INT2FIX(1)); return rb_funcall(o, rb_intern("instance_variables"), 0); }
static VALUE f_blockproc_same(VALUE s) { return rb_block_proc() == rb_block_proc() ? Qtrue : Qfalse; }
static int hf(VALUE k, VALUE v, VALUE p) { rb_funcall(p, rb_intern("call"), 2, k, v); return ST_CONTINUE; }
static VALUE f_hforeach(VALUE s, VALUE h, VALUE p) { rb_hash_foreach(h, hf, p); return h; }

void Init_rv(void) {
  VALUE m = rb_define_module("RV");
  VALUE k = rb_define_class_under(m, "Coll", rb_cObject);
  rb_define_method(k, "each", coll_each, 0);
  DEF(rec, 2); DEF(find2, 1); DEF(sum_ptr, 1); DEF(undef_alloc, 1); DEF(bad_alloc, 1); DEF(def_alloc, 1); DEF(wrap, 1); DEF(get, 1);
  DEF(resize, 2); DEF(expand, 2); DEF(setlen, 2); DEF(lock, 1); DEF(append, 2); DEF(plus, 2); DEF(substr, 3); DEF(aset, 3); DEF(aref, 2); DEF(hdel, 2); DEF(hclear, 1); DEF(lookup, 2);
  DEF(ary_store, 3); DEF(ary_pop, 1); DEF(ary_entry, 2); DEF(fmt, 1); DEF(long, 1); DEF(ulong, 1); DEF(uint, 1); DEF(dbl, 1); DEF(kwnull, 1); DEF(pack, 1);
  DEF(state, 1); DEF(prot_jump, 2); DEF(ensure2, 2); DEF(rescue, 2); DEF(errinfo, 0); DEF(exc_raise, 1); DEF(defsuper, 2); DEF(kwgiven, -1); DEF(keep_sing, 0); DEF(kept, 0);
  DEF(reg, 0); DEF(freed, 0); DEF(arr, 1); DEF(idx, 1); DEF(num2int_ivar, 1); DEF(blockproc_same, 0); DEF(hforeach, 2);
}
