/* adv2.c: the breadth of the API: String, Array, Hash, Struct, numbers, constants, sprintf ... */
#include <ruby.h>
#include <ruby/st.h>
#include <ruby/encoding.h>
#include <ruby/util.h>
#include <float.h>
VALUE rb_hash_has_key(VALUE, VALUE); VALUE rb_hash_keys(VALUE);
#include <math.h>
#define M(name) static VALUE name(int argc, VALUE *argv, VALUE self)
#define A(i) ((i) < argc ? argv[i] : Qnil)
#define L(i) NUM2LONG(A(i))
#define S(i) StringValueCStr(argv[i])
#define SYM(s) ID2SYM(rb_intern(s))
#define LIST(...) rb_ary_new_from_args((int)(sizeof((VALUE[]){__VA_ARGS__})/sizeof(VALUE)), __VA_ARGS__)
#define B(x) ((x) ? Qtrue : Qfalse)
static void churn(int n){ if (getenv("ADV_SMALL")) n = 40;  for (int i=0;i<n;i++) { volatile VALUE s = rb_str_new("garbage garbage garbage garbage garbage", 20 + i%19); (void)s; } }
/* ---- String */
M(s_write){ VALUE s = argv[0]; rb_str_modify(s); char *p = RSTRING_PTR(s); if (RSTRING_LEN(s)) p[L(1)] = 'X'; return s; }
M(s_hold){ VALUE s = argv[0]; char *p = RSTRING_PTR(s); long n = RSTRING_LEN(s); rb_gc_start(); churn(4000); rb_gc_start(); VALUE r = B(p == RSTRING_PTR(s)); VALUE t = rb_str_new(p, n); RB_GC_GUARD(s); return LIST(r, t); }
M(s_yield_reread){ VALUE s = argv[0]; char *p = RSTRING_PTR(s); (void)p; rb_yield(s); return LIST(rb_str_new(RSTRING_PTR(s), RSTRING_LEN(s)), LONG2NUM(RSTRING_LEN(s)), INT2FIX((unsigned char)RSTRING_PTR(s)[RSTRING_LEN(s)])); }
M(s_catmany){ VALUE s = rb_str_new(0,0); long n = L(0); for (long i=0;i<n;i++) { char b[32]; int k = snprintf(b,32,"%ld,",i); rb_str_cat(s,b,k); if (i%1000==0) rb_gc_start(); } return s; }
M(s_catself){ VALUE s = argv[0]; for (int i=0;i<L(1);i++) rb_str_cat(s, RSTRING_PTR(s), RSTRING_LEN(s)); return s; }
M(s_appself){ VALUE s = argv[0]; for (int i=0;i<L(1);i++) rb_str_append(s, s); return s; }
M(s_setlen){ VALUE s = argv[0]; rb_str_modify(s); rb_str_set_len(s, L(1)); return LIST(s, INT2FIX(RSTRING_PTR(s)[RSTRING_LEN(s)])); }
M(s_expand){ VALUE s = argv[0]; long n = L(1), o = RSTRING_LEN(s); rb_str_modify_expand(s, n); if (n < 0) return SYM("no_error"); memset(RSTRING_PTR(s)+o, 'e', n); rb_str_set_len(s, o+n); return s; }
M(s_resize){ VALUE s = argv[0]; long o = RSTRING_LEN(s), n = L(1); VALUE r = rb_str_resize(s, n); if (n > o) memset(RSTRING_PTR(s)+o, '.', n-o); return LIST(s, B(r==s)); }
static const char stat_[] = "static \xe3\x81\x82 text";
M(s_static){ VALUE a = rb_str_new_static(stat_, sizeof stat_-1), b = rb_utf8_str_new_static(stat_, sizeof stat_-1), c = rb_enc_str_new_static(stat_, 6, rb_usascii_encoding()); return LIST(b, INT2FIX(RSTRING_LEN(a)), c, B(OBJ_FROZEN(b))); }
M(s_cstr){ return rb_str_new_cstr(StringValueCStr(argv[0])); }
M(s_vptr){ VALUE v = argv[0]; char *p = StringValuePtr(v); return rb_str_new(p, RSTRING_LEN(v)); }
M(s_modify){ rb_str_modify(argv[0]); return argv[0]; }
M(s_checkfrozen){ rb_check_frozen(argv[0]); return Qtrue; }
M(s_lock){ rb_str_locktmp(argv[0]); int st; VALUE r = rb_protect(rb_yield, argv[0], &st); rb_str_unlocktmp(argv[0]); if (st) rb_jump_tag(st); return r; }
M(s_drop){ return rb_str_drop_bytes(argv[0], L(1)); }
M(s_sub){ return LIST(rb_str_substr(argv[0], L(1), L(2)), rb_str_subseq(argv[0], 0, 1)); }
M(s_ops){ VALUE s = argv[0], t = argv[1]; return LIST(rb_str_plus(s,t), rb_str_times(s,INT2FIX(3)), rb_str_length(s), INT2FIX(rb_str_cmp(s,t)), rb_str_equal(s,t), rb_str_inspect(s), rb_str_split(s, ","), rb_str_intern(s), rb_str_concat(rb_str_dup(s), INT2FIX(0x3042)), rb_str_to_str(s), rb_str_replace(rb_str_new_cstr("old"), t), rb_str_new_frozen(s), rb_str_new_shared(s), rb_str_resurrect(s)); }
M(s_num){ const char *p = S(0); int b = NUM2INT(A(1)), bad = RTEST(A(2)); return rb_cstr_to_inum(p, b, bad); }
M(s_num2){ return rb_str_to_inum(argv[0], NUM2INT(A(1)), RTEST(A(2))); }
M(s_dbl){ return rb_float_new(rb_str_to_dbl(argv[0], RTEST(A(1)))); }
M(s_cdbl){ return rb_float_new(rb_cstr_to_dbl(S(0), RTEST(A(1)))); }
M(s_format){ return rb_str_format(argc-1, argv+1, argv[0]); }
M(s_catf){ VALUE s = argv[0]; rb_str_catf(s, "<%d|%s|%"PRIsVALUE">", 5, "five", argv[1]); return s; }
M(s_tmp){ VALUE s = rb_str_tmp_new(5); memcpy(RSTRING_PTR(s), "tmp!!", 5); return rb_str_new(RSTRING_PTR(s), RSTRING_LEN(s)); }
M(s_buf){ VALUE s = rb_str_buf_new(1000); long c = rb_str_capacity(s); rb_str_buf_cat(s, "ab", 2); rb_str_buf_append(s, argv[0]); rb_str_cat_cstr(s, "zz"); rb_enc_str_buf_cat(s, "\xe3\x81\x82", 3, rb_utf8_encoding()); return LIST(s, B(c >= 1000)); }
M(s_freeze){ VALUE s = rb_str_new_cstr("f"); rb_str_freeze(s); return LIST(s, B(OBJ_FROZEN(s)), B(RB_OBJ_FROZEN(argv[0]))); }
M(s_neglen){ return rb_str_new("a", L(0)); }
M(s_big){ long n = L(0); VALUE s = rb_str_new(NULL, n); memset(RSTRING_PTR(s), 'b', n); VALUE t = rb_str_dup(s); RSTRING_PTR(s)[0] = 'c'; return LIST(rb_str_substr(s,0,3), rb_str_substr(t,0,3), LONG2NUM(RSTRING_LEN(t))); }
M(s_enc){ VALUE s = argv[0]; rb_encoding *e = rb_enc_get(s); const char *p = RSTRING_PTR(s), *q = RSTRING_END(s); VALUE cps = rb_ary_new(); int l; const char *x = p; while (x < q) { l = rb_enc_precise_mbclen(x, q, e); if (!MBCLEN_CHARFOUND_P(l)) { rb_ary_push(cps, SYM("bad")); x++; continue; } unsigned c = rb_enc_codepoint_len(x, q, &l, e); rb_ary_push(cps, UINT2NUM(c)); x += l; }
  return LIST(rb_str_new_cstr(rb_enc_name(e)), cps, LONG2NUM(rb_enc_strlen(p,q,e)), INT2FIX(rb_enc_str_coderange(s)==ENC_CODERANGE_7BIT), INT2FIX(rb_enc_str_coderange(s)==ENC_CODERANGE_BROKEN), INT2FIX(rb_enc_str_asciionly_p(s)), INT2FIX(rb_enc_codelen(0x3042, e)), rb_enc_uint_chr(0x3042, e)); }
