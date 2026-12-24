/* adv1.c: where VALUEs live across GC; exceptions through C; T_DATA. */
#include <ruby.h>
#include <ruby/st.h>
#include <unistd.h>
#define N 24
static int SC = 3000;
static void churn(void){ for (int i=0;i<SC;i++) { volatile VALUE s = rb_str_new("garbage garbage garbage garbage garbage", 20 + i%19); (void)s; } }
static void gc(int how, VALUE k){
  switch (how) {
  case 0: rb_gc_start(); break;
  case 1: churn(); break;
  case 2: rb_yield(k); break;
  case 3: rb_funcall(rb_mGC, rb_intern("start"), 0); break;
  case 4: { VALUE a = rb_ary_new(); for (int i=0;i<SC;i++) rb_ary_push(a, rb_sprintf("k%d", i)); RB_GC_GUARD(a); break; }
  }
}
static VALUE mk(int i, const char *tag){ return rb_sprintf("%s-%d-%d", tag, i, i*i); }

static VALUE p_local(VALUE self, VALUE how){
  int h = NUM2INT(how);
  VALUE a = mk(1,"a"), b = rb_ary_new_from_args(2, mk(2,"b"), mk(3,"b")), c = rb_hash_new(), d = rb_float_new(1e300*1.0000001), e = rb_ull2inum(~0ULL);
  rb_hash_aset(c, mk(4,"c"), mk(5,"c"));
  gc(h, a); gc(h, b);
  VALUE f = rb_ary_new(); rb_ary_push(f, a); gc(h, c); rb_ary_push(f, b); rb_ary_push(f, c); gc(h, d); rb_ary_push(f, d); rb_ary_push(f, e);
  return f;
}
static VALUE p_stackarr(VALUE self, VALUE how){
  int h = NUM2INT(how); VALUE v[N];
  for (int i=0;i<N;i++) { v[i] = mk(i,"st"); if (i%6==0) gc(h, v[i]); }
  gc(h, Qnil);
  return rb_ary_new_from_values(N, v);
}
static VALUE p_alloca(VALUE self, VALUE how, VALUE n){
  int h = NUM2INT(how); long m = NUM2LONG(n); VALUE *v = ALLOCA_N(VALUE, m);
  for (long i=0;i<m;i++) v[i] = mk((int)i,"al");
  gc(h, Qnil); gc(h, Qtrue);
  VALUE r = rb_ary_new(); for (long i=0;i<m;i++) rb_ary_push(r, v[i]);
  return r;
}
static VALUE p_allocv(VALUE self, VALUE how, VALUE n){
  int h = NUM2INT(how); long m = NUM2LONG(n); VALUE buf; VALUE *v = ALLOCV_N(VALUE, buf, m);
  for (long i=0;i<m;i++) v[i] = Qnil;
  for (long i=0;i<m;i++) { v[i] = mk((int)i,"av"); }
  gc(h, Qnil); gc(h, Qtrue);
  VALUE r = rb_ary_new(); for (long i=0;i<m;i++) rb_ary_push(r, v[i]);
  ALLOCV_END(buf); return r;
}
static VALUE gvar1, gvar2, *garr; static long garr_n;
static VALUE p_global(VALUE self, VALUE how){
  int h = NUM2INT(how);
  gvar1 = mk(1,"g1"); gvar2 = rb_ary_new_from_args(1, mk(2,"g2"));
  gc(h, Qnil);
  VALUE r = rb_ary_new_from_args(2, gvar1, gvar2);
  gvar1 = Qnil; gvar2 = Qfalse; gc(h, Qnil);
  return r;
}
static VALUE p_twice(VALUE self, VALUE how){  /* registered twice, unregistered once: still a root */
  static VALUE g; g = Qnil;
  rb_gc_register_address(&g); rb_gc_register_address(&g);
  g = mk(7,"tw"); rb_gc_unregister_address(&g); gc(NUM2INT(how), Qnil); gc(NUM2INT(how), Qnil);
  VALUE r = rb_str_dup(g); rb_gc_unregister_address(&g); g = Qnil; return r;
}
static VALUE p_malloc(VALUE self, VALUE how){
  int h = NUM2INT(how); garr_n = SC/6; garr = ALLOC_N(VALUE, garr_n);
  for (long i=0;i<garr_n;i++) { garr[i] = Qnil; rb_gc_register_address(&garr[i]); garr[i] = mk((int)i,"ml"); }
  gc(h, Qnil); gc(h, Qtrue);
  VALUE r = rb_ary_new(); for (long i=0;i<garr_n;i++) { rb_ary_push(r, garr[i]); }
  for (long i=garr_n-1;i>=0;i--) rb_gc_unregister_address(&garr[i]);
  xfree(garr); return r;
}
static VALUE p_hidden(VALUE self, VALUE how){
  VALUE keep = rb_obj_hide(rb_ary_new()); VALUE *raw = ALLOC_N(VALUE, (SC/10));
  for (int i=0;i<(SC/10);i++) { raw[i] = mk(i,"hd"); rb_ary_push(keep, raw[i]); }
  gc(NUM2INT(how), Qnil); gc(NUM2INT(how), Qnil);
  VALUE r = rb_ary_new(); for (int i=0;i<(SC/10);i++) rb_ary_push(r, raw[i]);
  RB_GC_GUARD(keep); xfree(raw); return r;
}
/* the only reference is in frames of C -> Ruby -> C, n deep */
static VALUE p_deep(VALUE self, VALUE n){
  long k = NUM2LONG(n); VALUE s = mk((int)k,"dp"), t = rb_ary_new_from_args(1, s);
  if (k == 0) { rb_gc_start(); churn(); return rb_ary_new(); }
  VALUE r = rb_funcall(self, rb_intern(k&1 ? "deep_rb" : "p_deep"), 1, LONG2FIX(k-1));
  rb_ary_push(r, s); rb_ary_push(r, rb_ary_entry(t, 0) == s ? Qtrue : Qfalse); return r;
}
typedef struct { VALUE a; long x; VALUE b; } pair_t;
static __attribute__((noinline)) VALUE by_value(pair_t p, int h){ gc(h, Qnil); gc(h, Qnil); return rb_ary_new_from_args(3, p.a, LONG2NUM(p.x), p.b); }
static VALUE p_structval(VALUE self, VALUE how){ pair_t p = { mk(1,"sv"), 42, mk(2,"sv") }; return by_value(p, NUM2INT(how)); }

