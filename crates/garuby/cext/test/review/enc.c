/* the encodings of the API (enc.rb) */
#include <ruby.h>
#include <ruby/encoding.h>
static VALUE news(VALUE self) { return rb_ary_new_from_args(9, rb_str_new_cstr("a"), rb_utf8_str_new_cstr("a"), rb_usascii_str_new_cstr("a"), rb_external_str_new_cstr("\xe3\x81\x82"), rb_str_buf_new(3), rb_sprintf("a%d", 1), rb_enc_sprintf(rb_utf8_encoding(), "a"), rb_external_str_new_with_enc("\xff", 1, rb_usascii_encoding()), rb_enc_str_new("ab\0\0", 4, rb_enc_find("UTF-16LE"))); }
static VALUE fmt(VALUE self, VALUE s) { return rb_ary_new_from_args(3, rb_sprintf("[%"PRIsVALUE"]", s), rb_sprintf("%+"PRIsVALUE, s), rb_str_cat_cstr(rb_str_new_cstr("x"), "\xe3\x81\x82")); }
static VALUE boom(VALUE self, VALUE s) { rb_raise(rb_eArgError, "bad %"PRIsVALUE, s); }
static VALUE boom0(VALUE self) { rb_raise(rb_eArgError, "bad"); }
static VALUE assoc(VALUE self, VALUE s, VALUE e) { return rb_enc_associate(s, rb_to_encoding(e)); }
static VALUE assoc_i(VALUE self, VALUE s, VALUE i) { return rb_enc_associate_index(s, NUM2INT(i)); }
static VALUE index_of(VALUE self, VALUE s) { return INT2NUM(rb_enc_get_index(s)); }
static VALUE range(VALUE self, VALUE s) { const int c = rb_enc_str_coderange(s); return INT2FIX(c == ENC_CODERANGE_7BIT ? 7 : c == ENC_CODERANGE_VALID ? 8 : c == ENC_CODERANGE_BROKEN ? 9 : 0); }
/* writes through the pointer, as extensions do */
static VALUE poke(VALUE self, VALUE s, VALUE c) { rb_str_modify(s); RSTRING_PTR(s)[0] = (char)NUM2INT(c); return s; }
static VALUE fill(VALUE self, VALUE t) { const VALUE s = rb_str_new(NULL, RSTRING_LEN(t)); memcpy(RSTRING_PTR(s), RSTRING_PTR(t), RSTRING_LEN(t)); rb_enc_copy(s, t); return s; }
static VALUE setlen(VALUE self, VALUE t) { const VALUE s = rb_str_buf_new(100); memcpy(RSTRING_PTR(s), RSTRING_PTR(t), RSTRING_LEN(t)); rb_str_set_len(s, RSTRING_LEN(t)); rb_enc_associate(s, rb_utf8_encoding()); return s; }
static VALUE conv(VALUE self, VALUE s, VALUE a, VALUE b) { return rb_str_conv_enc(s, NIL_P(a) ? NULL : rb_to_encoding(a), rb_to_encoding(b)); }
static VALUE inter(VALUE self, VALUE a, VALUE b) { rb_encoding *const x = rb_to_encoding(a), *const y = rb_to_encoding(b); return rb_ary_new_from_args(3, rb_enc_interned_str_cstr("kk", x) == rb_enc_interned_str_cstr("kk", y) ? Qtrue : Qfalse, rb_obj_encoding(rb_enc_interned_str_cstr("kk", x)), rb_obj_encoding(rb_enc_interned_str_cstr("kk", y))); }
static VALUE ids(VALUE self, VALUE s) { const ID id = rb_intern3(RSTRING_PTR(s), RSTRING_LEN(s), rb_enc_get(s)); return rb_ary_new_from_args(3, ID2SYM(id), rb_id2str(id), rb_obj_encoding(rb_id2str(id))); }
static VALUE info(VALUE self, VALUE v) { rb_encoding *const e = rb_find_encoding(v); if (!e) return Qnil; return rb_ary_new_from_args(5, INT2FIX(rb_enc_to_index(e)), rb_str_new_cstr(rb_enc_name(e)), INT2FIX(rb_enc_mbminlen(e)), INT2FIX(rb_enc_mbmaxlen(e)), rb_enc_asciicompat(e) ? Qtrue : Qfalse); }
static VALUE chars(VALUE self, VALUE s)
{
    rb_encoding *const e = rb_enc_get(s);
    const char *p = RSTRING_PTR(s), *const end = p + RSTRING_LEN(s);
    const VALUE a = rb_ary_new();
    while (p < end) {
        const int r = rb_enc_precise_mbclen(p, end, e);
        rb_ary_push(a, MBCLEN_CHARFOUND_P(r) ? rb_ary_new_from_args(2, INT2FIX(r), UINT2NUM(rb_enc_codepoint_len(p, end, NULL, e))) : MBCLEN_NEEDMORE_P(r) ? ID2SYM(rb_intern("more")) : ID2SYM(rb_intern("invalid")));
        p += rb_enc_mbclen(p, end, e);
    }
    return a;
}
static VALUE find(VALUE self, VALUE s) { return INT2NUM(rb_enc_find_index(StringValueCStr(s))); }
static VALUE codelen(VALUE self, VALUE c, VALUE e) { return INT2NUM(rb_enc_codelen(NUM2INT(c), rb_to_encoding(e))); }
void
Init_enc(void)
{
    const VALUE m = rb_define_module("EncT");
#define F(n, a) rb_define_singleton_method(m, #n, n, a)
    F(news, 0); F(fmt, 1); F(boom, 1); F(boom0, 0); F(assoc, 2); F(assoc_i, 2); F(index_of, 1); F(range, 1); F(poke, 2); F(fill, 1); F(setlen, 1);
    F(conv, 3); F(inter, 2); F(ids, 1); F(info, 1); F(chars, 1); F(find, 1); F(codelen, 2);
}