M(s_codepoint_bad){ return UINT2NUM(rb_enc_codepoint_len(RSTRING_PTR(argv[0]), RSTRING_END(argv[0]), 0, rb_utf8_encoding())); }
M(s_mark){ VALUE s = rb_utf8_str_new_cstr("ab"); rb_enc_associate(s, rb_usascii_encoding()); return rb_obj_encoding(s); }
M(s_symptr){ VALUE s = rb_sym2str(argv[0]); return LIST(s, B(OBJ_FROZEN(s)), rb_str_new(RSTRING_PTR(s), RSTRING_LEN(s))); }
M(s_interned){ VALUE a = rb_interned_str_cstr("intern me"), b = rb_enc_interned_str("intern me", 9, rb_usascii_encoding()), c = rb_str_to_interned_str(argv[0]); return LIST(a, B(OBJ_FROZEN(a)), B(rb_str_to_interned_str(argv[0])==c), B(rb_interned_str_cstr("intern me")==a), b); }
/* ---- Array */
M(a_ops){ VALUE a = argv[0]; return LIST(rb_ary_dup(a), rb_ary_plus(a,a), rb_ary_entry(a,-1), rb_ary_entry(a,100), rb_ary_entry(a,-100), rb_ary_subseq(a,1,2), rb_ary_subseq(a,100,1), rb_ary_subseq(a,1,-1), rb_ary_includes(a,INT2FIX(2)), rb_ary_join(a, rb_str_new_cstr("-")), rb_ary_reverse(rb_ary_dup(a)), rb_ary_to_ary(a), rb_ary_to_ary(INT2FIX(1)), rb_ary_delete(rb_ary_dup(a), INT2FIX(2)), rb_ary_delete(rb_ary_dup(a), INT2FIX(99)), rb_ary_delete_at(rb_ary_dup(a), -1), rb_ary_delete_at(rb_ary_dup(a), 50), rb_ary_concat(rb_ary_dup(a), a), rb_ary_shift(rb_ary_dup(a)), rb_ary_pop(rb_ary_new()), rb_ary_shift(rb_ary_new()), rb_ary_unshift(rb_ary_dup(a), Qnil), rb_assoc_new(a, Qnil)); }
M(a_store){ VALUE a = argv[0]; rb_ary_store(a, L(1), A(2)); return a; }
M(a_catself){ VALUE a = argv[0]; rb_ary_concat(a, a); rb_ary_cat(a, RARRAY_CONST_PTR(a), RARRAY_LEN(a)); return a; }
M(a_mut){ VALUE a = argv[0]; switch (L(1)) { case 0: rb_ary_push(a,Qnil); break; case 1: rb_ary_pop(a); break; case 2: rb_ary_shift(a); break; case 3: rb_ary_unshift(a,Qnil); break; case 4: rb_ary_clear(a); break; case 5: rb_ary_resize(a,9); break; case 6: rb_ary_delete(a,INT2FIX(1)); break; case 7: rb_ary_delete_at(a,0); break; case 8: rb_ary_concat(a,a); break; case 9: rb_ary_reverse(a); break; case 10: rb_ary_store(a,0,Qnil); break; case 11: rb_ary_freeze(a); return B(OBJ_FROZEN(a)); case 12: rb_ary_delete(a, INT2FIX(77)); break; } return a; }
M(a_ptr){ VALUE a = argv[0]; const VALUE *p = RARRAY_CONST_PTR(a); long n = RARRAY_LEN(a); rb_gc_start(); churn(3000); VALUE r = rb_ary_new_capa(n); for (long i=0;i<n;i++) rb_ary_push(r, p[i]); RB_GC_GUARD(a); return r; }
M(a_big){ long n = L(0); VALUE a = rb_ary_new_capa(3); for (long i=0;i<n;i++) rb_ary_push(a, i%3 ? LONG2NUM(i) : rb_sprintf("%ld", i)); long c = 0; for (long i=0;i<RARRAY_LEN(a);i++) if (RB_TYPE_P(RARRAY_AREF(a,i), T_STRING)) c += RSTRING_LEN(RARRAY_AREF(a,i)); return LONG2NUM(c); }
M(a_grow){ VALUE a = argv[0]; for (long i=0;i<RARRAY_LEN(a) && i<L(1);i++) rb_yield(RARRAY_AREF(a,i)); return LONG2NUM(RARRAY_LEN(a)); }
M(a_new_from){ return rb_ary_new_from_values(argc, argv); }
M(a_types){ return LIST(rb_Array(A(0)), rb_check_array_type(A(0))); }
M(a_splat){ return rb_yield_splat(argv[0]); }
M(a_aref){ return rb_ary_aref(argc-1, argv+1, argv[0]); }
/* ---- Hash */
static int hf(VALUE k, VALUE v, VALUE d){ rb_ary_push(d, LIST(k,v)); VALUE r = rb_yield_values(2,k,v); if (r==SYM("stop")) return ST_STOP; if (r==SYM("del")) return ST_DELETE; if (r==SYM("check")) return ST_CHECK; return ST_CONTINUE; }
M(h_each){ VALUE d = rb_ary_new(); rb_hash_foreach(argv[0], hf, d); return LIST(d, argv[0]); }
M(h_ops){ VALUE h = argv[0], k = argv[1]; return LIST(rb_hash_aref(h,k), rb_hash_lookup(h,k), rb_hash_lookup2(h,k,SYM("dflt")), rb_hash_size(h), rb_hash_size(h), SIZET2NUM(rb_hash_size_num(h)), rb_hash_size(h), rb_hash_dup(h), rb_hash_delete(rb_hash_dup(h),k), rb_hash(k)==rb_hash(k)?Qtrue:Qfalse); }
M(h_set){ rb_hash_aset(argv[0], argv[1], A(2)); return argv[0]; }
M(h_mut){ VALUE h = argv[0]; switch (L(1)) { case 0: rb_hash_clear(h); break; case 1: rb_hash_delete(h, INT2FIX(1)); break; case 2: rb_hash_set_ifnone(h, INT2FIX(42)); break; case 3: rb_hash_freeze(h); break; case 4: { VALUE v[] = {INT2FIX(8),INT2FIX(9),INT2FIX(1),INT2FIX(10)}; rb_hash_bulk_insert(4,v,h); break; } case 5: rb_hash_fetch(h, SYM("zork")); } return h; }
M(h_conv){ return LIST(rb_Hash(A(0)), rb_check_hash_type(A(0))); }
M(h_big){ long n = L(0); VALUE h = rb_hash_new_capa(10); for (long i=0;i<n;i++) rb_hash_aset(h, rb_sprintf("k%ld",i), LONG2NUM(i)); long s = 0; for (long i=0;i<n;i+=7) s += NUM2LONG(rb_hash_aref(h, rb_sprintf("k%ld",i))); return LIST(rb_hash_size(h), LONG2NUM(s)); }
/* ---- Struct */
M(st_def){ VALUE a = rb_struct_define(NULL, "a", "b", "c", NULL); VALUE o = rb_struct_new(a, INT2FIX(1), rb_str_new_cstr("two"), Qnil); return LIST(o, rb_struct_aref(o, INT2FIX(1)), rb_struct_aref(o, SYM("a")), rb_struct_aref(o, rb_str_new_cstr("b")),  rb_struct_size(o), rb_struct_getmember(o, rb_intern("b")), RSTRUCT_GET(o,0), LONG2NUM(RSTRUCT_LEN(o)), rb_struct_aset(o, INT2FIX(-1), INT2FIX(9)), o); }
M(st_named){ VALUE k = rb_struct_define_under(self, "Pt", "x", "y", NULL); return LIST(k, rb_struct_new(k, INT2FIX(1), INT2FIX(2)), rb_class_new_instance(1, argv, k), rb_class_superclass(k)); }
M(st_top){ VALUE k = rb_struct_define("AdvTop", "x", NULL); return LIST(k, rb_struct_new(k, INT2FIX(1))); }
M(st_aref){ return rb_struct_aref(argv[0], argv[1]); }
M(st_aset){ rb_struct_aset(argv[0], argv[1], argv[2]); return argv[0]; }
M(st_getm){ return rb_struct_getmember(argv[0], SYM2ID(argv[1])); }
/* ---- Symbol / ID */
M(y_id){ ID i = rb_intern_str(argv[0]); VALUE s = ID2SYM(i); return LIST(s, rb_id2str(i), B(SYM2ID(s)==i), rb_str_new_cstr(rb_id2name(i)), B(rb_to_id(argv[0])==i), rb_sym2str(s), rb_to_symbol(argv[0])); }
M(y_check){ VALUE n = argv[0]; ID i = rb_check_id(&n); return LIST(B(i), n); }
M(y_toid){ return ID2SYM(rb_to_id(argv[0])); }
M(y_ops){ return LIST(ID2SYM('+'), ID2SYM(rb_intern("==")), ID2SYM(rb_intern("[]=")), ID2SYM(rb_intern("<=>")), ID2SYM('!'), ID2SYM(rb_intern("+")), B(rb_intern("+")=='+'), rb_funcall(INT2FIX(7),'%',1,INT2FIX(4)), rb_funcall(INT2FIX(7),rb_intern("<<"),1,INT2FIX(4)), rb_funcall(INT2FIX(5), rb_intern("-@"), 0)); }
M(y_dyn){ VALUE r = rb_ary_new(); for (int i=0;i<L(0);i++) { VALUE s = rb_str_intern(rb_sprintf("dyn_sym_%d", i)); ID id = SYM2ID(s); if (ID2SYM(id) != s) return Qfalse; if (i%500==0) { rb_gc_start(); rb_ary_push(r, s); } } return r; }
/* ---- numbers */
#define CONV(n, T, R) M(n){ return R(T(argv[0])); }
CONV(n_int, NUM2INT, INT2NUM) CONV(n_uint, NUM2UINT, UINT2NUM) CONV(n_long, NUM2LONG, LONG2NUM) CONV(n_ulong, NUM2ULONG, ULONG2NUM) CONV(n_ll, NUM2LL, LL2NUM) CONV(n_ull, NUM2ULL, ULL2NUM) CONV(n_short, NUM2SHORT, INT2NUM) CONV(n_ushort, NUM2USHORT, INT2NUM) CONV(n_dbl, NUM2DBL, DBL2NUM) CONV(n_chr, NUM2CHR, INT2NUM) CONV(n_size, NUM2SIZET, SIZET2NUM) CONV(n_fix2int, FIX2INT, INT2NUM)
M(n_conv){ return rb_Integer(argv[0]); } M(n_float){ return rb_Float(argv[0]); } M(n_string){ return rb_String(argv[0]); } M(n_toint){ return rb_to_int(argv[0]); }
M(n_ctypes){ VALUE r = rb_ary_new(); for (int i=0;i<argc;i++) { VALUE v = argv[i]; rb_ary_push(r, INT2FIX((FIXNUM_P(v)?1:0)|(RB_FLOAT_TYPE_P(v)?2:0)|(RB_INTEGER_TYPE_P(v)?4:0)|(RB_TYPE_P(v,T_BIGNUM)?8:0)|(SYMBOL_P(v)?16:0)|(RTEST(v)?32:0)|(NIL_P(v)?64:0)|(TYPE(v)<<8))); } return r; }
M(n_lims){ return LIST(LONG2NUM(LONG_MAX), LONG2NUM(LONG_MIN), LONG2NUM(FIXNUM_MAX), LONG2NUM(FIXNUM_MAX+1), LONG2NUM(FIXNUM_MIN), LONG2NUM(FIXNUM_MIN-1), ULONG2NUM(ULONG_MAX), LL2NUM(LLONG_MIN), ULL2NUM(ULLONG_MAX), INT2NUM(INT_MIN), UINT2NUM(UINT_MAX), CHR2FIX('a'), DBL2NUM(DBL_MAX), DBL2NUM(DBL_MIN), DBL2NUM(5e-324), DBL2NUM(-0.0), DBL2NUM(INFINITY), DBL2NUM(NAN), DBL2NUM(1.0/3), rb_int2big(5), rb_uint2big(7), rb_int2inum(-3)); }
M(n_pack){ unsigned char b[40]; memset(b, 0xEE, 40); int r = rb_integer_pack(argv[0], b, NUM2SIZET(argv[1]), NUM2SIZET(argv[2]), NUM2SIZET(argv[3]), NUM2INT(argv[4])); size_t l = NUM2SIZET(argv[1])*NUM2SIZET(argv[2]); VALUE h = rb_str_new(0,0); for (size_t i=0;i<l+1;i++) rb_str_catf(h, "%02x", b[i]); return LIST(INT2FIX(r), h, rb_integer_unpack(b, NUM2SIZET(argv[1]), NUM2SIZET(argv[2]), NUM2SIZET(argv[3]), NUM2INT(argv[4]))); }
M(n_absint){ int nlz; size_t s = rb_absint_size(argv[0], &nlz); return LIST(SIZET2NUM(s), INT2FIX(nlz)); }
M(n_big){ VALUE b = argv[0]; return LIST(rb_big2str(b,10), rb_big2str(b,16), rb_big2str(b,36), B(RBIGNUM_NEGATIVE_P(b)), B(RBIGNUM_POSITIVE_P(b)), DBL2NUM(rb_big2dbl(b)), rb_big_cmp(b, INT2FIX(0))); }
M(n_big2ll){ return LL2NUM(rb_big2ll(argv[0])); } M(n_big2ull){ return ULL2NUM(rb_big2ull(argv[0])); }
M(n_pow){ return rb_int_positive_pow(L(0), NUM2ULONG(argv[1])); }
M(n_rat){ return LIST(rb_Rational(argv[0],argv[1]), rb_rational_num(rb_rational_new(argv[0],argv[1])), rb_rational_den(rb_rational_new(argv[0],argv[1])), rb_Complex(argv[0],argv[1]), rb_complex_real(rb_complex_new(argv[0],argv[1]))); }
M(n_cmpint){ return INT2FIX(rb_cmpint(argv[0], argv[1], argv[2])); }
M(n_cmperr){ rb_cmperr(argv[0], argv[1]); }
M(n_div){ rb_num_zerodiv(); }
/* ---- Range */
M(r_vals){ VALUE a=Qundef,b=Qundef; int e=-1; int r = rb_range_values(argv[0], &a,&b,&e); return r ? LIST(INT2FIX(!!r), a, b, INT2FIX(e)) : Qfalse; }
M(r_beg){ long b=-9,l=-9; VALUE r = rb_range_beg_len(argv[0],&b,&l,L(1),NUM2INT(argv[2])); return LIST(r==Qtrue?Qtrue:r==Qfalse?Qfalse:Qnil, r==Qtrue?LONG2NUM(b):Qnil, r==Qtrue?LONG2NUM(l):Qnil); }
M(r_new){ return rb_range_new(argv[0], argv[1], RTEST(argv[2])); }
/* ---- ivar, cvar, const, class */
static int ivf(ID k, VALUE v, st_data_t d){ rb_ary_push((VALUE)d, LIST(ID2SYM(k), v)); return ST_CONTINUE; }
M(i_all){ VALUE o = argv[0]; rb_iv_set(o, "@c_one", rb_str_new_cstr("1")); rb_iv_set(o, "hidden", rb_str_new_cstr("h")); rb_ivar_set(o, rb_intern("@two"), INT2FIX(2)); VALUE d = rb_ary_new(); VALUE vis = rb_funcall(o, rb_intern("instance_variables"), 0); rb_gc_start(); return LIST(vis, rb_iv_get(o,"hidden"), rb_iv_get(o,"@nope"), rb_attr_get(o, rb_intern("hidden")), rb_ivar_defined(o, rb_intern("@two")), rb_ivar_defined(o, rb_intern("@three")), d); }
M(i_foreach){ VALUE d = rb_ary_new(); rb_ivar_foreach(argv[0], ivf, (st_data_t)d); return LIST(d, LONG2NUM(rb_ivar_count(argv[0]))); }
M(i_set){ rb_ivar_set(argv[0], rb_intern("@x"), A(1)); return rb_ivar_get(argv[0], rb_intern("@x")); }
M(i_copy){ rb_copy_generic_ivar(argv[0], argv[1]); return argv[0]; }
M(c_cvar){ VALUE k = argv[0]; ID i = rb_intern("@@cv"); rb_cvar_set(k, i, INT2FIX(5)); return rb_cvar_get(k, i); }
M(c_cvget){ return rb_cvar_get(argv[0], rb_intern("@@nocv")); }
M(c_const){ VALUE k = argv[0]; rb_define_const(k, "CC", INT2FIX(3)); rb_const_set(k, rb_intern("CD"), rb_str_new_cstr("cd")); return LIST(rb_const_get(k, rb_intern("CC")), rb_const_get(k, rb_intern("String")), rb_const_get_at(k, rb_intern("CD")), INT2FIX(rb_const_defined(k, rb_intern("String"))), INT2FIX(rb_const_defined_at(k, rb_intern("String"))), INT2FIX(rb_const_defined(k, rb_intern("Zork"))), INT2FIX(rb_const_defined(k, rb_intern("CC")))); }
M(c_cget){ return rb_const_get(argv[0], SYM2ID(argv[1])); } M(c_cget_at){ return rb_const_get_at(argv[0], SYM2ID(argv[1])); } M(c_cget_from){ return rb_const_get_from(argv[0], SYM2ID(argv[1])); }
M(c_cset){ rb_const_set(argv[0], SYM2ID(argv[1]), A(2)); return Qnil; }
M(c_rem){ rb_const_set(argv[0], rb_intern("RR"), Qtrue); VALUE a = rb_const_remove(argv[0], rb_intern("RR")); return LIST(a, INT2FIX(rb_const_defined(argv[0], rb_intern("RR")))); }
M(c_path){ return rb_path2class(S(0)); } M(c_path2){ return rb_path_to_class(argv[0]); }
M(c_names){ VALUE k = argv[0]; return LIST(rb_class_name(k), rb_class_path(k), rb_str_new_cstr(rb_class2name(k)), rb_class_superclass(k)); }
M(c_obj){ VALUE o = argv[0]; return LIST(rb_obj_class(o), rb_str_new_cstr(rb_obj_classname(o)), rb_obj_is_kind_of(o, rb_cObject), rb_obj_is_instance_of(o, rb_cString), rb_obj_is_kind_of(o, rb_mComparable), rb_inspect(o), rb_obj_as_string(o), rb_equal(o,o), B(rb_eql(o,o)), rb_obj_frozen_p(o), INT2FIX(rb_respond_to(o, rb_intern("to_str"))), rb_obj_is_proc(o)); }
M(c_defcls){ return LIST(rb_define_class("AdvDef", argv[0]), rb_define_class("AdvDef", argv[0])); }
M(c_defcls2){ return rb_define_class_under(self, S(0), argv[1]); }
M(c_defmod){ return rb_define_module(S(0)); }
M(c_newcls){ VALUE k = rb_class_new(argv[0]); return LIST(rb_class_superclass(k), rb_class_name(k)); }
M(c_dup){ return LIST(rb_obj_dup(argv[0]), rb_obj_clone(argv[0])); }
M(c_kind){ return rb_obj_is_kind_of(argv[0], argv[1]); }
M(c_inh){ return rb_class_inherited_p(argv[0], argv[1]); }
M(c_checktype){ rb_check_type(argv[0], NUM2INT(argv[1])); return Qtrue; }
M(c_convert){ return rb_convert_type(argv[0], NUM2INT(argv[1]), S(2), S(3)); }
M(c_checkconvert){ return rb_check_convert_type(argv[0], NUM2INT(argv[1]), S(2), S(3)); }
M(c_extend){ rb_extend_object(argv[0], argv[1]); return argv[0]; }
M(c_inc){ rb_include_module(argv[0], argv[1]); if (argc>2) rb_prepend_module(argv[0], argv[2]); return argv[0]; }
M(c_alloc){ return rb_obj_alloc(argv[0]); }
M(c_callinit){ VALUE o = rb_obj_alloc(argv[0]); rb_obj_call_init(o, argc-1, argv+1); return o; }
M(c_callinit_kw){ VALUE o = rb_obj_alloc(argv[0]); rb_obj_call_init_kw(o, argc-1, argv+1, RB_PASS_KEYWORDS); return o; }
M(c_objid){ return B(rb_obj_id(argv[0]) == rb_funcall(argv[0], rb_intern("object_id"), 0)); }
M(c_anyto){ return rb_any_to_s(argv[0]); }
M(c_marshal){ VALUE s = rb_marshal_dump(argv[0], Qnil); return rb_marshal_load(s); }
/* ---- proc / method */
static VALUE pf(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ return LIST(y, INT2FIX(argc), d, B(rb_block_given_p()), B(NIL_P(blockarg))); }
M(p_new){ VALUE p = rb_proc_new(pf, rb_str_new_cstr("data")); return p; }
M(p_info){ return LIST(INT2FIX(rb_proc_arity(argv[0])), rb_proc_lambda_p(argv[0]), rb_obj_is_proc(argv[0])); }
M(p_call){ return rb_proc_call(argv[0], argv[1]); }
M(p_callb){ return rb_proc_call_with_block(argv[0], argc-2, argv+2, argv[1]); }
M(p_method){ VALUE m = rb_obj_method(argv[0], argv[1]); return LIST(m, INT2FIX(rb_obj_method_arity(argv[0], SYM2ID(argv[1])))); }
M(p_bound){ return LIST(INT2FIX(rb_method_boundp(argv[0], SYM2ID(argv[1]), 0)), INT2FIX(rb_method_boundp(argv[0], SYM2ID(argv[1]), 1))); }
M(p_apply){ return rb_apply(argv[0], SYM2ID(argv[1]), argv[2]); }
M(p_each){ return rb_each(argv[0]); }
/* ---- sprintf */
M(f_all){ VALUE v = argv[0]; return LIST(rb_sprintf("[%"PRIsVALUE"]", v), rb_sprintf("[%+"PRIsVALUE"]", v), rb_sprintf("[%20"PRIsVALUE"]", v), rb_sprintf("[%-20"PRIsVALUE"]", v), rb_sprintf("[%.3"PRIsVALUE"]", v), rb_sprintf("[%+10.4"PRIsVALUE"]", v), rb_sprintf("[%*"PRIsVALUE"]", 12, v)); }
M(f_c){ char *nul = NULL; long long ll = -5; size_t z = 77; return LIST(rb_sprintf("%d %5d %-5d| %05d %+d %x %X %#x %o %u", 42, 42, 42, 42, 42, 255, 255, 255, 8, 7u), rb_sprintf("%ld %lu %lld %llu %zu %lx %hd %hhd", -1L, ~0UL, ll, ~0ULL, z, 255UL, (short)-3, (char)-4), rb_sprintf("%s|%10s|%-10s|%.2s|%.*s|%*s", "abc","abc","abc","abc", 1, "xyz", 6, "q"), rb_sprintf("%f %.2f %10.3f %-10.1f| %e %g %g %G %a", 1.5, 2.345, 3.14159, 2.0, 12345.678, 1e-10, 100000000.0, 1e20, 1.0), rb_sprintf("%c%c %% %5c|", 'a', 'z', 'q'), rb_sprintf("%s", nul), rb_sprintf("%i % d %.5d %+.3d", 3, 4, 5, 6), rb_sprintf("%s\xe3\x81\x82", "u"), rb_sprintf("%f %f %f", INFINITY, -INFINITY, NAN), rb_sprintf("%5.1f%%", 99.5), rb_sprintf("%p", (void*)0x1234), rb_sprintf("%jd %td", (intmax_t)-9, (ptrdiff_t)8)); }
M(f_long){ char b[5000]; memset(b,'L',4999); b[4999]=0; VALUE s = rb_sprintf("%s-%s", b, b); return LIST(LONG2NUM(RSTRING_LEN(s)), rb_str_substr(s, 4998, 3)); }
M(f_raise){ rb_raise(rb_eArgError, "bad %"PRIsVALUE" and %+"PRIsVALUE" %s %d", argv[0], argv[0], "c", 5); }
M(f_warn){ rb_warn("careful %"PRIsVALUE" %d", argv[0], 3); rb_warning("verbose only %d", 4); return Qnil; }
M(f_name){ rb_enc_raise(rb_utf8_encoding(), rb_eStandardError, "\xe3\x81\x82 %d", 1); }
/* ---- recursion, gc */
static VALUE rec(VALUE o, VALUE a, int r){ if (r) return rb_str_new_cstr("..."); VALUE s = rb_str_new_cstr("("); for (long i=0;i<RARRAY_LEN(o);i++) { VALUE e = RARRAY_AREF(o,i); rb_str_append(s, RB_TYPE_P(e,T_ARRAY) ? rb_exec_recursive(rec, e, a) : rb_inspect(e)); } return rb_str_cat_cstr(s, ")"); }
M(g_rec){ return rb_exec_recursive(rec, argv[0], Qnil); }
static VALUE recp(VALUE o, VALUE a, int r){ if (r) return SYM("rec"); return rb_exec_recursive_paired(recp, o, a, a); }
M(g_recp){ return rb_exec_recursive_paired(recp, argv[0], argv[1], argv[1]); }
static VALUE recraise(VALUE o, VALUE a, int r){ if (r) return Qtrue; rb_raise(rb_eRuntimeError, "in rec"); }
M(g_recraise){ return rb_exec_recursive(recraise, argv[0], Qnil); }
M(g_during){ VALUE a = rb_gc_disable(); VALUE b = rb_gc_enable(); return LIST(B(rb_during_gc()), a, b); }
/* ---- st */
static int stf(st_data_t k, st_data_t v, st_data_t a){ rb_ary_push((VALUE)a, LIST(LONG2NUM(k), LONG2NUM(v))); return k%3==0 ? ST_DELETE : ST_CONTINUE; }
static int stu(st_data_t *k, st_data_t *v, st_data_t a, int ex){ if (!ex) { *v = 100; return ST_CONTINUE; } if (*v > 100) return ST_DELETE; *v += a; return ST_CONTINUE; }
static int stfree(st_data_t k, st_data_t v, st_data_t a){ xfree((char*)k); return ST_DELETE; }
M(t_st){ st_table *t = st_init_numtable(); for (int i=0;i<100;i++) st_insert(t, i, i*2); VALUE a = rb_ary_new(); st_foreach(t, stf, (st_data_t)a); VALUE r = LIST(LONG2NUM(RARRAY_LEN(a)), LONG2NUM(t->num_entries)); st_data_t v = 0, k = 4; rb_ary_push(r, INT2FIX(st_lookup(t, 4, &v))); rb_ary_push(r, LONG2NUM(v)); rb_ary_push(r, INT2FIX(st_delete(t,&k,&v))); rb_ary_push(r, INT2FIX(st_lookup(t,4,0))); for (int i=0;i<4;i++) { rb_ary_push(r, INT2FIX(st_update(t, 4, stu, 5))); v = 0; st_lookup(t,4,&v); rb_ary_push(r, LONG2NUM(v)); } st_table *c = st_copy(t); st_clear(t); rb_ary_push(r, LONG2NUM(t->num_entries)); rb_ary_push(r, LONG2NUM(c->num_entries)); st_free_table(t); st_free_table(c);
  st_table *s = st_init_strtable(); for (int i=0;i<1000;i++) { char b[20]; snprintf(b,20,"s%d",i%300); if (!st_lookup(s,(st_data_t)b,0)) st_insert(s,(st_data_t)ruby_strdup(b), i); } rb_ary_push(r, LONG2NUM(s->num_entries)); st_lookup(s,(st_data_t)"s299",&v); rb_ary_push(r, LONG2NUM(v)); st_foreach(s, stfree, 0); rb_ary_push(r, LONG2NUM(s->num_entries)); st_free_table(s); st_table *ci = st_init_strcasetable(); st_insert(ci,(st_data_t)"AbC",1); rb_ary_push(r, INT2FIX(st_lookup(ci,(st_data_t)"aBc",0))); st_free_table(ci); return r; }
