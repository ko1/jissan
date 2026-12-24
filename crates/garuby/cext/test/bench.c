/* The cost of a call into C and of the usual functions: cext/test/bench.rb counts instructions. */
#include <ruby.h>
static VALUE nop0(VALUE self) { return Qnil; }
static VALUE nop1(VALUE self, VALUE a) { return a; }
static VALUE nopv(int argc, VALUE *argv, VALUE self) { return Qnil; }
static VALUE len(VALUE self, VALUE s) { return LONG2FIX(RSTRING_LEN(s)); }
static VALUE ptr(VALUE self, VALUE s) { return INT2FIX(RSTRING_PTR(s)[0]); }
static VALUE new_str(VALUE self) { return rb_str_new("0123456789", 10); }
static VALUE call(VALUE self, VALUE o) { static ID id; if (!id) id = rb_intern("foo"); return rb_funcallv(o, id, 0, NULL); }
static VALUE yield1(VALUE self, VALUE a) { return rb_yield(a); }
static VALUE sum(VALUE self, VALUE a) { long n = 0; for (long i = 0; i < RARRAY_LEN(a); i++) n += FIX2LONG(RARRAY_AREF(a, i)); return LONG2FIX(n); }
struct s { long n; };
static const rb_data_type_t type = { "bench", { NULL, RUBY_DEFAULT_FREE, }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static VALUE alloc(VALUE k) { struct s *p; return TypedData_Make_Struct(k, struct s, &type, p); }
static VALUE incr(VALUE self) { struct s *p; TypedData_Get_Struct(self, struct s, &type, p); p->n++; return Qnil; }
void Init_cext_bench(void)
{
    VALUE k = rb_define_class("CextBench", rb_cObject);
    rb_define_alloc_func(k, alloc);
    rb_define_method(k, "nop0", nop0, 0); rb_define_method(k, "nop1", nop1, 1); rb_define_method(k, "nopv", nopv, -1);
    rb_define_method(k, "len", len, 1); rb_define_method(k, "ptr", ptr, 1); rb_define_method(k, "new_str", new_str, 0);
    rb_define_method(k, "call", call, 1); rb_define_method(k, "yield1", yield1, 1); rb_define_method(k, "sum", sum, 1);
    rb_define_method(k, "incr", incr, 0);
}
