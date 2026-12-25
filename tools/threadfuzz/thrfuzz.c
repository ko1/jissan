/* What the programs of gen.rb call: a C extension beside Threads.  run.rb builds it for CRuby and for garuby. */
#include <errno.h>
#include <poll.h>
#include <time.h>
#include <ruby.h>
#include <ruby/thread.h>

/* the shortest call there is: into C and out again */
static VALUE t_noop(VALUE self) { return Qnil; }

static VALUE
t_work(VALUE self, VALUE us)
{
    struct timespec a, b;
    const long ns = NUM2LONG(us) * 1000;
    clock_gettime(CLOCK_MONOTONIC, &a);
    do clock_gettime(CLOCK_MONOTONIC, &b); while ((b.tv_sec - a.tv_sec) * 1000000000L + b.tv_nsec - a.tv_nsec < ns);
    return Qnil;
}

/* the errno of a wait in C: 0, nothing of the VM's own ends it (holding the lock: no other Thread runs meanwhile) */
static VALUE
t_nap(VALUE self, VALUE us)
{
    const struct timespec ts = { 0, NUM2LONG(us) * 1000 };
    errno = 0;
    nanosleep(&ts, NULL);
    return INT2FIX(errno);
}

static VALUE t_yield(VALUE self, VALUE x) { return rb_yield(x); }

/* C, Ruby, C, .. n deep, and the block */
static VALUE
t_nest(VALUE self, VALUE n)
{
    if (NUM2INT(n) == 0) return rb_yield(n);
    const VALUE m = INT2NUM(NUM2INT(n) - 1);
    return rb_funcall_with_block(self, rb_intern("nest"), 1, &m, rb_block_proc());
}

static VALUE push(VALUE a) { rb_thread_schedule(); return rb_ary_push(rb_ary_entry(a, 1), rb_ary_entry(a, 2)); }
static VALUE t_push(VALUE self, VALUE m, VALUE to, VALUE x) { return rb_mutex_synchronize(m, push, rb_ary_new_from_args(3, m, to, x)); }

void
Init_thrfuzz(void)
{
    const VALUE m = rb_define_module("ThrFuzz");
    rb_define_singleton_method(m, "noop", t_noop, 0);
    rb_define_singleton_method(m, "work", t_work, 1);
    rb_define_singleton_method(m, "nap", t_nap, 1);
    rb_define_singleton_method(m, "yield", t_yield, 1);
    rb_define_singleton_method(m, "nest", t_nest, 1);
    rb_define_singleton_method(m, "push", t_push, 3);
}
