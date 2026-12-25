#!/bin/bash
# The gates before a merge (docs/tests.md has what to run for which change).
#   tools/gate.sh --dir DIR [options] quick|jit|gc|full
# DIR: scratch; holds the pinned binaries, a pinned clone of rubyharness, every output, results.tsv.
# Run it again with the same DIR to resume: stages that passed are kept, the others run again.
#   --old BIN        run rubyharness with this binary too, and compare (without it only crashes, panics
#                    and timeouts are judged)
#   --new BIN        take this binary instead of building the tree (the stages that need the tree,
#                    `build` and `cargo`, are then left out, and the table says so)
#   --cat PREFIX     rubyharness: only t/**/PREFIX*.rb
#   --seeds A-B      jitfuzz: these seeds (default 1 + 200 for quick, + 1000 for the others)
#   --only S[,S..]   only these stages;  --list: the stages of the level, and nothing else
#   --harness DIR    default ~/ruby/rubyharness (cloned to DIR/harness)
# Levels: quick | jit | gc | full | lang (a change to the compiler or a builtin: + CRuby's own tests, tests/rb's
# expected values).  `spec`, `btest`, `spec-jit` (full and lang) compare ruby/spec and bootstraptest per file with
# tools/upstream/baseline/; to raise the baseline after an improvement the stage prints the command.
# Exit status 0: every stage passed.  The last line is always `GATE-END rc=..`.
set -uo pipefail
T=$(cd "$(dirname "$0")/.." && pwd)
D='' OLD='' NEW='' CAT='' SEEDS='' ONLY='' LIST='' LEVEL='' H=$HOME/ruby/rubyharness
RUBY=${RUBY:-$HOME/ruby/install/master/bin/ruby}
OPTCARROT=${OPTCARROT:-$HOME/ruby/var/ruby-bench/benchmarks/optcarrot}
JOBS=${JOBS:-2}
usage() { sed -n '2,20p' "$0" >&2; echo "GATE-END rc=2"; exit 2; }
while [ $# -gt 0 ]; do
  case $1 in
    --dir) D=${2:?}; shift 2;; --old) OLD=$(realpath "${2:?}"); shift 2;; --new) NEW=$(realpath "${2:?}"); shift 2;;
    --cat) CAT=${2:?}; shift 2;; --seeds) SEEDS=${2:?}; shift 2;; --only) ONLY=${2:?}; shift 2;;
    --harness) H=${2:?}; shift 2;; --list) LIST=1; shift;;
    quick|jit|gc|full|lang) LEVEL=$1; shift;; *) usage;;
  esac
done
case $LEVEL in
  quick) STAGES="static build cargo checksum cext mt-plain mt-jit30 fuzz";;
  jit)   STAGES="static build cargo checksum cext rbcheck mt-plain mt-jit1 mt-jit30 mt-exit mt-jitnoopt fuzz";;
  gc)    STAGES="static build cargo checksum gcbuild gcmodes cext mt-plain mt-stress mt-jitstress fuzz";;
  full)  STAGES="static build cargo checksum rbcheck gcbuild gcmodes cext mt-plain mt-jit1 mt-jit30 mt-exit mt-jitnoopt mt-noopt mt-stress mt-jitstress spec btest spec-jit rbexp refuzz tfuzz-spin tfuzz tfuzz-modes tfuzz-chk fuzz";;
  lang)  STAGES="static build cargo checksum cext mt-plain mt-noopt spec btest rbexp refuzz fuzz";;
  *) usage;;
