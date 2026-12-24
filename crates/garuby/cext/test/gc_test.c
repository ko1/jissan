/* What only C holds across collections, and what happens to it after (docs/cext.md 1, 2). */
#include <ruby.h>

static VALUE m;
static VALUE str(long i) { return rb_sprintf("s%ld", i); }
static void churn(void) { for (int i = 0; i < 200; i++) rb_ary_new_from_args(1, rb_str_new_cstr("garbage")); rb_gc(); }

/* locals: of this function, and of one that waits for a callback */
static VALUE t_locals(VALUE self)
{
    VALUE a = str(1), b = str(2), c = str(3), d = str(4), e = str(5), f = str(6), g = str(7), h = str(8);
    churn();
    return rb_ary_new_from_args(8, a, b, c, d, e, f, g, h);
}
static VALUE t_array_on_stack(VALUE self)
{
    VALUE v[100];
    for (int i = 0; i < 100; i++) v[i] = str(i);
    churn();
    return rb_ary_join(rb_ary_new_from_values(100, v), rb_str_new_cstr(","));
}
struct both { VALUE a, b; };
static VALUE body(VALUE p) { churn(); rb_yield(((struct both *)p)->a); churn(); return ((struct both *)p)->a; }
static VALUE after(VALUE p) { churn(); return ((struct both *)p)->b; }
static VALUE t_ensure(VALUE self) { struct both x = { str(1), str(2) }; const VALUE r = rb_ensure(body, (VALUE)&x, after, (VALUE)&x); return rb_ary_new_from_args(3, r, x.a, x.b); }
static VALUE handler(VALUE p, VALUE e) { churn(); return rb_ary_new_from_args(3, ((struct both *)p)->a, ((struct both *)p)->b, rb_funcall(e, rb_intern("message"), 0)); }
static VALUE t_rescue(VALUE self) { struct both x = { str(3), str(4) }; return rb_rescue(body, (VALUE)&x, handler, (VALUE)&x); }
static VALUE t_protect(VALUE self)
{
    struct both x = { str(5), str(6) };
    int state;
    VALUE own = str(7);
    rb_protect(body, (VALUE)&x, &state);
    churn();
    if (state) { const VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); return rb_ary_new_from_args(4, own, x.a, x.b, e); }
    return own;
}
/* `$!` as rb_protect left it: is it seen after the method? */
static VALUE raise_it(VALUE a) { rb_raise(rb_eIndexError, "left"); return a; }
static VALUE t_leave_errinfo(VALUE self) { int state; rb_protect(raise_it, Qnil, &state); return rb_obj_class(rb_errinfo()); }
static VALUE block(RB_BLOCK_CALL_FUNC_ARGLIST(y, data)) { VALUE own = str(9); churn(); rb_ary_push(data, rb_ary_new_from_args(2, y, own)); return own; }
static VALUE t_block(VALUE self, VALUE list) { VALUE log = rb_ary_new(); VALUE r = rb_block_call(list, rb_intern("map"), 0, NULL, block, log); return rb_ary_new_from_args(2, r, log); }
static int each(VALUE k, VALUE v, VALUE acc) { VALUE own = rb_sprintf("%"PRIsVALUE"=%"PRIsVALUE, k, v); churn(); rb_ary_push(acc, own); return ST_CONTINUE; }
static VALUE t_foreach(VALUE self, VALUE h) { VALUE acc = rb_ary_new(); rb_hash_foreach(h, each, acc); return acc; }
static int each_raise(VALUE k, VALUE v, VALUE acc) { churn(); rb_raise(rb_eKeyError, "at %"PRIsVALUE, k); return ST_CONTINUE; }
static VALUE t_foreach_raise(VALUE self, VALUE h) { rb_hash_foreach(h, each_raise, Qnil); return Qnil; }
static VALUE t_tmp(VALUE self)
{
    VALUE store;
    VALUE *const p = ALLOCV_N(VALUE, store, 50);
    for (int i = 0; i < 50; i++) p[i] = str(i);
    churn();
    const VALUE r = rb_ary_new_from_values(50, p);
    ALLOCV_END(store);
    return rb_funcall(r, rb_intern("last"), 0);
}
/* RARRAY_CONST_PTR across collections */
static VALUE t_elements(VALUE self)
{
    VALUE a = rb_ary_new();
    for (int i = 0; i < 20; i++) rb_ary_push(a, str(i));
    const VALUE *const p = RARRAY_CONST_PTR(a);
    churn();
    const VALUE r = rb_ary_join(rb_ary_new_from_values(20, p), rb_str_new_cstr(" "));
    RB_GC_GUARD(a);
    return r;
}
/* a pinned String that grows, shrinks, and is changed by Ruby in between */
static VALUE t_pinned(VALUE self)
{
    VALUE s = rb_str_new_cstr("abc"), out = rb_ary_new();
    char *p = RSTRING_PTR(s);
    churn();
    rb_str_modify(s);
    p = RSTRING_PTR(s);
    p[0] = 'A';
    rb_ary_push(out, rb_str_dup(s));
    rb_funcall(s, rb_intern("<<"), 1, rb_str_new_cstr("defghijklmnopqrstuvwxyz"));
    churn();
    p = RSTRING_PTR(s);
    rb_ary_push(out, LONG2NUM((long)strlen(p)));
    rb_str_cat(s, p, 5);                     /* its own bytes */
    rb_str_resize(s, 6000);
    rb_str_modify(s);
    memset(RSTRING_PTR(s) + 10, 'x', 5990);
    churn();
    rb_ary_push(out, rb_str_substr(s, 0, 12));
    rb_str_modify(s);
    rb_str_set_len(s, 4);
    rb_ary_push(out, s);
    rb_ary_push(out, LONG2NUM((long)strlen(RSTRING_PTR(s))));
    return out;
}

