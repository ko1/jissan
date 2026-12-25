#!/bin/bash
# odd_args.sh GARUBY OUTDIR [PATTERN]: odd_args.rb for every built-in method (those whose "CLASS METHOD"
# matches PATTERN, as "^(Hash|Set|Array) "), against CRuby.  OUTDIR/summary.txt: the methods that ended the process (a panic, a signal, 60 s), then
# the number of CRuby's lines that are not there.  Exit 1 if a process ended so.  Env settings (GARUBY_JIT=1 ..) go through.
set -u
here=$(cd "$(dirname "$0")" && pwd)
g=$(realpath "${1:?garuby}"); mkdir -p "${2:?outdir}"; out=$(realpath "$2"); pat=${3:-.}
ruby=${RUBY:-$HOME/ruby/install/master/bin/ruby}
cap() { systemd-run --user --scope -q -p MemoryMax=2G -p MemorySwapMax=0 timeout -s KILL 60 "$@"; }
"$ruby" "$here/odd_args.rb" list | grep -E -- "$pat" > "$out/list"
bad=0 n=0 lines=0
: > "$out/summary.txt"
while read -r c m; do
  k=$(printf '%s_%s' "$c" "$m" | od -An -tx1 | tr -d ' \n')
  [ -s "$out/$k.cruby" ] || cap "$ruby" "$here/odd_args.rb" "$c" "$m" > "$out/$k.cruby" 2> /dev/null < /dev/null
  cap "$g" "$here/odd_args.rb" "$c" "$m" > "$out/$k.garuby" 2> "$out/$k.err" < /dev/null; rc=$?
  n=$((n + 1)) d=$(diff "$out/$k.cruby" "$out/$k.garuby" | grep -c '^<') lines=$((lines + d))
  if [ $rc -gt 1 ] || grep -q 'panicked' "$out/$k.err"; then
    bad=$((bad + 1)); echo "ENDED rc=$rc $c $m ($k): $(grep -m1 -A1 panicked "$out/$k.err" | tr '\n' ' ' | cut -c1-200)" >> "$out/summary.txt"
  elif [ "$d" -gt 0 ]; then echo "$d lines $c $m ($k)" >> "$out/summary.txt"; fi
done < "$out/list"
grep ENDED "$out/summary.txt"
echo "odd_args: $n methods, $bad ended the process, $lines lines unlike CRuby"
[ $bad = 0 ]