esac
# quick runs rubyharness only for a --cat
if [ "$LEVEL" = quick ] && [ -z "$CAT" ]; then STAGES=${STAGES/ mt-plain mt-jit30/}; fi
if [ -n "$NEW" ]; then STAGES=${STAGES/ build cargo/}; STAGES=${STAGES/ gcbuild gcmodes/}; STAGES=${STAGES/ tfuzz-chk/}; fi
if [ -n "$ONLY" ]; then
  for s in ${ONLY//,/ }; do case " $STAGES " in *" $s "*) ;; *) echo "no stage $s in $LEVEL: $STAGES" >&2; echo "GATE-END rc=2"; exit 2;; esac; done
  STAGES=${ONLY//,/ }
fi
[ -n "$LIST" ] && { echo "$STAGES"; echo "GATE-END rc=0"; exit 0; }
[ -n "$D" ] || usage
mkdir -p "$D" && D=$(cd "$D" && pwd) || { echo "GATE-END rc=2"; exit 2; }
exec 9> "$D/lock"
flock -n 9 || { echo "another gate runs in $D" >&2; echo "GATE-END rc=2"; exit 2; }
ENDED=
trap '[ -n "$ENDED" ] || echo "GATE-END rc=3 (stopped before the end)"' EXIT
finish() { ENDED=1; echo "GATE-END rc=$1"; exit "$1"; }
die() { echo "$*" >&2; finish 2; }
mkdir -p "$D/done" "$D/out" "$D/cwd" "$D/tmp"
export TMPDIR=$D/tmp
cap() { local m=$1 s=$2; shift 2; systemd-run --user --scope -q -p MemoryMax="$m" -p MemorySwapMax=0 nice -n 5 timeout -s KILL "$s" "$@"; }
heavy() { if command -v saruby-heavy > /dev/null; then nice -n 5 saruby-heavy "$@"; else nice -n 5 "$@"; fi; }

# What the results are of.  A DIR is for one tree, one pair of binaries, one harness, one set of options.
tree() { git -C "$T" rev-parse HEAD; git -C "$T" diff HEAD -- crates tools Cargo.toml Cargo.lock | md5sum; }
key() { echo "new ${NEW:+$(md5sum < "$NEW")}"; [ -n "$NEW" ] || tree; echo "old ${OLD:+$(md5sum < "$OLD")}"; echo "cat $CAT seeds $SEEDS"; }
if [ -f "$D/key" ]; then
  key | cmp -s - "$D/key" || die "$D holds the results of other sources or options: give a new --dir"
else
  git clone -q "$H" "$D/harness" || die "cannot clone $H"
  [ -z "$OLD" ] || cp "$OLD" "$D/garuby-old" || die "cannot copy $OLD"
  [ -z "$NEW" ] || cp "$NEW" "$D/garuby-new" || die "cannot copy $NEW"
  key > "$D/key"
fi
G=$D/garuby-new
[ -n "$SEEDS" ] || { [ "$LEVEL" = quick ] && SEEDS=1-200 || SEEDS=1-1000; }
echo "gate $LEVEL: tree $(git -C "$T" describe --always --dirty), harness $(git -C "$D/harness" rev-parse --short HEAD), $("$RUBY" -v), load $(cut -d' ' -f1 /proc/loadavg)"

# Every stage function prints one line (the detail) and returns 0 only if all it wanted was there and right.
st_static() {
  local a b c
  a=$(ruby "$T/tools/check_todo.rb" | tail -1) || { echo "todo: $a"; return 1; }
  b=$(ruby "$T/tools/check_bassan_doc.rb" | tail -1) || { echo "bassan doc: $b"; return 1; }
  c=$(ruby "$T/tools/gc_audit.rb" --check | tail -1) || { echo "gc_audit: $c"; return 1; }
  b=$(ruby "$T/tools/check_cext_hooked.rb" "$T" | tail -3) || { echo "cext hooked: $b"; return 1; }
  echo "$a; $c; $b; unsafe lines $(grep -rn unsafe "$T"/crates/*/src | wc -l)"
}
st_build() {
  (cd "$T" && heavy cargo build --release) > "$D/out/build.txt" 2>&1 || { echo "build failed: out/build.txt"; return 1; }
  local w; w=$(grep -cE '^warning' "$D/out/build.txt")
  cp "$T/target/release/garuby" "$G" || return 1
  echo "warnings $w, md5 $(md5sum < "$G" | cut -c1-10)"
  [ "$w" = 0 ]
}
st_cargo() {
  local f=$D/out/cargo-test.txt rc ok bad
  (cd "$T" && cap 8G 5400 cargo test --release) > "$f" 2>&1; rc=$?
  ok=$(grep -cE '^test result: ok' "$f"); bad=$(grep -cE '^test .* \.\.\. FAILED' "$f")
  echo "exit $rc, $ok suites ok, $bad tests failed, warnings $(grep -cE '^warning' "$f")"
  [ $rc = 0 ] && [ "$ok" -gt 0 ] && [ "$(grep -cE '^warning' "$f")" = 0 ]
}
st_checksum() {
  local j c r=0 all=
  for j in 0 1; do
    c=$(cd "$OPTCARROT" && GARUBY_JIT=$j GARUBY_JIT_CHECK=1 cap 4G 600 "$G" bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes 2>&1 | sed -n 's/^checksum: *//p')
    all="$all jit=$j ${c:-none}"
    [ "$c" = 59662 ] || r=1
  done
  echo "Optcarrot (59662):$all"; return $r
}
# run_rb LOG < jobs: a job is "BIN FILE ENV..", JOBS at a time; a line in LOG for each whose stdout is not
# .expected, that panicked, or that did not end in RB_LIMIT seconds.  Prints "N runs, M differ (LOG)".
run_rb() {
  local log=$1 n
  rm -f "${log:?}"; : > "$log"
  cat > "$D/tmp/rb.jobs"; n=$(wc -l < "$D/tmp/rb.jobs")
  xargs -P "$JOBS" -L 1 "$D/one_rb.sh" "$log" < "$D/tmp/rb.jobs" || { echo "xargs failed"; return 1; }
  echo "$n runs, $(wc -l < "$log") differ or do not end (${log#"$D"/})"
  [ "$n" -gt 0 ] && [ ! -s "$log" ]
}
cat > "$D/one_rb.sh" <<'EOS'
#!/bin/bash
# one_rb.sh LOG BIN FILE ENV..
log=$1 g=$2 f=$3; shift 3
case ${!#} in RB_LIMIT=*) RB_LIMIT=${!##*=}; set -- "${@:1:$#-1}";; esac
o=$(mktemp) e=$(mktemp)
cd "$(dirname "$f")" || exit 255
env -u TZ "$@" GARUBY_GC_QUIET=1 systemd-run --user --scope -q -p MemoryMax=4G -p MemorySwapMax=0 nice -n 5 timeout -s KILL "${RB_LIMIT:-300}" "$g" "$(basename "$f")" < /dev/null > "$o" 2> "$e"; rc=$?
if ! cmp -s "$o" "${f%.rb}.expected" || grep -aq 'panicked at' "$e"; then
  echo "DIFF $(basename "$f") rc $rc [$*] $(grep -a -m1 -A1 'panicked at' "$e" | tr '\n' ' ' | cut -c1-300)" >> "$log"
fi
rm -f "$o" "$e"; exit 0
EOS
chmod +x "$D/one_rb.sh"
# tests/rb with the check of exits, at the thresholds 1, 3, 30
st_rbcheck() {
  local f t
  for f in "$T"/crates/garuby/tests/rb/*.rb; do
    for t in 1 3 30; do echo "$G $f GARUBY_JIT=1 GARUBY_JIT_CHECK=1 GARUBY_JIT_THRESHOLD=$t"; done
    # no signal comes, but every place where one could be taken goes its slow way (docs/interrupts.md 7)
    echo "$G $f GARUBY_INT_STRESS=1000000007"
    echo "$G $f GARUBY_INT_STRESS=1000000007 GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=3"
    # does each variable keep its object (crates/garuby/src/locals.rs)
    echo "$G $f GARUBY_CHECK_LOCALS=1 GARUBY_GC_THRESHOLD_MIN=4096"
    echo "$G $f GARUBY_CHECK_LOCALS=1 GARUBY_GC_STRESS=7"
    # the bodies of methods compiled when they are read (docs/lazy-compile.md)
    echo "$G $f GARUBY_EAGER_COMPILE=1"
    echo "$G $f GARUBY_EAGER_COMPILE=1 GARUBY_JIT=1 GARUBY_JIT_CHECK=1 GARUBY_JIT_THRESHOLD=1"
  done | run_rb "$D/out/rbcheck.txt"
}
st_gcbuild() {
  (cd "$T" && CARGO_TARGET_DIR=$D/target-chk heavy cargo build --release --features garuby/gc_check) > "$D/out/gcbuild.txt" 2>&1 || { echo "build failed: out/gcbuild.txt"; return 1; }
  cp "$D/target-chk/release/garuby" "$D/garuby-chk" && echo "md5 $(md5sum < "$D/garuby-chk" | cut -c1-10)"
}
# C extensions (docs/cext.md): the API tests, json and racc against CRuby; with the checking build too if the level made one
st_cext() {
  local r=0 x
  "$T/crates/garuby/cext/test/run.sh" "$G" "$D/out/cext" "$RUBY" > "$D/out/cext.txt" 2>&1 || r=1
  x=$(grep -c '^cext [a-z+ ]*[a-z-]*:' "$D/out/cext.txt")
  if [ -x "$D/garuby-chk" ]; then
    CHECKING=1 LIMIT=1200 "$T/crates/garuby/cext/test/run.sh" "$D/garuby-chk" "$D/out/cext-chk" "$RUBY" > "$D/out/cext-chk.txt" 2>&1 || r=1
    x="$x + checking build $(grep -c '^cext [a-z+ ]*[a-z-]*:' "$D/out/cext-chk.txt")"
  fi
  echo "$x runs; $(cat "$D"/out/cext.txt "$D"/out/cext-chk.txt 2> /dev/null | grep '^cext: ' | sort -u | head -4 | tr '\n' ' ')"
  [ $r = 0 ]
}
# gc_root_*, jit_* : the checking build, and the plain one with small heaps (docs/gc.md "Validation")
st_gcmodes() {
  local f t l c=$D/garuby-chk
  [ -x "$c" ] || { echo "no garuby-chk (stage gcbuild)"; return 1; }
  for f in "$T"/crates/garuby/tests/rb/{gc_root,jit}_*.rb; do
    for t in 1 30; do echo "$G $f GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=$t GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1"; done
    # 300 s are not enough for it on the checking build (2026-12-24); it runs in the lines above and in cargo test
    case $f in */jit_array_leaf.rb) continue;; esac
    # 70 to 100 s each, but more than 300 under load (2026-12-25: the instructions are those of master)
    case $f in */jit_new.rb | */jit_last_match_gc.rb | */jit_shape_ops_*.rb) l=RB_LIMIT=900;; *) l=;; esac
    echo "$c $f GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges GARUBY_CHECK_LOCALS=1 $l"
    for t in 1 30; do
      echo "$c $f GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=$t GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges $l"
      echo "$c $f GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=$t GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_STRESS_CALLS=1 $l"
    done
  done | run_rb "$D/out/gcmodes.txt"
}
# mt NAME TIMEOUT SKIP ENV..: rubyharness with the old binary (if any) and the new one, one after the other
mt() {
  local name=$1 to=$2 skip=$T/tools/$3 b f rc=0 line='' ran; shift 3
  for b in ${OLD:+old} new; do
    f=$D/out/mt-$name-$b
    rm -rf "${f:?}.panics" "${f:?}.panics.log" "${f:?}.panics.err"; mkdir -p "$f.panics"
    (cd "$D/cwd" && nice -n 5 timeout -s KILL 10800 "$RUBY" "$D/harness/tools/run_specs.rb" --jobs "$JOBS" --timeout "$to" --skip-list "$skip" \
      --pattern "$CAT*.rb" --interp "env $* $D/panic_log.sh $f.panics $D/garuby-$b" --diff "$RUBY" --dir "$D/harness/t") > "$f.txt" 2> "$f.err"
    ran=$?
    grep -q '^TOTAL' "$f.txt" || { echo "$b: no TOTAL line (exit $ran): $(tail -c 200 "$f.err" | tr '\n' ' ')"; return 1; }
    ls "$f.panics" | sort > "$f.panics.txt"
    line="$line $b $(awk '/^TOTAL/ {print "PASS " $2 " FAIL " $3 " CRASH " $4 " WCRASH " $5 " TIMEO " $6 " REFTO " $7 " REFBAD " $8}' "$f.txt"), panics $(wc -l < "$f.panics.txt");"
  done
  mt_judge "$name" || rc=1
  echo "$line$(cat "$D/tmp/judge")"
  return $rc
}
files_of() { sed -n "/^$1 (/,/^\$/p" "$2" | grep '^  ' | sort; }
mt_judge() {
  local n=$D/out/mt-$1-new o=$D/out/mt-$1-old s x r=0 pn po
  : > "$D/tmp/judge"
  [ -n "$OLD" ] || { o=$D/tmp/none; : > "$o.txt"; : > "$o.panics.txt"; }
  for s in WHOLE_CRASH TIMEOUT; do
    x=$(comm -13 <(files_of $s "$o.txt") <(files_of $s "$n.txt") | sed 's/.*\///' | tr '\n' ' ')
    [ -z "$x" ] || { echo " new $s: $x" >> "$D/tmp/judge"; r=1; }
  done
  x=$(comm -13 "$o.panics.txt" "$n.panics.txt" | wc -l)
  [ "$x" = 0 ] || { echo " $x programs panic only with new ($n.panics)" >> "$D/tmp/judge"; r=1; }
  if [ -n "$OLD" ]; then
    pn=$(awk '/^TOTAL/ {print $2}' "$n.txt"); po=$(awk '/^TOTAL/ {print $2}' "$o.txt")
    # line by line (tools/mt_cmp.rb): one line PASS -> FAIL is a failure; the totals are only shown
    ruby "$T/tools/mt_cmp.rb" --old "$o.panics.log" --new "$n.panics.log" --harness "$D/harness" --flaky "$T/tools/mt-flaky.list" --cache "$D/refs" > "$n.cmp.txt" 2>&1 || r=1
    echo " [PASS $po -> $pn] $(head -1 "$n.cmp.txt" | cut -c1-200)" >> "$D/tmp/judge"
    grep -E '^(REGRESSED|NEWSTOP)' "$n.cmp.txt" | head -5 | sed 's/^/ /' >> "$D/tmp/judge"
    grep -q '^MTCMP' "$n.cmp.txt" || { echo " mt_cmp.rb did not finish (out/mt-$1-new.cmp.txt)" >> "$D/tmp/judge"; r=1; }
  fi
  return $r
}
# run_specs.rb counts a Rust panic (status 101) as lines that differ, and shows no stderr: note them here
cat > "$D/panic_log.sh" <<'EOS'
#!/bin/bash
# panic_log.sh LOGDIR GARUBY FILE..: runs GARUBY; a program that panics is copied to LOGDIR/<md5>.rb.  For tools/mt_cmp.rb it
# also keeps, in LOGDIR.log, the stdout (out/<md5>.o) and "exit-status uncaught-exception panic" (rc/<md5>) of every program.
L=$1; shift
f=${@: -1}
m=$(md5sum < "$f" | cut -c1-12)
mkdir -p "$L.log/out" "$L.log/rc"
e=$(mktemp)
# (`timeout` ends this script; a GARUBY that rescues the TERM's exception would run on for ever: it goes with its parent)
with=; command -v setpriv > /dev/null && with="setpriv --pdeathsig KILL"
$with "$@" 2> "$e" | tee "$L.log/out/$m.o"; rc=${PIPESTATUS[0]}
exc=0; pan=0
grep -aqE ':[0-9]+:in .*\([A-Z][A-Za-z:]*\)$' "$e" && exc=1
if grep -aq 'panicked at' "$e"; then
  pan=1; cp "$f" "$L/$m.rb"; mkdir -p "$L.err"; cp "$e" "$L.err/$m.txt"