/* a struct: marked, and a chain of them through C only */
struct node { VALUE next, name; };
static long freed;
static void node_mark(void *p) { rb_gc_mark(((struct node *)p)->next); rb_gc_mark(((struct node *)p)->name); }
static void node_free(void *p) { freed++; xfree(p); }
static const rb_data_type_t node_type = { "gc_test/node", { node_mark, node_free, }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static VALUE node_new(VALUE next, long i)
{
    struct node *n;
    VALUE o = TypedData_Make_Struct(rb_const_get(m, rb_intern("Node")), struct node, &node_type, n);
    n->next = next;
    n->name = Qnil;
    n->name = str(i);
    return o;
}
static VALUE t_chain(VALUE self, VALUE n) { VALUE at = Qnil; for (long i = 0; i < NUM2LONG(n); i++) at = node_new(at, i); return at; }
static VALUE t_chain_names(VALUE self, VALUE at)
{
    VALUE a = rb_ary_new();
    while (!NIL_P(at)) { struct node *n; TypedData_Get_Struct(at, struct node, &node_type, n); rb_ary_push(a, n->name); at = n->next; }
    return a;
}
static VALUE t_freed(VALUE self) { return LONG2NUM(freed); }

/* handles and object_id, hashes by identity, dup */
static VALUE t_same(VALUE self, VALUE a, VALUE b) { return a == b ? Qtrue : Qfalse; }
static VALUE t_self(VALUE self, VALUE a) { return a; }

/* one long call that drops what it makes: the memory must not grow with it */
static VALUE t_long(VALUE self, VALUE n) { long len = 0; for (long i = 0; i < NUM2LONG(n); i++) len += RSTRING_LEN(rb_str_new("0123456789", 10)); return LONG2NUM(len); }
static VALUE t_args15(VALUE self, VALUE a, VALUE b, VALUE c, VALUE d, VALUE e, VALUE f, VALUE g, VALUE h, VALUE i, VALUE j, VALUE k, VALUE l, VALUE m_, VALUE n, VALUE o)
{
    churn();
    return rb_ary_new_from_args(15, o, n, m_, l, k, j, i, h, g, f, e, d, c, b, a);
}
static VALUE t_raise_deep(VALUE self, VALUE n)
{
    VALUE own = str(NUM2LONG(n));
    if (n == INT2FIX(0)) rb_raise(rb_eRuntimeError, "deep %"PRIsVALUE, own);
    rb_yield(LONG2FIX(FIX2LONG(n) - 1));
    return own;
}

void
Init_cext_gc_test(void)
{
    m = rb_define_module("CextGCTest");
    rb_undef_alloc_func(rb_define_class_under(m, "Node", rb_cObject));
    rb_define_module_function(m, "locals", t_locals, 0);
    rb_define_module_function(m, "array_on_stack", t_array_on_stack, 0);
    rb_define_module_function(m, "ensure", t_ensure, 0);
    rb_define_module_function(m, "rescue", t_rescue, 0);
    rb_define_module_function(m, "protect", t_protect, 0);
    rb_define_module_function(m, "leave_errinfo", t_leave_errinfo, 0);
    rb_define_module_function(m, "block", t_block, 1);
    rb_define_module_function(m, "foreach", t_foreach, 1);
    rb_define_module_function(m, "foreach_raise", t_foreach_raise, 1);
    rb_define_module_function(m, "tmp", t_tmp, 0);
    rb_define_module_function(m, "elements", t_elements, 0);
    rb_define_module_function(m, "pinned", t_pinned, 0);
    rb_define_module_function(m, "chain", t_chain, 1);
    rb_define_module_function(m, "chain_names", t_chain_names, 1);
    rb_define_module_function(m, "freed", t_freed, 0);
    rb_define_module_function(m, "same", t_same, 2);
    rb_define_module_function(m, "itself_of", t_self, 1);
    rb_define_module_function(m, "long", t_long, 1);
    rb_define_module_function(m, "args15", t_args15, 15);
    rb_define_module_function(m, "raise_deep", t_raise_deep, 1);
}
