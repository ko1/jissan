#!/usr/bin/env bash
# build.sh OUT NAME SOURCE.c... [-- CFLAGS...]: builds a C (or C++: SOURCE.cc) extension for garuby (docs/cext.md 6): OUT/NAME.garuby.so.
# NAME as it is required (`json/ext/parser`).  The sources are only read; nothing is written beside them.
#   RUBY=<ruby> builds it for that CRuby instead (OUT/NAME.so), for a comparison.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:?out}; name=${2:?name}; shift 2
src=(); flags=()
while [ $# -gt 0 ]; do [ "$1" = -- ] && { shift; flags=("$@"); break; }; src+=("$1"); shift; done
mkdir -p "$(dirname "$out/$name")"
if [ -n "${RUBY:-}" ]; then
  inc=(-I"$("$RUBY" --disable-gems -rrbconfig -e 'print RbConfig::CONFIG["rubyarchhdrdir"]')" -I"$("$RUBY" --disable-gems -rrbconfig -e 'print RbConfig::CONFIG["rubyhdrdir"]')")
  so=$out/$name.so
else
  inc=(-I"$here/include"); so=$out/$name.garuby.so
fi
cc=${CC:-cc}; std=gnu17
case ${src[0]} in *.cc|*.cpp|*.cxx) cc=${CXX:-c++}; std=gnu++17 ;; esac
"$cc" -std=$std -O2 -g -fPIC -shared -fno-strict-aliasing -Wall -Wno-unused-parameter "${inc[@]}" "${src[@]}" "${flags[@]}" -o "$so.tmp$$"
mv "$so.tmp$$" "$so"
echo "$so"
