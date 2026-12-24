#!/usr/bin/env bash
# coverage.sh GARUBY TABLE: of the C API functions the extensions of TABLE need (lines "symbol<TAB>x.so y.so ..", as
# tables/capi-symbols.tsv of ~/ruby/src/trials/2026-12-24-garuby-rails-gap), how many GARUBY has, and for each
# extension those it has not.  That a function is there does not say that it does what CRuby's does.
set -eu
have=$(mktemp); trap 'rm -f "${have:?}"' EXIT
nm -D --defined-only "${1:?garuby}" | awk '{print $3}' | sort -u > "$have"
awk -F'\t' -v H="$have" 'BEGIN {while ((getline s < H) > 0) h[s] = 1}
  {n++; ok = $1 in h; y += ok; k = split($2, x, " "); for (i = 1; i <= k; i++) {t[x[i]]++; if (!ok) {m[x[i]]++; l[x[i]] = l[x[i]] " " $1}}}
  END {printf "%d of %d\n", y, n; for (e in t) printf "%s\t%d of %d%s\n", e, t[e] - m[e], t[e], l[e] ? "\tlacks" l[e] : ""}' "${2:?table}" | { read -r a; echo "$a"; sort; }