fi
echo "$rc $exc $pan" > "$L.log/rc/$m"
cat "$e" >&2; rm -f "$e"; exit $rc
EOS
chmod +x "$D/panic_log.sh"
st_mt-plain()     { mt plain 15 known-hangs.list X_=1; }
st_mt-noopt()     { mt noopt 15 known-hangs.list GARUBY_NO_OPT=1; }
st_mt-jit1()      { mt jit1 15 known-hangs.list GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1; }
st_mt-jit30()     { mt jit30 15 known-hangs.list GARUBY_JIT=1 GARUBY_JIT_CHECK=1; }
st_mt-exit()      { mt exit 15 known-hangs.list GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1 GARUBY_JIT_EXIT_STRESS=3; }
st_mt-jitnoopt()  { mt jitnoopt 15 known-hangs.list GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1 GARUBY_NO_OPT=1; }
st_mt-stress()    { mt stress 120 known-hangs-stress.list GARUBY_GC_STRESS=1 GARUBY_GC_QUIET=1 GARUBY_CHECK_LOCALS=1; }
st_mt-jitstress() { mt jitstress 120 known-hangs-stress.list GARUBY_GC_STRESS=1 GARUBY_GC_QUIET=1 GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1; }
# CRuby's own tests (tools/upstream): per file against tools/upstream/baseline/<kind>.tsv, which says the CRuby revision its
# sources are of; run.rb takes the sources of that revision, so a CRuby of another day does not move them.
# up KIND [JIT-THRESHOLD]: a file with fewer passing examples than the baseline (or none counted) fails; the worse ones
# are run again alone once (a time limit that load moved).  Better ones are listed with the command that raises the baseline.
up() {
  local kind=$1 thr=${2:-} up=$T/tools/upstream base rev o x rc names=()
  base=$up/baseline/$kind.tsv
  [ -f "$base" ] || { echo "no baseline $base"; return 1; }
  rev=$(sed -n '1s/.*CRuby \([0-9a-f]\{40\}\).*/\1/p' "$base")
  [ -n "$rev" ] || { echo "no revision in the head of $base"; return 1; }
  o=$D/out/up-$kind${thr:+-jit$thr}
  rm -rf "${o:?}" "${o:?}-retry"
  ruby "$up/run.rb" --garuby "$G" --out "$o" --rev "$rev" --jobs "$JOBS" ${thr:+--jit-threshold "$thr"} "$kind" > "$o.txt" 2>&1
  [ -s "$o/$kind.tsv" ] || { echo "run.rb gave no $kind.tsv (out/up-$kind.txt): $(tail -c 200 "$o.txt" | tr '\n' ' ')"; return 1; }
  ruby "$up/baseline.rb" check "$base" "$o/$kind.tsv" > "$o.cmp" 2>&1; rc=$?
  if [ $rc = 1 ]; then
    mapfile -t names < <(sed -n 's/^WORSE  \([^:]*\): .*/\1/p' "$o.cmp")
    ruby "$up/run.rb" --garuby "$G" --out "$o-retry" --rev "$rev" --jobs 1 ${thr:+--jit-threshold "$thr"} "$kind" "${names[@]}" > "$o-retry.txt" 2>&1
    ruby "$up/baseline.rb" check "$base" "$o/$kind.tsv" "$o-retry/$kind.tsv" > "$o.cmp" 2>&1; rc=$?
  fi
  x=$(head -1 "$o.cmp")
  echo "sources of CRuby ${rev:0:10} (baseline's; oracle now $("$RUBY" -e 'print RUBY_REVISION[0, 10]')): $x"
  grep -E '^(WORSE|REVISION)' "$o.cmp" | head -8 | sed 's/^/ /'
  grep -E '^to raise' "$o.cmp"
  [ $rc = 0 ]
}
st_spec()     { up spec; }
st_btest()    { up btest; }
st_spec-jit() { up spec 30; }
# tests/rb's .expected against the oracle of today
st_rbexp() {
  local x
  x=$(ruby "$T/tools/rb_expected_check.rb" --dir "$D/out/rbexp" --jobs "$JOBS" | tail -4)
  echo "$x" | head -3 | tr '\n' ' '
  echo "$x" | grep -q 'RBEXP-END rc=0'
}
# random regexps (tools/refuzz), as they are and with every failure remembered from the first on
st_refuzz() {
  local m x r=0 line=
  for m in '' 1; do
    x=$(GARUBY_RE_MEMO=$m cap 4G 3600 "$RUBY" "$T/tools/refuzz/run.rb" --garuby "$G" --out "$D/out/refuzz$m" --show 0 1 10000 2>&1 | tail -1) || r=1
    line="$line${m:+; with the memo} ${x#refuzz: }"
  done
  echo "$line"
  [ $r = 0 ]
}
# random programs of Threads (tools/threadfuzz) against CRuby.  Time matters in them: few at once.
# tfuzz NAME BIN LIMIT FIRST COUNT ARGS..   TFUZZ=N: N programs at most in each stage (to try the stages)
tfuzz() {
  local n=$1 b=$2 l=$3 from=$4 count=$5 rc x; shift 5
  [ -n "${TFUZZ:-}" ] && [ "$TFUZZ" -lt "$count" ] && count=$TFUZZ
  LIMIT=$l cap 8G 10800 "$RUBY" "$T/tools/threadfuzz/run.rb" --garuby "$b" --out "$D/out/$n" --jobs $((JOBS < 6 ? JOBS : 6)) "$@" "$from" $((from + count - 1)) > "$D/out/$n.txt" 2>&1; rc=$?
  x=$(grep '^threadfuzz: ' "$D/out/$n.txt") || { echo "no summary (exit $rc): out/$n.txt"; return 1; }
  echo "${x#threadfuzz: }; CRuby itself failed: $(grep -c 'CRuby itself failed' "$D/out/$n.txt"); $(sed -n 's/^\(left out.*: [0-9]*\).*/\1/p' "$D/out/$n.txt")"
  [ $rc = 0 ]
}
st_tfuzz-spin()  { tfuzz tfuzz-spin "$G" 100 10000 1050 --modes plain --spin; }
st_tfuzz()       { tfuzz tfuzz "$G" 100 12000 1050 --modes plain; }
st_tfuzz-modes() { tfuzz tfuzz-modes "$G" 150 15000 60 --spin; }
st_tfuzz-chk()   { [ -x "$D/garuby-chk" ] || { echo "no garuby-chk (stage gcbuild)"; return 1; }; tfuzz tfuzz-chk "$D/garuby-chk" 600 14000 40 --modes calls,jit-calls,gc,jit30; }
st_fuzz() {
  local a b o=$D/out/fuzz rc x
  a=${SEEDS%-*} b=${SEEDS#*-}
  rm -rf "${o:?}"
  cap 4G 10800 "$RUBY" "$T/tools/jitfuzz/run.rb" --garuby "$G" --out "$o" --quiet "$a" "$b" > "$o.txt" 2>&1; rc=$?
  [ -s "$o/summary.txt" ] || { echo "no summary (exit $rc): out/fuzz.txt"; return 1; }
  x=$(grep -cE '^[0-9]+ (jit|crash|gc|noopt|timeout) ' "$o/log.txt")
  echo "seeds $a-$b exit $rc: $(sed -n 1,2p "$o/summary.txt" | tr '\n' ' '); jit / crash / gc / noopt / timeout: $x"
  [ "$x" = 0 ]
}

R=$D/results.tsv; touch "$R"; RC=0
for s in $STAGES; do
  d=$D/done/$s; [ $s = fuzz ] && d=$d-$SEEDS   # quick's seeds do not stand for jit's
  if [ -f "$d" ]; then echo "-- $s: passed before"; continue; fi
  case $s in checksum|rbcheck|gcmodes|cext|mt-*|tfuzz*|spec|btest|spec-jit|fuzz) [ -x "$G" ] || { echo "-- $s: no garuby-new (stage build)"; printf '%s\tFAIL\t0\tno garuby-new\n' "$s" >> "$R"; RC=1; continue; };; esac
  echo "-- $s ($(date +%H:%M:%S))"
  t0=$SECONDS
  msg=$("st_$s"); rc=$?
  [ $rc = 0 ] && { v=ok; touch "$d"; } || { v=FAIL; RC=1; }
  printf '%s\t%s\t%s\t%s\n' "$s" "$v" $((SECONDS - t0)) "$(echo "$msg" | tr '\n\t' '  ')" >> "$R"
done
echo; printf '%-12s %-5s %6s  %s\n' stage result sec detail
for s in $STAGES; do   # the last run of each stage
  awk -F'\t' -v s="$s" '$1 == s {l = $0} END {if (l == "") {printf "%-12s %-5s\n", s, "NONE"; exit 1} split(l, a, "\t"); printf "%-12s %-5s %6d  %s\n", a[1], a[2], a[3], a[4]}' "$R" || RC=1
done
[ -z "$NEW" ] || echo "(--new: build, cargo test and the checking build were not run)"
finish $RC
