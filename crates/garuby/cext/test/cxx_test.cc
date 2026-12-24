/* the headers in C++ (run.sh) */
#include <ruby.h>
#include <ruby/encoding.h>
#include <string>
static VALUE hi(VALUE self, VALUE v) { const std::string s = std::string("hi ") + StringValueCStr(v); return rb_str_new(s.data(), (long)s.size()); }
extern "C" void Init_cext_cxx_test(void) { rb_define_global_function("hi", RUBY_METHOD_FUNC(hi), 1); }
