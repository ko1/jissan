/* garuby: the rest is in <ruby.h> (this is not: extensions have their own) */
#include "../ruby.h"
#ifndef numberof
# define numberof(a) ((int)(sizeof(a) / sizeof((a)[0])))
#endif
