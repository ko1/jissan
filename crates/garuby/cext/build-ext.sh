#!/usr/bin/env bash
# build-ext.sh OUT EXT...: builds C extensions of CRuby and its gems for garuby (docs/cext.md 6) in the directory OUT, which
# goes in $LOAD_PATH or GARUBY_EXTDIR.  The sources are only read:
#   CRUBY_SRC (default ~/ruby/src/master)     the tree of CRuby, for the extensions that come with it
#   GEMS (default: of ~/ruby/install/master)  a directory of installed gems, for the others
# The flags are what the extension's extconf.rb finds with CRuby, but for what garuby's ruby.h has not.
#   RUBY=<ruby>: for that CRuby, as build.sh.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
src=${CRUBY_SRC:-$HOME/ruby/src/master}
out=${1:?out}; shift
gem() { local d; d=$(ls -d "${GEMS:-$(echo "$HOME"/ruby/install/master/lib/ruby/gems/*/gems)}/$1"-[0-9]* | sort -V | tail -1); echo "$d"; }
for e in "$@"; do
  case $e in
    racc) d=$(gem racc); "$here/build.sh" "$out" racc/cparse "$d/ext/racc/cparse/cparse.c" -- "-DRACC_INFO_VERSION=${d##*-}";;
    json)
      j=$src/ext/json
      have="-DHAVE_RB_ENC_INTERNED_STR -DHAVE_RB_STR_TO_INTERNED_STR -DHAVE_RB_HASH_NEW_CAPA -DHAVE_RB_HASH_BULK_INSERT -DHAVE_RUBY_XFREE_SIZED -DHAVE_X86INTRIN_H -DJSON_ENABLE_SIMD"
      "$here/build.sh" "$out" json/ext/parser "$j/parser/parser.c" -- $have
      "$here/build.sh" "$out" json/ext/generator "$j/generator/generator.c" -- $have -DJSON_GENERATOR;;
    *) echo "build-ext.sh: no recipe for $e" >&2; exit 2;;
  esac
done
