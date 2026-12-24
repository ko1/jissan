/* rb_ractor_make_shareable, and the mode of an IO (share.rb) */
#include <ruby.h>
#include <ruby/io.h>
#include <ruby/ractor.h>
static VALUE share(VALUE self, VALUE o) { return rb_ractor_make_shareable(o); }
static VALUE readable(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); rb_io_check_readable(f); return Qtrue; }
static VALUE writable(VALUE self, VALUE io) { rb_io_t *f; GetOpenFile(io, f); rb_io_check_writable(f); return Qtrue; }
void
Init_share(void)
{
    const VALUE m = rb_define_module("ShareT");
    rb_define_singleton_method(m, "share", share, 1);
    rb_define_singleton_method(m, "readable", readable, 1);
    rb_define_singleton_method(m, "writable", writable, 1);
}
