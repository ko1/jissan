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
      j=$src/ext/json; [ -z "${JSON_GEM:-}" ] || j=$JSON_GEM/ext/json/ext       # (a gem's: Rails takes the version of its Gemfile.lock)
      have="-DHAVE_RB_ENC_INTERNED_STR -DHAVE_RB_STR_TO_INTERNED_STR -DHAVE_RB_HASH_NEW_CAPA -DHAVE_RB_HASH_BULK_INSERT -DHAVE_RUBY_XFREE_SIZED -DHAVE_X86INTRIN_H -DHAVE_CPUID_H -DJSON_ENABLE_SIMD"
      "$here/build.sh" "$out" json/ext/parser "$j/parser/parser.c" -- $have
      "$here/build.sh" "$out" json/ext/generator "$j/generator/generator.c" -- $have -DJSON_GENERATOR;;
    digest)
      d=$src/ext/digest; c="-I$d -DHAVE_SYS_CDEFS_H"
      "$here/build.sh" "$out" digest "$d/digest.c" -- $c
      "$here/build.sh" "$out" digest/md5 "$d"/md5/md5.c "$d"/md5/md5init.c -- $c
      "$here/build.sh" "$out" digest/sha1 "$d"/sha1/sha1.c "$d"/sha1/sha1init.c -- $c
      "$here/build.sh" "$out" digest/sha2 "$d"/sha2/sha2.c "$d"/sha2/sha2init.c -- $c -DHAVE_TYPE_U_INT8_T
      "$here/build.sh" "$out" digest/rmd160 "$d"/rmd160/rmd160.c "$d"/rmd160/rmd160init.c -- $c
      "$here/build.sh" "$out" digest/bubblebabble "$d/bubblebabble/bubblebabble.c" -- $c;;
    date) d=$src/ext/date; "$here/build.sh" "$out" date_core "$d"/date_core.c "$d"/date_parse.c "$d"/date_strftime.c "$d"/date_strptime.c -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"';;
    psych) d=$src/ext/psych; "$here/build.sh" "$out" psych "$d"/psych*.c -- "-I$d" -lyaml;;
    escape)
      "$here/build.sh" "$out" erb/escape "$src/ext/erb/escape/escape.c"
      "$here/build.sh" "$out" cgi/escape "$src/ext/cgi/escape/escape.c";;
    openssl) d=$src/ext/openssl; "$here/build.sh" "$out" openssl "$d"/*.c -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"' -Wno-deprecated-declarations -lssl -lcrypto;;
    bigdecimal) d=$(gem bigdecimal)/ext/bigdecimal; "$here/build.sh" "$out" bigdecimal "$d"/*.c -- "-I$d" -DHAVE_BUILTIN___BUILTIN_CLZ -DHAVE_BUILTIN___BUILTIN_CLZL -DHAVE_BUILTIN___BUILTIN_CLZLL -DHAVE_FLOAT_H -DHAVE_MATH_H -DHAVE_STDBOOL_H -DHAVE_STDLIB_H -DHAVE_X86INTRIN_H -DHAVE_RB_COMPLEX_REAL -DHAVE_RB_COMPLEX_IMAG -DHAVE_RB_OPTS_EXCEPTION_P -DHAVE_RB_CATEGORY_WARN -DHAVE_CONST_RB_WARN_CATEGORY_DEPRECATED -DHAVE_CONST_RUBY_TYPED_EMBEDDABLE -lm;;
    sqlite3)
      # (SQLITE3_GEM: a gem that built its own libsqlite3, whose header and static library are used)
      d=${SQLITE3_GEM:-$(ls -d "$HOME"/.rbenv/versions/*/lib/ruby/gems/*/gems/sqlite3-*/ports 2> /dev/null | sort -V | tail -1)}; d=${d%/ports}
      port=$(ls -d "$d"/ports/*/sqlite3/* | tail -1)
      "$here/build.sh" "$out" sqlite3/sqlite3_native "$d"/ext/sqlite3/*.c -- "-I$d/ext/sqlite3" "-I$port/include" $(sed -n 's/^CPPFLAGS = \(.*\)\$(DEFS).*/\1/p' "$d/ext/sqlite3/Makefile") -DUSING_PACKAGED_LIBRARIES "$port/lib/libsqlite3.a" -lm -lpthread;;
    etc) d=$src/ext/etc; "$here/build.sh" "$out" etc "$d/etc.c" -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"';;
    zlib) d=$src/ext/zlib; "$here/build.sh" "$out" zlib "$d/zlib.c" -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"' -lz;;
    io-console) d=$src/ext/io/console; "$here/build.sh" "$out" io/console "$d/console.c" -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"';;
    io-nonblock) d=$src/ext/io/nonblock; "$here/build.sh" "$out" io/nonblock "$d/nonblock.c" -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"';;
    socket)
      d=$src/ext/socket; c=(); for f in init constants basicsocket socket ipsocket tcpsocket tcpserver sockssocket udpsocket unixsocket unixserver option ancdata raddrinfo ifaddr; do c+=("$d/$f.c"); done
      "$here/build.sh" "$out" socket "${c[@]}" -- "-I$d" '-DRUBY_EXTCONF_H="extconf.h"' $([ -n "${RUBY:-}" ] || echo "-include ruby/garuby_socket.h") -lpthread;;
    nokogiri)
      # NOKOGIRI_GEM: the gem whose ext/ is built (its lib/ must be the one in use), of a platform or not; default: the newest here.
      # NOKOGIRI_PORTS: what build-nokogiri-ports.sh made (default: OUT/nokogiri-ports, made if it is not there).
      d=${NOKOGIRI_GEM:-$(ls -d "$HOME"/.rbenv/versions/*/lib/ruby/gems/*/gems/nokogiri-[0-9]* | awk -F/ '{print $NF "\t" $0}' | sort -V | tail -1 | cut -f2)}/ext/nokogiri
      ports=${NOKOGIRI_PORTS:-$out/nokogiri-ports}; "$here/build-nokogiri-ports.sh" "$ports" > /dev/null
      mapfile -t patches < "$ports/patches.txt"
      # (the headers of the ports, not the copies that a gem of a platform has in ext/nokogiri/include)
      "$here/build.sh" "$out" nokogiri/nokogiri "$d"/*.c -- "-I$ports/include/libxml2" "-I$ports/include" "-I$d" -DHAVE_XMLPARSEDOC -DHAVE_XSLTPARSESTYLESHEETDOC -DHAVE_EXSLTFUNCREGISTER \
        -DHAVE_GUMBO_PARSE_WITH_OPTIONS -DHAVE_XMLCTXTSETOPTIONS -DHAVE_XMLSWITCHENCODINGNAME -DHAVE_XMLADDIDSAFE -DHAVE_RB_CATEGORY_WARNING -DNOKOGIRI_PACKAGED_LIBRARIES "${patches[@]}" \
        '-DNOKOGIRI_OTHER_LIBRARY_VERSIONS="libgumbo:1.0.0-nokogiri"' "$ports/lib/libexslt.a" "$ports/lib/libxslt.a" "$ports/lib/libxml2.a" "$ports/lib/libgumbo.a" -lz -lm -lpthread -Wl,--exclude-libs,ALL;;
    *) echo "build-ext.sh: no recipe for $e" >&2; exit 2;;
  esac
done
