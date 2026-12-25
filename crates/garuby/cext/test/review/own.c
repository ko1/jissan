/* Functions that do their work themselves: a program's method of the same name is not called (docs/cext.md 5.1). */
#include <ruby.h>
#include <ruby/re.h>
#include <ruby/encoding.h>
#include <ruby/io.h>
#include <ruby/thread.h>
#include <fcntl.h>
#include <errno.h>
#include <limits.h>
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"

static VALUE cat(RB_BLOCK_CALL_FUNC_ARGLIST(y, d)) { return INT2FIX(3); }
static VALUE size(VALUE o, VALUE args, VALUE e) { return INT2FIX(9); }
#define F(name, expr) static VALUE name(VALUE self, VALUE a, VALUE b) { return expr; }
F(time_new, rb_time_new(5, 6))
F(time_nano, rb_time_nano_new(5, 6))
F(time_num, rb_time_num_new(INT2FIX(5), INT2FIX(3600)))
F(time_num0, rb_time_num_new(INT2FIX(5), Qnil))
F(time_off, rb_time_utc_offset(a))
static VALUE time_ts(VALUE self, VALUE a, VALUE b) { const struct timespec t = rb_time_timespec(a); return rb_ary_new_from_args(2, LONG2NUM(t.tv_sec), LONG2NUM(t.tv_nsec)); }
static VALUE time_iv(VALUE self, VALUE a, VALUE b) { return LONG2NUM(rb_time_interval(a).tv_sec); }
static VALUE time_utc(VALUE self, VALUE a, VALUE b) { const struct timespec t = { 5, 6 }; return rb_time_timespec_new(&t, INT_MAX - 1); }
static VALUE time_9(VALUE self, VALUE a, VALUE b) { const struct timespec t = { 5, 6 }; return rb_time_timespec_new(&t, 32400); }
F(range_new, rb_range_new(a, b, 1))
F(reg_new, rb_reg_new_str(a, 0))
F(reg_match, rb_reg_match(a, b))
F(reg_nth, rb_reg_nth_match(NUM2INT(b), a))
F(rational, rb_Rational(a, b))
F(num, rb_rational_num(a))
F(den, rb_rational_den(a))
F(complex, rb_Complex(a, b))
F(real, rb_complex_real(a))
F(imag, rb_complex_imag(a))
F(fmt, rb_f_sprintf(1, &a))
F(enc_ext, rb_enc_default_external())
F(enc_int, rb_enc_default_internal())
F(enc_find, rb_enc_from_encoding(rb_enc_find("EUC-JP")))
F(enc_to, rb_enc_from_encoding(rb_to_encoding(a)))
F(enc_obj, rb_obj_encoding(a))
F(enc_compat, rb_enc_from_encoding(rb_enc_compatible(a, b)))
F(enc_dummy, INT2FIX(!!rb_enc_dummy_p(rb_to_encoding(a))))
F(enc_chr, rb_enc_uint_chr(0x3042, rb_utf8_encoding()))
F(str_enc, rb_str_encode(a, b, 0, Qnil))
F(str_conv, rb_str_conv_enc(a, rb_utf8_encoding(), rb_to_encoding(b)))
F(exc, rb_exc_new_str(a, b))
F(exc_cstr, rb_exc_new_cstr(a, "c"))
F(sys, rb_syserr_new(ENOENT, "m"))
static VALUE raise_(VALUE self, VALUE a, VALUE b) { rb_raise(a, "raised"); return Qnil; }
static VALUE froz(VALUE self, VALUE a, VALUE b) { rb_check_frozen(a); return Qnil; }
F(enumer, rb_enumeratorize(a, ID2SYM(rb_intern("each")), 0, NULL))
F(enumer_s, rb_enumeratorize_with_size(a, ID2SYM(rb_intern("each")), 0, NULL, size))
F(arity_m, INT2FIX(rb_obj_method_arity(a, rb_intern("push"))))
F(arity_p, INT2FIX(rb_proc_arity(a)))
F(lambda_p, rb_proc_lambda_p(a))
F(call_b, rb_proc_call_with_block(a, 1, &b, Qnil))
F(path, rb_path_to_class(a))
F(mod_new, rb_obj_class(rb_module_new()))
F(cls_new, rb_class_superclass(rb_class_new(a)))
F(cat_, rb_catch("t", cat, Qnil))
F(eval, rb_eval_string("1 + 1"))
static VALUE st_def(VALUE self, VALUE a, VALUE b) { return rb_ary_dup(rb_struct_s_members(rb_struct_define(NULL, "a", "b", NULL))); }
F(st_new, rb_struct_new(a, INT2FIX(1)))
F(st_smem, rb_ary_dup(rb_struct_s_members(a)))     /* (it is hidden) */
F(st_mem, rb_ary_dup(rb_struct_members(a)))
F(th_cur, rb_obj_class(rb_thread_current()))
F(th_aref, rb_thread_local_aref(a, rb_intern("k")))
F(th_aset, rb_thread_local_aset(a, rb_intern("k"), b))
F(gc_start, rb_gc_start())
F(io_close, rb_io_close(a))
F(io_closed, rb_io_closed_p(a))
F(io_flush, rb_obj_class(rb_io_flush(a)))
F(io_fd, INT2FIX(rb_io_descriptor(a) > 2))
F(io_timeout, rb_io_timeout(a))
F(io_path, rb_io_path(a))
F(io_byte, rb_io_getbyte(a))
F(io_gets, rb_io_gets(a))
F(io_write, rb_io_write(a, b))
F(io_open, rb_obj_class(rb_file_open_str(a, "r")))
F(io_wait, rb_io_wait(a, INT2FIX(1), INT2FIX(0)))
static VALUE io_desc(VALUE self, VALUE k, VALUE path) { return rb_obj_class(rb_io_open_descriptor(k, open("/dev/null", O_RDONLY), 1 /* FMODE_READABLE */, path, Qnil, NULL)); }

void
Init_own(void)
{
    const VALUE m = rb_define_module("Own");
#define D(f) rb_define_singleton_method(m, #f, f, 2);
    D(time_new) D(time_nano) D(time_num) D(time_num0) D(time_off) D(time_ts) D(time_iv) D(time_utc) D(time_9) D(range_new) D(reg_new) D(reg_match) D(reg_nth)
    D(rational) D(num) D(den) D(complex) D(real) D(imag) D(fmt) D(enc_ext) D(enc_int) D(enc_find) D(enc_to) D(enc_obj) D(enc_compat) D(enc_dummy) D(enc_chr)
    D(str_enc) D(str_conv) D(exc) D(exc_cstr) D(sys) D(raise_) D(froz) D(enumer) D(enumer_s) D(arity_m) D(arity_p) D(lambda_p) D(call_b) D(path) D(mod_new) D(cls_new)
    D(cat_) D(eval) D(st_def) D(st_new) D(st_smem) D(st_mem) D(th_cur) D(th_aref) D(th_aset) D(gc_start)
    D(io_close) D(io_closed) D(io_flush) D(io_fd) D(io_timeout) D(io_path) D(io_byte) D(io_gets) D(io_write) D(io_open) D(io_wait) D(io_desc)
}
