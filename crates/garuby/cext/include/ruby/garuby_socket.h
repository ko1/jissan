/* garuby: for ext/socket (`-include`, build-ext.sh).  A descriptor that blocks (one that came from elsewhere) must not
 * stop the interpreter in a system call, and its O_NONBLOCK is other processes' too: so these ask it not to wait this
 * once, and give EAGAIN, after which the extension waits as for its own sockets (docs/cext.md 10.3). */
#ifndef GARUBY_SOCKET_H
#define GARUBY_SOCKET_H 1
#ifndef _GNU_SOURCE
# define _GNU_SOURCE 1
#endif
#include <sys/types.h>
#include <sys/socket.h>
#include <pthread.h>
int     rb_gcx_accept4(int fd, struct sockaddr *addr, socklen_t *len, int flags);
ssize_t rb_gcx_recvfrom(int fd, void *buf, size_t n, int flags, struct sockaddr *from, socklen_t *len);
ssize_t rb_gcx_recvmsg(int fd, struct msghdr *msg, int flags);
ssize_t rb_gcx_send(int fd, const void *buf, size_t n, int flags);
ssize_t rb_gcx_sendto(int fd, const void *buf, size_t n, int flags, const struct sockaddr *to, socklen_t len);
ssize_t rb_gcx_sendmsg(int fd, const struct msghdr *msg, int flags);
/* The thread starts with the signals blocked: their handlers are the interpreter's thread's (docs/unsafe.md 5). */
int     rb_gcx_pthread_create(pthread_t *thread, const pthread_attr_t *attr, void *(*f)(void *), void *arg);
#define accept4(fd, addr, len, flags) rb_gcx_accept4((fd), (addr), (len), (flags))
#define recvfrom(fd, buf, n, flags, from, len) rb_gcx_recvfrom((fd), (buf), (n), (flags), (from), (len))
#define recvmsg(fd, msg, flags) rb_gcx_recvmsg((fd), (msg), (flags))
#define send(fd, buf, n, flags) rb_gcx_send((fd), (buf), (n), (flags))
#define sendto(fd, buf, n, flags, to, len) rb_gcx_sendto((fd), (buf), (n), (flags), (to), (len))
#define sendmsg(fd, msg, flags) rb_gcx_sendmsg((fd), (msg), (flags))
#define pthread_create(thread, attr, f, arg) rb_gcx_pthread_create((thread), (attr), (f), (arg))
#endif
