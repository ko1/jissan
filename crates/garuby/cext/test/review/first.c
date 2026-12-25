/* The first call of a Ruby method comes from C: its body is compiled then (docs/lazy-compile.md). */
#include <ruby.h>

static VALUE call(int c, VALUE *v, VALUE self) { return rb_funcallv(v[0], rb_sym2id(v[1]), c - 2, v + 2); }
static VALUE callkw(int c, VALUE *v, VALUE self) { return rb_funcallv_kw(v[0], rb_sym2id(v[1]), c - 2, v + 2, RB_PASS_KEYWORDS); }
static VALUE callpub(int c, VALUE *v, VALUE self) { return rb_funcallv_public(v[0], rb_sym2id(v[1]), c - 2, v + 2); }
static VALUE callblk(int c, VALUE *v, VALUE self) { return rb_funcall_passing_block(v[0], rb_sym2id(v[1]), c - 2, v + 2); }
static VALUE check(int c, VALUE *v, VALUE self) { const VALUE r = rb_check_funcall(v[0], rb_sym2id(v[1]), c - 2, v + 2); return r == Qundef ? ID2SYM(rb_intern("none")) : r; }
static VALUE add(RB_BLOCK_CALL_FUNC_ARGLIST(y, sum)) { rb_ary_push(sum, y); return y; }
static VALUE each(VALUE self, VALUE o) { const VALUE a = rb_ary_new(); rb_block_call(o, rb_intern("each"), 0, NULL, add, a); return a; }
static VALUE make(int c, VALUE *v, VALUE self) { return rb_class_new_instance(c - 1, v + 1, v[0]); }
static VALUE conv(VALUE self, VALUE o) { return rb_ary_new_from_args(3, rb_obj_as_string(o), rb_inspect(o), rb_equal(o, INT2FIX(1))); }
static VALUE conv2(VALUE self, VALUE o) { return rb_ary_new_from_args(3, INT2FIX(NUM2INT(o)), rb_str_to_str(o), rb_ary_to_ary(o)); }
static VALUE sup(int c, VALUE *v, VALUE self) { return rb_ary_new_from_args(2, ID2SYM(rb_intern("c")), rb_call_super(c, v)); }
static VALUE body(VALUE o) { return rb_funcall(o, rb_intern("body"), 0); }
static VALUE after(VALUE o) { return rb_funcall(o, rb_intern("after"), 0); }
static VALUE resc(VALUE o, VALUE e) { return rb_funcall(o, rb_intern("resc"), 1, e); }
static VALUE ens(VALUE self, VALUE o) { return rb_ensure(body, o, after, o); }
static VALUE res(VALUE self, VALUE o) { return rb_rescue(body, o, resc, o); }
static VALUE aset(VALUE self, VALUE h, VALUE k) { rb_hash_aset(h, k, INT2FIX(1)); return rb_hash_aref(h, k); }
static VALUE pass(VALUE self, VALUE x) { return rb_yield(x); }

void
Init_first(void)
{
    const VALUE m = rb_define_module("First"), k = rb_define_module_under(m, "Sup");
#define D(n, a) rb_define_module_function(m, #n, n, a)
    D(call, -1); D(callkw, -1); D(callpub, -1); D(callblk, -1); D(check, -1); D(each, 1); D(make, -1); D(conv, 1); D(conv2, 1); D(ens, 1); D(res, 1); D(aset, 2); D(pass, 1);
    rb_define_method(k, "go", sup, -1);
}
