/* adv3.c: methods: every arity, scan_args, keywords, super, enumerators, visibility. */
#include <ruby.h>
#define L_(...) rb_ary_new_from_args((int)(sizeof((VALUE[]){__VA_ARGS__})/sizeof(VALUE)), __VA_ARGS__)
#define SYM(s) ID2SYM(rb_intern(s))
static VALUE f0(VALUE s){ return L_(INT2FIX(0)); }
#define P1 VALUE a1
#define P2 P1,VALUE a2
#define P3 P2,VALUE a3
#define P4 P3,VALUE a4
#define P5 P4,VALUE a5
#define P6 P5,VALUE a6
#define P7 P6,VALUE a7
#define P8 P7,VALUE a8
#define P9 P8,VALUE a9
#define P10 P9,VALUE a10
#define P11 P10,VALUE a11
#define P12 P11,VALUE a12
#define P13 P12,VALUE a13
#define P14 P13,VALUE a14
#define P15 P14,VALUE a15
#define Q1 a1
#define Q2 Q1,a2
#define Q3 Q2,a3
#define Q4 Q3,a4
#define Q5 Q4,a5
#define Q6 Q5,a6
#define Q7 Q6,a7
#define Q8 Q7,a8
#define Q9 Q8,a9
#define Q10 Q9,a10
#define Q11 Q10,a11
#define Q12 Q11,a12
#define Q13 Q12,a13
#define Q14 Q13,a14
#define Q15 Q14,a15
#define E_(...) __VA_ARGS__
#define FN(n) static VALUE f##n(VALUE s, E_(P##n)){ rb_gc_start(); return L_(E_(Q##n)); }
FN(1) FN(2) FN(3) FN(4) FN(5) FN(6) FN(7) FN(8) FN(9) FN(10) FN(11) FN(12) FN(13) FN(14) FN(15)
static VALUE fm1(int argc, VALUE *argv, VALUE self){ rb_gc_start(); return rb_ary_new_from_values(argc, argv); }
static VALUE fm2(VALUE self, VALUE args){ rb_ary_push(args, SYM("mine")); return args; }
static VALUE writes_argv(int argc, VALUE *argv, VALUE self){ for (int i=0;i<argc;i++) argv[i] = INT2FIX(-i); return rb_ary_new_from_values(argc, argv); }
/* scan_args with any format */
static VALUE scan(int argc, VALUE *argv, VALUE self){ VALUE v[9]; for (int i=0;i<9;i++) v[i] = Qundef; const char *f = StringValueCStr(argv[0]); int n = rb_scan_args(argc-1, argv+1, f, v,v+1,v+2,v+3,v+4,v+5,v+6,v+7,v+8);
  VALUE r = rb_ary_new(); rb_ary_push(r, INT2FIX(n)); for (int i=0;i<9;i++) if (v[i] != Qundef) rb_ary_push(r, rb_obj_is_proc(v[i]) == Qtrue ? SYM("proc") : v[i]); return r; }
static VALUE scan_kw(int argc, VALUE *argv, VALUE self){ VALUE v[9]; for (int i=0;i<9;i++) v[i] = Qundef; int n = rb_scan_args_kw(NUM2INT(argv[0]), argc-2, argv+2, StringValueCStr(argv[1]), v,v+1,v+2,v+3,v+4,v+5,v+6,v+7,v+8);
  VALUE r = rb_ary_new(); rb_ary_push(r, INT2FIX(n)); for (int i=0;i<9;i++) if (v[i] != Qundef) rb_ary_push(r, v[i]); return r; }