/* ---- time etc. */
M(m_time){ struct timespec ts = { 1700000000, 123456789 }; VALUE t = rb_time_timespec_new(&ts, 3600*9), u = rb_time_nano_new(1700000000, 5); struct timespec q = rb_time_timespec(argv[0]); struct timeval w = rb_time_timeval(argv[0]); return LIST(rb_funcall(t, rb_intern("utc_offset"), 0), rb_funcall(t, rb_intern("nsec"), 0), rb_funcall(u, rb_intern("nsec"), 0), LONG2NUM(q.tv_sec), LONG2NUM(q.tv_nsec), LONG2NUM(w.tv_usec), rb_time_num_new(INT2FIX(5), Qnil)==Qnil?Qnil:Qtrue); }
M(m_timeint){ struct timeval w = rb_time_interval(argv[0]); return LIST(LONG2NUM(w.tv_sec), LONG2NUM(w.tv_usec)); }
M(m_reg){ VALUE r = rb_reg_new_str(argv[0], 1); long p; VALUE m = rb_reg_match(r, argv[1]); VALUE b = rb_backref_get(); (void)p; return LIST(r, m, rb_reg_nth_match(0,b), rb_reg_nth_match(1,b), rb_reg_nth_match(9,b), rb_reg_last_match(b)); }
M(m_gv){ rb_gv_set("$adv_gv", A(0)); rb_gv_set("adv_gv2", INT2FIX(1)); return LIST(rb_gv_get("$adv_gv"), rb_gv_get("adv_gv"), rb_gv_get("$adv_none"), rb_gv_get("$adv_gv2")); }
static VALUE cvar_g;
M(m_req){ return rb_require(S(0)); }
M(m_exit){ rb_exit(NUM2INT(argv[0])); }
M(m_syserr){ rb_syserr_fail(NUM2INT(argv[0]), NIL_P(A(1)) ? 0 : S(1)); }
M(m_frozenerr){ rb_error_frozen_object(argv[0]); }
M(m_frozenerr2){ rb_frozen_error_raise(argv[0], "froz %d", 1); }
M(m_notimp){ rb_notimplement(); }
M(m_excraise){ rb_exc_raise(argv[0]); }
M(m_unexpected){ rb_unexpected_type(argv[0], T_ARRAY); }
M(m_outofint){ rb_out_of_int(1L<<40); }
M(m_scan){ size_t n; int o; unsigned long a = ruby_strtoul("0x1fz", 0, 0); const char *dp = "12345z"; unsigned long v = ruby_scan_digits(dp, 4, 10, &n, &o); return LIST(ULONG2NUM(a), ULONG2NUM(v), SIZET2NUM(n), INT2FIX(o)); }
M(m_alloc){ char *p = ALLOC_N(char, 10); p[9] = 1; REALLOC_N(p, char, 100000); int ok = p[9]; xfree(p); int *z = ZALLOC_N(int, 1000); for (int i=0;i<1000;i++) ok += z[i]; xfree(z); return INT2FIX(ok); }
M(m_allocbad){ void *p = ruby_xmalloc2(SIZE_MAX/2, 8); return B(p); }
void Init_adv2(void){
  VALUE m = rb_define_module("Adv2"); cvar_g = rb_str_new_cstr("cvar");
#define F(n) rb_define_singleton_method(m, #n, n, -1)
#include "adv2.inc"
}
