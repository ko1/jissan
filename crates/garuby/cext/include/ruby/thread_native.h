/* garuby: pthread, as in CRuby.  These may be called in any thread. */
#ifndef GARUBY_THREAD_NATIVE_H
#define GARUBY_THREAD_NATIVE_H 1
#include "../ruby.h"
#include <pthread.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef pthread_t rb_nativethread_id_t;
typedef pthread_mutex_t rb_nativethread_lock_t;
typedef pthread_cond_t rb_nativethread_cond_t;
rb_nativethread_id_t rb_nativethread_self(void);
void rb_nativethread_lock_initialize(rb_nativethread_lock_t *lock);
void rb_nativethread_lock_destroy(rb_nativethread_lock_t *lock);
void rb_nativethread_lock_lock(rb_nativethread_lock_t *lock);
void rb_nativethread_lock_unlock(rb_nativethread_lock_t *lock);
#define rb_native_mutex_initialize rb_nativethread_lock_initialize
#define rb_native_mutex_destroy    rb_nativethread_lock_destroy
#define rb_native_mutex_lock       rb_nativethread_lock_lock
#define rb_native_mutex_unlock     rb_nativethread_lock_unlock
int  rb_native_mutex_trylock(rb_nativethread_lock_t *lock);
void rb_native_cond_initialize(rb_nativethread_cond_t *cond);
void rb_native_cond_destroy(rb_nativethread_cond_t *cond);
void rb_native_cond_signal(rb_nativethread_cond_t *cond);
void rb_native_cond_broadcast(rb_nativethread_cond_t *cond);
void rb_native_cond_wait(rb_nativethread_cond_t *cond, rb_nativethread_lock_t *mutex);
void rb_native_cond_timedwait(rb_nativethread_cond_t *cond, rb_nativethread_lock_t *mutex, unsigned long msec);
#ifdef __cplusplus
}
#endif
#endif