/* literal formats: the header may expand them inline */
#define S(name, fmt, n, ...) static VALUE name(int argc, VALUE *argv, VALUE self){ VALUE v[6]; for (int i=0;i<6;i++) v[i]=Qundef; int k = rb_scan_args(argc, argv, fmt, ##__VA_ARGS__); VALUE r = rb_ary_new(); rb_ary_push(r, INT2FIX(k)); for (int i=0;i<n;i++) rb_ary_push(r, rb_obj_is_proc(v[i])==Qtrue ? SYM("proc") : v[i]); return r; }
S(s0,"0",0) S(s1,"1",1,v) S(s02,"02",2,v,v+1) S(s11,"11",2,v,v+1) S(sst,"*",1,v) S(s1st,"1*",2,v,v+1) S(s011,"011",2,v,v+1) S(s111,"111",3,v,v+1,v+2) S(sst1,"*1",2,v,v+1) S(s11st1,"11*1",4,v,v+1,v+2,v+3) S(sk,":",1,v) S(s1k,"1:",2,v,v+1) S(s01k,"01:",2,v,v+1) S(s1stkb,"1*:&",4,v,v+1,v+2,v+3) S(s02b,"02&",3,v,v+1,v+2) S(sb,"0&",1,v) S(s12,"12",3,v,v+1,v+2)
static VALUE kw_given(int argc, VALUE *argv, VALUE self){ return L_(INT2FIX(argc), rb_keyword_given_p() ? Qtrue : Qfalse, rb_ary_new_from_values(argc, argv), rb_block_given_p() ? Qtrue : Qfalse); }
static VALUE getkw(int argc, VALUE *argv, VALUE self){ int req = NUM2INT(argv[0]), opt = NUM2INT(argv[1]); VALUE h; rb_scan_args(argc-2, argv+2, "0:", &h); ID t[4] = { rb_intern("a"), rb_intern("b"), rb_intern("c"), rb_intern("d") }; VALUE v[4] = {Qundef,Qundef,Qundef,Qundef}; int n = rb_get_kwargs(h, t, req, opt, v); VALUE r = L_(INT2FIX(n)); for (int i=0;i<4;i++) rb_ary_push(r, v[i]==Qundef ? SYM("undef") : v[i]); rb_ary_push(r, h); return r; }
static VALUE exkw(VALUE self, VALUE h){ VALUE a = h; VALUE k = rb_extract_keywords(&a); return L_(k ? k : SYM("none"), a ? a : SYM("null"), h); }
static VALUE call_kw(int argc, VALUE *argv, VALUE self){ return rb_funcallv_kw(argv[0], SYM2ID(argv[1]), argc-3, argv+3, NUM2INT(argv[2])); }
static VALUE call_blk(int argc, VALUE *argv, VALUE self){ return rb_funcall_with_block(argv[0], SYM2ID(argv[1]), argc-3, argv+3, argv[2]); }
static VALUE call_pub(int argc, VALUE *argv, VALUE self){ return rb_funcallv_public(argv[0], SYM2ID(argv[1]), argc-2, argv+2); }
static VALUE call_priv(int argc, VALUE *argv, VALUE self){ return rb_funcallv(argv[0], SYM2ID(argv[1]), argc-2, argv+2); }
static VALUE call_pass(int argc, VALUE *argv, VALUE self){ return rb_funcall_passing_block(argv[0], SYM2ID(argv[1]), argc-2, argv+2); }
static VALUE check_fc(int argc, VALUE *argv, VALUE self){ VALUE r = rb_check_funcall(argv[0], SYM2ID(argv[1]), argc-2, argv+2); return r == Qundef ? SYM("undef") : r; }
static VALUE fcall_many(VALUE self, VALUE o){ return rb_funcall(o, rb_intern("push"), 12, INT2FIX(1),INT2FIX(2),INT2FIX(3),INT2FIX(4),INT2FIX(5),INT2FIX(6),INT2FIX(7),INT2FIX(8),INT2FIX(9),INT2FIX(10),INT2FIX(11), rb_str_new_cstr("12")); }
static VALUE sup(int argc, VALUE *argv, VALUE self){ VALUE r = rb_call_super(argc, argv); return L_(SYM("c"), r); }
static VALUE sup0(VALUE self){ return L_(SYM("c0"), rb_call_super(0, 0)); }
static VALUE sup_twice(int argc, VALUE *argv, VALUE self){ VALUE a = rb_call_super(argc, argv), b = rb_call_super(argc, argv); return L_(a, b); }
static VALUE sup_deep_(VALUE x){ return rb_call_super(0, 0); }
static VALUE sup_prot(VALUE self){ int st; VALUE r = rb_protect(sup_deep_, Qnil, &st); if (st) { VALUE e = rb_errinfo(); rb_set_errinfo(Qnil); return L_(SYM("err"), rb_obj_class(e)); } return r; }
static VALUE sup_missing(int argc, VALUE *argv, VALUE self){ if (argc && argv[0] == SYM("known")) return L_(SYM("mm"), rb_ary_new_from_values(argc, argv)); return rb_call_super(argc, argv); }
static VALUE respmiss(VALUE self, VALUE n, VALUE p){ return n == SYM("known") ? Qtrue : rb_call_super(2, (VALUE[]){n,p}); }
static VALUE esz(VALUE o, VALUE args, VALUE eobj){ return L_(args, rb_obj_class(eobj)); }
static VALUE each_e(int argc, VALUE *argv, VALUE self){ RETURN_ENUMERATOR(self, argc, argv); VALUE r = rb_ary_new(); for (int i=0;i<argc;i++) rb_ary_push(r, rb_yield(argv[i])); return r; }
static VALUE each_s(int argc, VALUE *argv, VALUE self){ RETURN_SIZED_ENUMERATOR(self, argc, argv, esz); return rb_yield_values(2, INT2FIX(argc), self); }
static VALUE enumz(VALUE self, VALUE o){ return rb_enumeratorize(o, SYM("each_with_index"), 0, 0); }
static VALUE yv(int argc, VALUE *argv, VALUE self){ return rb_yield_values2(argc, argv); }
static VALUE yk(int argc, VALUE *argv, VALUE self){ return rb_yield_values_kw(argc, argv, RB_PASS_KEYWORDS); }
static VALUE undefy(VALUE self){ return rb_yield(Qundef); }
static VALUE blockp(VALUE self){ return rb_block_proc(); }
static VALUE recv(VALUE self){ return rb_current_receiver(); }
static VALUE thisf(VALUE self){ return ID2SYM(rb_frame_this_func()); }
static VALUE cnt; static VALUE incr(VALUE self){ cnt = LONG2NUM(NUM2LONG(cnt)+1); return cnt; }
static VALUE add(VALUE self, VALUE x){ if (FIXNUM_P(x)) return LONG2NUM(FIX2LONG(x)+1); return rb_funcall(x, '+', 1, INT2FIX(1)); }
static VALUE defon(VALUE self, VALUE k, VALUE name){ rb_define_method(k, StringValueCStr(name), sup, -1); return k; }
static VALUE defbad(VALUE self, VALUE k){ rb_define_method(k, "bad", (VALUE(*)())f0, 16); return k; }
static VALUE defmany(VALUE self, VALUE k, VALUE n){ for (long i=0;i<NUM2LONG(n);i++) { char b[40]; snprintf(b,40,"many%ld",i); if (i%2) rb_define_method(k, b, f1, 1); else rb_define_method(k, b, fm1, -1); } return k; }
static VALUE und(VALUE self, VALUE k, VALUE n){ rb_undef(k, SYM2ID(n)); return k; }
static VALUE undm(VALUE self, VALUE k, VALUE n){ rb_undef_method(k, StringValueCStr(n)); return k; }
static VALUE ali(VALUE self, VALUE k, VALUE a, VALUE b){ rb_define_alias(k, StringValueCStr(a), StringValueCStr(b)); return k; }
static VALUE attr(VALUE self, VALUE k, VALUE r, VALUE w){ rb_define_attr(k, "at", RTEST(r), RTEST(w)); return k; }
static VALUE evil(VALUE self, VALUE k){ rb_define_method(k, "evil", f2, 2); return Qnil; }
static VALUE raiser(int argc, VALUE *argv, VALUE self){ rb_raise(argc ? argv[0] : rb_eRuntimeError, "from %s", "C"); }
static VALUE newinst(int argc, VALUE *argv, VALUE self){ return rb_class_new_instance(argc-1, argv+1, argv[0]); }
static VALUE lambda_c(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)){ return L_(y, rb_ary_new_from_values(argc, argv), d); }
static VALUE bcall_args(int argc, VALUE *argv, VALUE self){ return rb_block_call(argv[0], SYM2ID(argv[1]), argc-2, argv+2, lambda_c, SYM("d")); }
static VALUE bcall_null(VALUE self, VALUE o, VALUE m){ return rb_block_call(o, SYM2ID(m), 0, 0, 0, Qnil); }
void Init_adv3(void){
  VALUE m = rb_define_module("Adv3"); cnt = INT2FIX(0); rb_gc_register_address(&cnt);
  VALUE k = rb_define_class_under(m, "K", rb_cObject);
  rb_define_method(k,"f0",f0,0);
#define D(n) rb_define_method(k,"f"#n,f##n,n)
  D(1);D(2);D(3);D(4);D(5);D(6);D(7);D(8);D(9);D(10);D(11);D(12);D(13);D(14);D(15);
  rb_define_method(k,"fm1",fm1,-1); rb_define_method(k,"fm2",fm2,-2); rb_define_method(k,"writes_argv",writes_argv,-1);
  rb_define_method(k,"incr",incr,0); rb_define_method(k,"add",add,1); rb_define_method(k,"each_e",each_e,-1); rb_define_method(k,"each_s",each_s,-1); rb_define_method(k,"thisf",thisf,0); rb_define_alias(k,"thisf2","thisf"); rb_define_method(k,"recv",recv,0); rb_define_method(k,"raiser",raiser,-1);
  rb_define_protected_method(k,"prot",f0,0); rb_define_private_method(k,"priv",f0,0); rb_define_method(k,"==",f1,1); rb_define_method(k,"[]",fm1,-1); rb_define_method(k,"[]=",f2,2); rb_define_method(k,"+",f1,1); rb_define_method(k,"!",f0,0); rb_define_method(k,"-@",f0,0); rb_define_method(k,"at=",f1,1); rb_define_method(k,"q?",f0,0);
  VALUE mod = rb_define_module_under(m, "Mod"); rb_define_method(mod,"greet",sup,-1); rb_define_method(mod,"greet0",sup0,0); rb_define_method(mod,"greet2",sup_twice,-1); rb_define_method(mod,"greetp",sup_prot,0); rb_define_module_function(mod,"mf",f1,1);
  VALUE mm = rb_define_module_under(m, "MM"); rb_define_method(mm,"method_missing",sup_missing,-1); rb_define_method(mm,"respond_to_missing?",respmiss,2);
  rb_define_global_function("adv3_global", f1, 1);
#define F(n,a) rb_define_singleton_method(m, #n, n, a)
  F(scan,-1);F(scan_kw,-1);F(s0,-1);F(s1,-1);F(s02,-1);F(s11,-1);F(sst,-1);F(s1st,-1);F(s011,-1);F(s111,-1);F(sst1,-1);F(s11st1,-1);F(sk,-1);F(s1k,-1);F(s01k,-1);F(s1stkb,-1);F(s02b,-1);F(sb,-1);F(s12,-1);
  F(kw_given,-1);F(getkw,-1);F(exkw,1);F(call_kw,-1);F(call_blk,-1);F(call_pub,-1);F(call_priv,-1);F(call_pass,-1);F(check_fc,-1);F(fcall_many,1);F(enumz,1);F(yv,-1);F(yk,-1);F(blockp,0);F(defon,2);F(defbad,1);F(defmany,2);F(und,2);F(undm,2);F(ali,3);F(attr,3);F(evil,1);F(newinst,-1);F(bcall_args,-1);F(bcall_null,2);
  (void)undefy;
}