/* ---- T_DATA */
static long n_alloc, n_free, n_mark; static int freed_during_gc = -1;
typedef struct { long magic; long n; VALUE *v; st_table *tbl; VALUE one; } holder;
static void h_mark(void *p){ holder *h = p; n_mark++; if (h->magic != 0x5151) { static const char m[]="BAD MAGIC in mark\n"; if (write(1,m,sizeof m-1)<0){} _exit(9);}
  rb_gc_mark_locations(h->v, h->v + h->n); rb_gc_mark(h->one); if (h->tbl) rb_mark_tbl(h->tbl); }
static void h_free(void *p){ holder *h = p; if (h->magic != 0x5151) { static const char m[]="DOUBLE FREE\n"; if (write(1,m,sizeof m-1)<0){} _exit(9);} h->magic = 0xdead; n_free++; freed_during_gc = rb_during_gc();
  xfree(h->v); if (h->tbl) st_free_table(h->tbl); xfree(h); }
static size_t h_size(const void *p){ const holder *h = p; return sizeof *h + h->n*sizeof(VALUE); }
static const rb_data_type_t h_type = { "holder", { h_mark, h_free, h_size }, 0, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static const rb_data_type_t h2_type = { "holder2", { h_mark, h_free, h_size }, &h_type, 0, RUBY_TYPED_FREE_IMMEDIATELY };
static const rb_data_type_t other_type = { "other", { 0, RUBY_DEFAULT_FREE, 0 }, 0, 0, 0 };
static VALUE h_alloc_t(VALUE k, const rb_data_type_t *ty){ holder *h; VALUE o = TypedData_Make_Struct(k, holder, ty, h); h->magic = 0x5151; h->one = Qnil; n_alloc++; return o; }
static VALUE h_alloc(VALUE k){ return h_alloc_t(k, &h_type); }
static VALUE h2_alloc(VALUE k){ return h_alloc_t(k, &h2_type); }
static holder *H(VALUE o){ holder *h; TypedData_Get_Struct(o, holder, &h_type, h); return h; }
static VALUE h_init(int argc, VALUE *argv, VALUE self){
  holder *h = H(self); VALUE n, tag; rb_scan_args(argc, argv, "11", &n, &tag); if (NIL_P(tag)) tag = rb_str_new_cstr("h");
  long m = NUM2LONG(n); VALUE *v = ALLOC_N(VALUE, m); for (long i=0;i<m;i++) v[i]=Qnil; h->v = v; h->n = m;
  for (long i=0;i<m;i++) h->v[i] = rb_sprintf("%"PRIsVALUE"%ld", tag, i);
  h->one = rb_ary_new_from_args(1, tag); return self; }
static VALUE h_init_copy(VALUE self, VALUE o){ if (self==o) return self; holder *a = H(self), *b = H(o); VALUE *v = ALLOC_N(VALUE, b->n);
  MEMCPY(v, b->v, VALUE, b->n); xfree(a->v); a->v = v; a->n = b->n; a->one = b->one; return self; }
static VALUE h_get(VALUE self){ holder *h = H(self); return rb_ary_new_from_args(2, rb_ary_new_from_values(h->n, h->v), h->one); }
static VALUE h_put(VALUE self, VALUE k, VALUE v){ holder *h = H(self); if (!h->tbl) h->tbl = st_init_numtable(); st_insert(h->tbl, FIX2LONG(k), v); return v; }
static VALUE h_at(VALUE self, VALUE k){ holder *h = H(self); st_data_t v; return h->tbl && st_lookup(h->tbl, FIX2LONG(k), &v) ? (VALUE)v : Qnil; }
static VALUE h_stats(VALUE self){ return rb_ary_new_from_args(4, LONG2NUM(n_alloc), LONG2NUM(n_free), LONG2NUM(n_mark), INT2FIX(freed_during_gc)); }
static VALUE x_other(VALUE self){ return TypedData_Wrap_Struct(rb_const_get(self, rb_intern("Other")), &other_type, ALLOC(long)); }
static VALUE x_null(VALUE self){ return TypedData_Wrap_Struct(rb_const_get(self, rb_intern("Other")), &other_type, 0); }
static VALUE x_getother(VALUE self, VALUE o){ long *p; TypedData_Get_Struct(o, long, &other_type, p); return p ? Qtrue : Qfalse; }
static VALUE x_kind(VALUE self, VALUE o){ return rb_ary_new_from_args(3, INT2FIX(rb_typeddata_is_kind_of(o,&h_type)), INT2FIX(rb_typeddata_is_kind_of(o,&h2_type)), INT2FIX(!!RB_TYPE_P(o,T_DATA))); }
static VALUE x_churn_data(VALUE self, VALUE n){ long m = NUM2LONG(n); VALUE k = rb_const_get(self, rb_intern("Holder")); for (long i=0;i<m;i++) h_alloc(k); return LONG2NUM(m); }
/* untyped data */
static long u_freed; static void u_free(void *p){ u_freed++; xfree(p); } static void u_mark(void *p){ rb_gc_mark(*(VALUE*)p); }
#ifndef Data_Make_Struct   /* CRuby 4.1 has no untyped data any more */
static const rb_data_type_t u_type = { "untyped", { u_mark, u_free, 0 }, 0, 0, 0 };
#define Data_Make_Struct(k,T,m,f,p) TypedData_Make_Struct(k,T,&u_type,p)
#define Data_Get_Struct(o,T,p) TypedData_Get_Struct(o,T,&u_type,p)
#endif
static VALUE x_untyped(VALUE self, VALUE v){ VALUE *p; VALUE o = Data_Make_Struct(rb_const_get(self, rb_intern("Other")), VALUE, u_mark, u_free, p); *p = v; return o; }
static VALUE x_untyped_get(VALUE self, VALUE o){ VALUE *p; Data_Get_Struct(o, VALUE, p); return *p; }
static VALUE x_untyped_freed(VALUE self){ return LONG2NUM(u_freed); }
__attribute__((destructor)) static void fin(void){ if (getenv("ADV_FIN")) { char b[99]; int n = snprintf(b,99,"fin: alloc %ld free %ld untyped %ld\n", n_alloc, n_free, u_freed); if (write(1,b,n)<0){} } }

/* ---- exceptions */
static VALUE lg; static void L(const char *s){ rb_ary_push(lg, rb_str_new_cstr(s)); }
static VALUE yy1(VALUE v){ return rb_yield(v); }
static VALUE en1(VALUE v){ L("ensure"); return Qnil; }
static VALUE en_raise(VALUE v){ L("ensure-raise"); rb_raise(rb_eRuntimeError, "from ensure"); }
static VALUE en_yield(VALUE v){ L("ensure-yield"); return rb_yield(ID2SYM(rb_intern("cleanup"))); }
static VALUE en_gc(VALUE v){ rb_gc_start(); churn(); rb_ary_push(lg, v); return Qnil; }
static VALUE (*const ens[])(VALUE) = { en1, en_raise, en_yield, en_gc };
struct ea { VALUE v; int e; };
static VALUE body_ens(VALUE p){ struct ea *a = (void*)p; return rb_ensure(yy1, a->v, ens[a->e], a->v); }
static VALUE log_take(void){ VALUE r = lg; lg = rb_ary_new(); return r; }
static VALUE errdesc(void){ VALUE e = rb_errinfo(); 
#ifndef GARUBY
  if (!NIL_P(e) && !FIXNUM_P(e) && RB_BUILTIN_TYPE(e) == T_IMEMO) return ID2SYM(rb_intern("jump"));
#endif
  return NIL_P(e) ? Qnil : rb_obj_is_kind_of(e, rb_eException) ? rb_ary_new_from_args(2, rb_obj_class(e), rb_funcall(e, rb_intern("message"), 0)) : ID2SYM(rb_intern("jump")); }
static VALUE e_nest(VALUE self, VALUE v, VALUE which, VALUE rethrow){
  struct ea a = { v, NUM2INT(which) }; int st = 0; VALUE r = rb_protect(body_ens, (VALUE)&a, &st); L(st ? "caught" : "fine");
  if (st) rb_ary_push(lg, errdesc());
  if (st && RTEST(rethrow)) rb_jump_tag(st);
  if (st) rb_set_errinfo(Qnil);
  return st ? ID2SYM(rb_intern("swallowed")) : r; }
static VALUE e_log(VALUE self){ return log_take(); }
static VALUE r2h(VALUE v, VALUE e){ L("rescued"); rb_ary_push(lg, rb_obj_class(e)); rb_ary_push(lg, rb_errinfo() == e ? Qtrue : Qfalse); if (v == Qtrue) rb_exc_raise(e); if (v == Qnil) rb_raise(rb_eKeyError, "other"); return e; }
static VALUE body_r2(VALUE v){ return rb_rescue2(yy1, v, r2h, v, rb_eArgError, rb_eIndexError, (VALUE)0); }
static VALUE e_rescue2(VALUE self, VALUE v){ int st; VALUE r = rb_protect(body_r2, v, &st); L(st ? "caught" : "fine"); if (st) rb_jump_tag(st); return rb_ary_new_from_args(2, r, errdesc()); }
static VALUE body_r1(VALUE v){ return rb_rescue(yy1, v, r2h, Qfalse); }
static VALUE e_rescue(VALUE self){ return body_r1(Qfalse); }
struct dn { long n; VALUE v; };
static VALUE deep_p(VALUE p){ struct dn *d = (void*)p; if (d->n == 0) return rb_yield(d->v); struct dn e = { d->n-1, d->v }; int st; VALUE r = d->n % 3 == 0 ? rb_ensure(deep_p,(VALUE)&e,en1,Qnil) : rb_protect(deep_p, (VALUE)&e, &st); if (d->n % 3 && st) rb_jump_tag(st); return r; }
static VALUE e_deep(VALUE self, VALUE n, VALUE v){ struct dn d = { NUM2LONG(n), v }; return deep_p((VALUE)&d); }
static VALUE e_many(VALUE self, VALUE n){ long m = NUM2LONG(n), c = 0; for (long i=0;i<m;i++) { int st; rb_protect(body_r1, Qfalse, &st); if (st) { c++; rb_set_errinfo(Qnil);} int s2; struct ea a = { LONG2FIX(i), 0 }; rb_protect(body_ens, (VALUE)&a, &s2); if (s2) { c++; rb_set_errinfo(Qnil);} if (i%100==0) log_take(); } log_take(); return LONG2NUM(c); }
static VALUE thr(VALUE t){ rb_throw_obj(t, rb_str_new_cstr("thrown")); }
static VALUE e_throw_ensure(VALUE self, VALUE t){ return rb_ensure(thr, t, en1, Qnil); }
static VALUE cbody(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ L("in catch"); return rb_yield(y); }
static VALUE e_catch(VALUE self, VALUE t){ return NIL_P(t) ? rb_catch_obj(rb_obj_alloc(rb_cObject), cbody, Qnil) : rb_catch_obj(t, cbody, Qnil); }
static VALUE bc_it(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ rb_ary_push(d, rb_ary_new_from_values(argc, argv)); if (y == INT2FIX(3)) rb_iter_break_value(rb_ary_new_from_args(1, y)); if (rb_block_given_p()) return rb_yield(y); if (!NIL_P(blockarg)) return rb_funcall(blockarg, rb_intern("call"), 1, y); return y; }
static VALUE e_block_call(VALUE self, VALUE o, VALUE m, VALUE args){ VALUE acc = rb_ary_new(); VALUE r = rb_block_call(o, SYM2ID(m), (int)RARRAY_LEN(args), RARRAY_CONST_PTR(args), bc_it, acc); return rb_ary_new_from_args(2, r, acc); }
static VALUE bc_nest(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ VALUE acc = rb_ary_new(); VALUE r = rb_block_call(rb_ary_new_from_args(3, INT2FIX(1), INT2FIX(3), INT2FIX(5)), rb_intern("each"), 0, 0, bc_it, acc); rb_ary_push(d, r); rb_ary_push(d, acc); if (y == INT2FIX(20)) rb_iter_break(); return y; }
static VALUE e_block_nest(VALUE self){ VALUE acc = rb_ary_new(); VALUE r = rb_block_call(rb_ary_new_from_args(3, INT2FIX(10), INT2FIX(20), INT2FIX(30)), rb_intern("each"), 0, 0, bc_nest, acc); return rb_ary_new_from_args(2, r, acc); }
static VALUE e_each(VALUE self, VALUE n){ for (long i=0;i<NUM2LONG(n);i++) rb_yield(LONG2NUM(i)); return self; }
static VALUE e_each_protect(VALUE self, VALUE n){ VALUE out = rb_ary_new(); for (long i=0;i<NUM2LONG(n);i++) { int st; VALUE r = rb_protect(yy1, LONG2NUM(i), &st); if (st) { rb_ary_push(out, errdesc()); rb_set_errinfo(Qnil); } else rb_ary_push(out, r); } return out; }
static VALUE e_errinfo(VALUE self){ return errdesc(); }
static VALUE evs(VALUE self, VALUE s){ int st; VALUE r = rb_eval_string_protect(StringValueCStr(s), &st); VALUE d = errdesc(); if (st) { rb_set_errinfo(Qnil); return rb_ary_new_from_args(2, ID2SYM(rb_intern("err")), d);} return r; }
static VALUE e_set_errinfo_bad(VALUE self){ rb_set_errinfo(INT2FIX(1)); return Qnil; }

void Init_adv1(void){
  if (getenv("ADV_SMALL")) SC = 60;
  VALUE m = rb_define_module("Adv1");
  gvar1 = gvar2 = Qnil; rb_gc_register_address(&gvar1); rb_global_variable(&gvar2); lg = rb_ary_new(); rb_gc_register_address(&lg);
#define F(n,a) rb_define_singleton_method(m, #n, n, a)
  F(p_local,1);F(p_stackarr,1);F(p_alloca,2);F(p_allocv,2);F(p_global,1);F(p_twice,1);F(p_malloc,1);F(p_hidden,1);F(p_deep,1);F(p_structval,1);
  F(x_other,0);F(x_null,0);F(x_getother,1);F(x_kind,1);F(x_churn_data,1);F(x_untyped,1);F(x_untyped_get,1);F(x_untyped_freed,0);
  F(e_nest,3);F(e_log,0);F(e_rescue2,1);F(e_rescue,0);F(e_deep,2);F(e_many,1);F(e_throw_ensure,1);F(e_catch,1);F(e_block_call,3);F(e_block_nest,0);F(e_each,1);F(e_each_protect,1);F(e_errinfo,0);F(evs,1);F(e_set_errinfo_bad,0);
  VALUE h = rb_define_class_under(m, "Holder", rb_cObject); rb_define_alloc_func(h, h_alloc);
  rb_define_method(h, "initialize", h_init, -1); rb_define_method(h, "initialize_copy", h_init_copy, 1); rb_define_method(h, "get", h_get, 0); rb_define_method(h, "put", h_put, 2); rb_define_method(h, "at", h_at, 1);
  rb_define_singleton_method(h, "stats", h_stats, 0);
  VALUE h2 = rb_define_class_under(m, "Holder2", h); rb_define_alloc_func(h2, h2_alloc);
  VALUE o = rb_define_class_under(m, "Other", rb_cObject); rb_undef_alloc_func(o);
}
