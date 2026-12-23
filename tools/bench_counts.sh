#!/bin/bash
# instructions:u of the 13 benches, without and with --jit, old against new.
#   tools/bench_counts.sh --dir DIR [--runs N] [--only BENCH,..] OLD NEW     (or one binary: no comparison)
# Per bench: the least of N runs (default 3), the spread of the N, old -> new.  No mean over benches.
# The output of every run must be CRuby's (Optcarrot: its checksum), or the row says so and the exit
# status is 1.  Raw numbers: DIR/raw.tsv.  Counts, not times (times: sp4, docs/tests.md).
set -uo pipefail
D='' RUNS=3 ONLY=''
RUBY=${RUBY:-$HOME/ruby/install/master/bin/ruby}
OPTCARROT=${OPTCARROT:-$HOME/ruby/var/ruby-bench/benchmarks/optcarrot}
B1=${BENCH1:-$HOME/ruby/src/trials/2026-11-30-garuby-sp4-perf/bench}
B2=${BENCH2:-$HOME/ruby/src/trials/2026-12-22-garuby-jit-benches/bench}
usage() { sed -n '2,7p' "$0" >&2; echo "BENCH-END rc=2"; exit 2; }
while [ $# -gt 0 ]; do
  case $1 in --dir) D=${2:?}; shift 2;; --runs) RUNS=${2:?}; shift 2;; --only) ONLY=${2:?}; shift 2;; -*) usage;; *) break;; esac
done
[ -n "$D" ] && [ $# -ge 1 ] && [ $# -le 2 ] || usage
mkdir -p "$D" && D=$(cd "$D" && pwd) || { echo "BENCH-END rc=2"; exit 2; }
L=(); [ $# = 2 ] && L=(old new) || L=(new)
i=0; for g in "$@"; do cp "$g" "$D/bench-${L[$i]}" || { echo "BENCH-END rc=2"; exit 2; }; i=$((i+1)); done
: > "$D/raw.tsv"; RC=0
cap() { systemd-run --user --scope -q -p MemoryMax=4G -p MemorySwapMax=0 timeout -s KILL 900 "$@"; }
BENCHES=${ONLY:-fib,tak,loop,gcd,optcarrot,nbody,mandelbrot,binary_trees,alloc_small,blocks,yield,inline_getter,inline_arith}
printf '%-14s %-6s %16s %16s %9s  %s\n' bench mode "${L[0]}" "$([ ${#L[@]} = 2 ] && echo new)" diff "spread (max - min)"
for b in ${BENCHES//,/ }; do
  case $b in
    optcarrot) dir=$OPTCARROT; args=(bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes); want='checksum: 59662';;
    fib|tak|loop|gcd) dir=$B1; args=("$B1/$b.rb");;
    *) dir=$B2; args=("$B2/$b.rb");;
  esac
  [ $b = optcarrot ] || want=$(cd "$dir" && cap "$RUBY" "${args[@]}") || { echo "$b: CRuby failed"; RC=1; continue; }
  for j in 0 1; do
    min=() spread=() bad=''
    for l in "${L[@]}"; do
      lo='' hi=''
      for _ in $(seq "$RUNS"); do
        out=$(cd "$dir" && GARUBY_JIT=$j cap perf stat -o "$D/perf" -x, -e instructions:u "$D/bench-$l" "${args[@]}" 2> /dev/null)
        [ $b = optcarrot ] && out=$(grep '^checksum' <<< "$out")
        [ "$out" = "$want" ] || bad="WRONG OUTPUT ($l)"
        n=$(awk -F, '/instructions/ {print $1}' "$D/perf")
        case $n in ''|*[!0-9]*) bad="NO COUNT ($l)"; n=0;; esac
        printf '%s\t%s\t%s\t%s\n' $b $j $l "$n" >> "$D/raw.tsv"
        [ -n "$lo" ] && [ "$n" -ge "$lo" ] || lo=$n
        [ -n "$hi" ] && [ "$n" -le "$hi" ] || hi=$n
      done
      min+=("$lo"); spread+=($((hi - lo)))
    done
    [ -z "$bad" ] || RC=1
    d=''; [ ${#L[@]} = 2 ] && [ "${min[0]}" -gt 0 ] && d=$(awk -v a="${min[0]}" -v b="${min[1]}" 'BEGIN {printf "%+.3f %%", (b - a) * 100 / a}')
    printf '%-14s %-6s %16s %16s %9s  %s %s\n' $b "$([ $j = 1 ] && echo --jit || echo interp)" "${min[0]}" "${min[1]-}" "$d" "${spread[*]}" "$bad"
  done
done
echo "BENCH-END rc=$RC"
exit $RC
