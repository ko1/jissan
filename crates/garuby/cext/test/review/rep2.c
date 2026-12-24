#include <ruby.h>
static VALUE sup(int argc, VALUE *argv, VALUE self){ return rb_call_super(argc, argv); }
static VALUE rtm(VALUE self, VALUE n, VALUE p){ VALUE a[2] = { n, p }; return rb_call_super(2, a); }
static VALUE body(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ return rb_current_receiver(); }
static VALUE pr(VALUE self){ return rb_proc_new(body, Qnil); }
static VALUE body2(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ return rb_call_super(1, &y); }
static VALUE pr2(VALUE self){ return rb_proc_new(body2, Qnil); }
static VALUE blk(VALUE self){ return rb_block_proc(); }
static VALUE bbrk(VALUE self){ rb_iter_break_value(INT2FIX(42)); }
static VALUE yb(VALUE self, VALUE o, VALUE m){ return rb_block_call(o, SYM2ID(m), 0, 0, rb_yield_block, 0); }
static VALUE esz(VALUE o, VALUE a, VALUE e){ return INT2FIX(9); }
static VALUE ea(VALUE self){ RETURN_SIZED_ENUMERATOR(self, 0, 0, esz); return rb_yield(INT2FIX(1)); }
static VALUE push(VALUE self, VALUE a, VALUE b){ return rb_ary_push(a, b); } static VALUE pop(VALUE self, VALUE a){ return rb_ary_pop(a); } static VALUE app(VALUE self, VALUE a, VALUE b){ return rb_str_append(a, b); } static VALUE aset(VALUE self, VALUE h, VALUE k, VALUE v){ rb_hash_aset(h,k,v); return h; } static VALUE aref(VALUE self, VALUE h, VALUE k){ return rb_hash_aref(h,k); }
static VALUE und(VALUE self, VALUE k){ rb_undef(k, rb_intern("nono")); return Qtrue; }
static VALUE anyint(VALUE self){ static const rb_data_type_t t = {"MyI",{0},0,0,0}; VALUE k = rb_define_class_under(self, "MyI", rb_cInteger); return TypedData_Wrap_Struct(k, &t, 0); }
static VALUE inc(VALUE self, VALUE k, VALUE m){ rb_include_module(k, m); return Qtrue; }
static VALUE frz(VALUE self, VALUE o){ rb_error_frozen_object(o); }
static VALUE setinfo(VALUE self){ rb_set_errinfo(INT2FIX(1)); return Qnil; }
static VALUE neg(VALUE self, VALUE s){ rb_str_modify_expand(s, -1); return Qtrue; }
static VALUE sget(VALUE self, VALUE s, VALUE i){ return RSTRUCT_GET(s, FIX2INT(i)); }
static VALUE bignc(VALUE self, VALUE v){ return INT2FIX(NUM2CHR(v)); }
static VALUE c2i(VALUE self, VALUE s, VALUE b){ return rb_cstr_to_inum(StringValueCStr(s), 10, RTEST(b)); }
static VALUE drop(VALUE self, VALUE s, VALUE n){ return rb_str_drop_bytes(s, NUM2LONG(n)); }
void Init_rep2(void){ VALUE m = rb_define_module("Rep2"); VALUE s = rb_define_module_under(m, "Sup"); rb_define_method(s,"greet",sup,-1); VALUE r = rb_define_module_under(m, "Rtm"); rb_define_method(r,"respond_to_missing?",rtm,2);
#define F(n,a) rb_define_singleton_method(m,#n,n,a)
F(pr,0);F(pr2,0);F(blk,0);F(bbrk,0);F(yb,2);F(ea,0);F(push,2);F(pop,1);F(app,2);F(aset,3);F(aref,2);F(und,1);F(anyint,0);F(inc,2);F(frz,1);F(setinfo,0);F(neg,1);F(sget,2);F(bignc,1);F(c2i,2);F(drop,2); }
