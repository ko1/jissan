#!/usr/bin/env bash
# build-nokogiri-ports.sh OUT [GEM]: libxml2, libxslt and libgumbo as nokogiri's extconf.rb builds them (its patches and configure options),
# as static libraries in OUT, for `build-ext.sh .. nokogiri`.  No network: the sources are in GEM, the platform-less nokogiri-X.gem that
# `gem install` keeps in its cache/ (default: the newest here).  About a minute; what is in OUT already is kept.
set -eu
mkdir -p "${1:?out}"; out=$(cd "$1" && pwd)
[ ! -f "$out/done" ] || { echo "$out"; exit 0; }
gem=${2:-$(ls "$HOME"/.rbenv/versions/*/lib/ruby/gems/*/cache/nokogiri-*.gem "$HOME"/ruby/install/*/lib/ruby/gems/*/cache/nokogiri-*.gem 2> /dev/null | grep -E '/nokogiri-[0-9.]+\.gem$' | awk -F/ '{print $NF "\t" $0}' | sort -V | tail -1 | cut -f2)}
[ -f "$gem" ] || { echo "build-nokogiri-ports.sh: no nokogiri-X.gem with the sources of its libraries" >&2; exit 2; }
w=$out/work; rm -rf "${w:?}"; mkdir -p "$w/gem"
tar -xOf "$gem" data.tar.gz | tar -xz -C "$w/gem"
export CC=${CC:-cc}
patches() { (cd "$w/gem/patches/$1" && ls -- *.patch | tr '\n' ' ' | sed 's/ $//'); }
port() { # NAME CONFIGURE-OPTION...
  local n=$1 a d; shift
  a=$(ls "$w/gem/ports/archives/$n"-*.tar.xz)
  grep -q "$(sha256sum "$a" | cut -d' ' -f1)" "$w/gem/dependencies.yml" || { echo "$a: not the checksum of dependencies.yml" >&2; exit 1; }
  tar -xJf "$a" -C "$w"; d=$(ls -d "$w/$n"-*/)
  for p in "$w/gem/patches/$n"/*.patch; do patch -s -d "$d" -p1 < "$p"; done
  (cd "$d" && ./configure -q --prefix="$out" --disable-shared --enable-static --with-pic --disable-dependency-tracking --without-python "$@" CFLAGS="-O2 -g -fPIC" && make -s -j2 && make -s install) > "$w/$n.log" 2>&1 || { tail -5 "$w/$n.log" >&2; exit 1; }
}
port libxml2 --without-readline --with-c14n --with-debug --with-threads --with-iconv=yes
port libxslt --without-crypto --with-debug --with-libxml-prefix="$out"
mkdir -p "$w/gumbo" && cp "$w/gem/gumbo-parser/src/"* "$w/gumbo/"
CFLAGS="-fPIC -O2 -g" make -s -C "$w/gumbo" CC="$CC" libgumbo.a > "$w/gumbo.log" 2>&1 || { tail -5 "$w/gumbo.log" >&2; exit 1; }
cp "$w/gumbo/libgumbo.a" "$out/lib/" && cp "$w/gumbo/"*.h "$out/include/"
# (what Nokogiri::VERSION_INFO says of them)
printf '%s\n' "-DNOKOGIRI_LIBXML2_PATCHES=\"$(patches libxml2)\"" "-DNOKOGIRI_LIBXSLT_PATCHES=\"$(patches libxslt)\"" > "$out/patches.txt"
rm -rf "${w:?}"
touch "$out/done"; echo "$out"
