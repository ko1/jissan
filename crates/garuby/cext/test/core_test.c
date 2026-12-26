/* Methods in C that Ruby's core calls or that stand in place of its own (docs/cext.md 5). */
#include <errno.h>
#include <poll.h>
#include <time.h>
#include <ruby.h>

struct key { long n; };
static const rb_data_type_t key_type = { "core_test/key", { NULL, RUBY_DEFAULT_FREE, }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static VALUE key_alloc(VALUE k) { struct key *p; return TypedData_Make_Struct(k, struct key, &key_type, p); }
static struct key *key(VALUE v) { struct key *p; TypedData_Get_Struct(v, struct key, &key_type, p); return p; }
static VALUE key_init(VALUE self, VALUE n) { key(self)->n = NUM2LONG(n); return self; }
static VALUE key_copy(VALUE self, VALUE from) { key(self)->n = key(from)->n + 100; return self; }
static VALUE key_n(VALUE self) { return LONG2NUM(key(self)->n); }
static VALUE key_hash(VALUE self) { return LONG2NUM(key(self)->n % 3); }
static VALUE key_eql(VALUE self, VALUE o) { return RTEST(rb_obj_is_kind_of(o, rb_obj_class(self))) && key(self)->n == key(o)->n ? Qtrue : Qfalse; }
static VALUE key_cmp(VALUE self, VALUE o) { return LONG2NUM((key(self)->n > key(o)->n) - (key(self)->n < key(o)->n)); }
static VALUE key_to_s(VALUE self) { return rb_sprintf("key%ld", key(self)->n); }
static VALUE key_inspect(VALUE self) { return rb_sprintf("#<key %ld>", key(self)->n); }
static VALUE key_to_ary(VALUE self) { return rb_ary_new_from_args(2, key_n(self), Qnil); }
static VALUE key_to_str(VALUE self) { return key_to_s(self); }
static VALUE key_to_proc(VALUE self) { return rb_eval_string("proc { |x| x.to_s * 2 }"); }
static VALUE key_each(VALUE self) { for (long i = 0; i < key(self)->n; i++) rb_yield(LONG2FIX(i)); return self; }
static VALUE key_coerce(VALUE self, VALUE o) { return rb_ary_new_from_args(2, o, key_n(self)); }
static VALUE key_succ(VALUE self) { VALUE n = LONG2NUM(key(self)->n + 1); return rb_class_new_instance(1, &n, rb_obj_class(self)); }
static VALUE key_missing(int argc, VALUE *argv, VALUE self) { return rb_ary_new_from_args(2, argv[0], INT2FIX(argc)); }
static VALUE key_respond(VALUE self, VALUE name, VALUE priv) { return name == ID2SYM(rb_intern("ghost")) ? Qtrue : Qfalse; }
static VALUE const_missing(VALUE self, VALUE name) { return rb_sprintf("no %"PRIsVALUE, name); }
static VALUE write_(VALUE self, VALUE s) { rb_ivar_set(self, rb_intern("@w"), rb_str_plus(rb_obj_as_string(rb_ivar_get(self, rb_intern("@w"))), s)); return INT2FIX(1); }

/* in place of the core's own */
static VALUE int_plus(VALUE self, VALUE o) { return rb_sprintf("plus(%ld,%ld)", NUM2LONG(self), NUM2LONG(o)); }
static VALUE ary_size(VALUE self) { return INT2FIX(-1); }
static VALUE ary_aref(int argc, VALUE *argv, VALUE self) { return rb_call_super(argc, argv); }
static VALUE str_upcase(int argc, VALUE *argv, VALUE self) { rb_raise(rb_eRuntimeError, "no upcase"); return Qnil; }
static VALUE t_override(VALUE self)
{
    rb_define_method(rb_cInteger, "+", int_plus, 1);
    rb_define_method(rb_cArray, "size", ary_size, 0);
    rb_define_method(rb_cString, "upcase", str_upcase, -1);
    return Qnil;
}

/* the errno of a wait in C while another Thread computes: 0, no signal of the VM's own ends it */
static VALUE
t_nap(VALUE self, VALUE how, VALUE ms)
{
    const struct timespec ts = { 0, NUM2INT(ms) * 1000000L };
    errno = 0;
    if (FIX2INT(how) == 0) nanosleep(&ts, NULL); else poll(NULL, 0, NUM2INT(ms));
    return INT2FIX(errno);
}

static VALUE
thread_body(void *p)
{
    VALUE a = (VALUE)p;
    rb_thread_wait_for((struct timeval){ 0, 2000 });
    return rb_ary_push(a, rb_mutex_locked_p(rb_ary_entry(a, 0)));
}

static VALUE
t_threads(VALUE self)
{
    VALUE m = rb_mutex_new(), a = rb_ary_new_from_args(1, m), r = rb_ary_new();
    rb_mutex_lock(m);
    VALUE t = rb_thread_create(thread_body, (void *)a);
    rb_ary_push(r, rb_mutex_trylock(m));
    rb_funcall(t, rb_intern("join"), 0);
    rb_ary_push(r, rb_ary_entry(a, 1));
    rb_mutex_sleep(m, rb_float_new(0.001));
    rb_mutex_unlock(m);
    rb_ary_push(r, rb_mutex_locked_p(m));
    rb_ary_push(r, rb_mutex_trylock(m));
    RB_GC_GUARD(a);
    return r;
}

void
Init_cext_core_test(void)
{
    const VALUE k = rb_define_class("CKey", rb_cObject), m = rb_define_module("CCore");
    rb_define_alloc_func(k, key_alloc);
    rb_include_module(k, rb_mComparable);
    rb_include_module(k, rb_mEnumerable);
    rb_define_method(k, "initialize", key_init, 1);
    rb_define_method(k, "initialize_copy", key_copy, 1);
    rb_define_method(k, "n", key_n, 0);
    rb_define_method(k, "hash", key_hash, 0);
    rb_define_method(k, "eql?", key_eql, 1);
    rb_define_method(k, "<=>", key_cmp, 1);
    rb_define_method(k, "to_s", key_to_s, 0);
    rb_define_method(k, "inspect", key_inspect, 0);
    rb_define_method(k, "to_str", key_to_str, 0);
    rb_define_method(k, "to_proc", key_to_proc, 0);
    rb_define_method(k, "each", key_each, 0);
    rb_define_method(k, "coerce", key_coerce, 1);
    rb_define_method(k, "succ", key_succ, 0);
    rb_define_method(k, "method_missing", key_missing, -1);
    rb_define_method(k, "respond_to_missing?", key_respond, 2);
    const VALUE a = rb_define_class("CPair", k);
    rb_define_method(a, "to_ary", key_to_ary, 0);
    rb_define_singleton_method(m, "const_missing", const_missing, 1);
    rb_define_singleton_method(m, "threads", t_threads, 0);
    rb_define_singleton_method(m, "nap", t_nap, 2);
    rb_define_singleton_method(m, "override", t_override, 0);
    rb_define_method(rb_define_class("CWriter", rb_cObject), "write", write_, 1);
    rb_define_method(rb_define_class("CArray", rb_cArray), "[]", ary_aref, -1);
}
