#!/usr/bin/env bash
# run.sh GARUBY OUTDIR [RUBY]: the tests of the layer for C extensions (docs/cext.md).  Every program is built for CRuby
# and for garuby and must print the same under both, also with GC stress; `known-diff.txt` has the lines of api_test.rb
# that differ for another reason than the layer.  Prints one line for each run; exit 0: all as wanted.
set -u
here=$(cd "$(dirname "$0")" && pwd)
g=$(realpath "${1:?garuby}"); mkdir -p "${2:?outdir}"; out=$(realpath "$2"); ruby=${3:-$HOME/ruby/install/master/bin/ruby}
build=$here/../build.sh; bad=0
ulimit -c 0
cap() { local s=$1; shift; systemd-run --user --scope -q -p MemoryMax=4G -p MemorySwapMax=0 timeout -s KILL "$s" "$@"; }
fail() { echo "cext: $*"; bad=1; }
norm() { sed -E 's/0x[0-9a-f]{8,16}/0xXXXX/g' "$1"; }
names() { cut -d: -f1 | LC_ALL=C sort -u; }

for r in "RUBY=$ruby" ""; do
  d=$out/${r:+cruby}; [ -n "$r" ] || d=$out/garuby
  env $r "$build" "$d" cext_api_test "$here/api_test.c" > /dev/null || fail "api_test.c does not build"
  env $r "$build" "$d" cext_gc_test "$here/gc_test.c" > /dev/null || fail "gc_test.c does not build"
  env $r "$build" "$d" cext_core_test "$here/core_test.c" > /dev/null || fail "core_test.c does not build"
done
cap 60 "$ruby" "$here/api_test.rb" "$out/cruby" > "$out/api.cruby" 2>&1
cap 60 "$ruby" "$here/gc_test.rb" "$out/cruby" > "$out/gc.cruby" 2>&1
cap 60 "$ruby" "$here/core_test.rb" "$out/cruby" > "$out/core.cruby" 2>&1
[ "$(tail -1 "$out/gc.cruby")$(tail -1 "$out/core.cruby")" = donedone ] || fail "gc_test.rb or core_test.rb stops under CRuby"

# run NAME ENV...: the three programs
run() {
  local n=$1 t d; shift
  for t in api gc core; do
    cap "${LIMIT:-300}" env GARUBY_GC_QUIET=1 "$@" "$g" "$here/${t}_test.rb" "$out/garuby" > "$out/$t.$n" 2>&1 || fail "$t $n: exit $?: $(tail -1 "$out/$t.$n")"
  done
  d=$(diff <(norm "$out/api.cruby") <(norm "$out/api.$n") | grep '^>' | cut -c3- | names | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
  [ -z "$d" ] || fail "api $n differs in: $(echo $d)"
  diff <(norm "$out/gc.cruby") <(norm "$out/gc.$n") > "$out/gc.$n.diff" || fail "gc $n differs: $(head -3 "$out/gc.$n.diff" | tr '\n' ' ')"
  diff <(norm "$out/core.cruby") <(norm "$out/core.$n") > "$out/core.$n.diff" || fail "core $n differs: $(head -3 "$out/core.$n.diff" | tr '\n' ' ')"
  echo "cext $n: api $(grep -c ': ' "$out/api.$n") lines ($(diff <(norm "$out/api.cruby") <(norm "$out/api.$n") | grep -c '^>') known differences), gc $(wc -l < "$out/gc.$n"), core $(wc -l < "$out/core.$n") lines"
}
run plain
run jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
run stress GARUBY_GC_STRESS=1
run stress-ranges GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges
run small-poison GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1
run jit-stress GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1 GARUBY_GC_STRESS=1
[ -z "${CHECKING:-}" ] || run calls GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges

# the programs of the reviews (review/); known-diff.txt has "NAME LABEL" of what is garuby's own lack
for t in "$here"/review/*.c; do
  t=$(basename "$t" .c)
  "$build" "$out/garuby" "$t" "$here/review/$t.c" > "$out/$t.build" 2>&1 || fail "review/$t.c does not build"
  RUBY=$ruby "$build" "$out/outc" "$t" "$here/review/$t.c" > "$out/$t.build" 2>&1 || fail "review/$t.c does not build for CRuby"
  cap 60 "$ruby" "$here/review/$t.rb" "$out/outc" > "$out/$t.cruby" 2>&1
done
review() {
  local n=$1 t d; shift
  for t in "$here"/review/*.rb; do
    t=$(basename "$t" .rb)
    # (minutes under stress: the first review's programs are for that)
    case $n/$t in *stress*/adv*) continue ;; esac
    cap "${LIMIT:-300}" env GARUBY_GC_QUIET=1 "$@" "$g" "$here/review/$t.rb" "$out/garuby" > "$out/$t.$n" 2>&1 || fail "review $t $n: exit $?: $(tail -1 "$out/$t.$n" | cut -c1-200)"
    d=$(diff <(norm "$out/$t.cruby") <(norm "$out/$t.$n") | grep '^[<>]' | cut -c3- | names | sed "s/^/$t /" | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
    [ -z "$d" ] || fail "review $n differs in: $(echo $d)"
  done
  echo "cext review $n: $(cat "$here"/review/*.rb | grep -c '^t(') cases"
}
# cases that ended the process when they failed, each in a process of its own
single() {
  local n=$1 t w k=0; shift
  for t in "g2 argv1" "g2 argv9" "g2 argvl" "g2 argvl9" "g2 reg" "g2 arr" "g2 rec" "g2 deep" "g4 bigbuf" "g4 bigstr" "g4 bigres" "g4 bigmal" "g4 bigexp" "g4 ary_neg" "g4 twice"; do
    w=${t#* } t=${t% *} k=$((k + 1))
    W=$w cap 60 "$ruby" "$here/review/$t.rb" "$out/outc" > "$out/w.cruby" 2>&1
    W=$w cap 120 env GARUBY_GC_QUIET=1 "$@" "$g" "$here/review/$t.rb" "$out/garuby" > "$out/w.$n" 2>&1
    cmp -s "$out/w.cruby" "$out/w.$n" || fail "review $t W=$w $n: $(tail -2 "$out/w.$n" | tr '\n' ' ' | cut -c1-200) (expected: $(head -1 "$out/w.cruby"))"
  done
  echo "cext review $n, one by one: $k cases"
}
single plain
single stress-ranges GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges
review plain
review jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
review small-poison GARUBY_GC_THRESHOLD_MIN=65536 GARUBY_GC_POISON=1
review stress-ranges GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges

# json (parser, generator) and racc (cparse), as their sources are
if "$here/../build-ext.sh" "$out/ext" racc json > "$out/build-ext.txt" 2>&1; then
  RACC_LIB=$(ls -d "${GEMS:-$(echo "$HOME"/ruby/install/master/lib/ruby/gems/*/gems)}"/racc-[0-9]*/lib | tail -1); export RACC_LIB
  cap 60 "$ruby" "$here/json_test.rb" > "$out/json.cruby" 2>&1
  [ "$(tail -1 "$out/json.cruby")" = done ] || fail "json_test.rb stops under CRuby"
  ext() {
    local n=$1; shift
    cap "${LIMIT:-300}" env GARUBY_GC_QUIET=1 GARUBY_EXTDIR="$out/ext" "$@" "$g" "$here/json_test.rb" > "$out/json.$n" 2>&1 || fail "json $n: exit $?"
    cmp -s "$out/json.cruby" "$out/json.$n" || fail "json $n differs: $(diff "$out/json.cruby" "$out/json.$n" | sed -n 2,4p | cut -c1-200 | tr '\n' ' ')"
    echo "cext json+racc $n: $(wc -l < "$out/json.$n") lines"
  }
  ext plain
  ext jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
  ext stress-ranges GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges
  ext small-poison GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1
  [ -z "${CHECKING:-}" ] || ext calls GARUBY_GC_STRESS=7 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges
else
  fail "racc or json does not build: $(grep -m1 error "$out/build-ext.txt")"
fi

# the extensions that Rails needs (stage2/), as their sources are.  sqlite3 only where the gem is.
two="digest escape bigdecimal date psych openssl"
port=$(ls -d "${SQLITE3_GEM:-/none}" "$HOME"/.rbenv/versions/*/lib/ruby/gems/*/gems/sqlite3-*/ports 2> /dev/null | sort -V | tail -1); port=${port%/ports}
if [ -n "$port" ] && RUBY=$ruby "$here/../build-ext.sh" "$out/cruby2" sqlite3 > "$out/build-sqlite3.txt" 2>&1; then two="$two sqlite3"; else echo "cext: no sqlite3 gem to build from"; fi
# (each by itself: one that does not build here must not leave the others untried)
: > "$out/build-ext2.txt"; built=
for t in socket zlib etc $two; do
  if "$here/../build-ext.sh" "$out/ext2" $t > "$out/build-$t.txt" 2>&1; then built="$built $t"; else fail "$t does not build: $(grep -m1 error "$out/build-$t.txt")"; fi
  cat "$out/build-$t.txt" >> "$out/build-ext2.txt"
done
two=$(for t in $two; do case " $built " in *" $t "*) echo $t;; esac; done | tr '\n' ' ')
if [ -n "$two" ]; then
  bd=$(ls -d "${GEMS:-$(echo "$HOME"/ruby/install/master/lib/ruby/gems/*/gems)}"/bigdecimal-[0-9]*/lib | sort -V | tail -1)
  for t in $two; do cap 60 "$ruby" -I "$out/cruby2" -I "$bd" -I "$port/lib" "$here/stage2/$t.rb" > "$out/$t.cruby" 2>&1 || fail "stage2 $t stops under CRuby"; done
  ext2() {
    local n=$1 t d; shift
    for t in $two; do
      cap "${LIMIT:-300}" env GARUBY_GC_QUIET=1 GARUBY_EXTDIR="$out/ext2" "$@" "$g" -I "$bd" -I "$port/lib" "$here/stage2/$t.rb" > "$out/$t.$n" 2>&1 || fail "stage2 $t $n: exit $?: $(tail -1 "$out/$t.$n" | cut -c1-200)"
      d=$(diff "$out/$t.cruby" "$out/$t.$n" | grep '^[<>]' | cut -c3- | names | sed "s/^/$t /" | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
      [ -z "$d" ] || fail "stage2 $n differs in: $(echo $d)"
    done
    echo "cext stage2 $n: $(for t in $two; do cat "$out/$t.$n"; done | wc -l) lines of $two"
  }
  ext2 plain
  ext2 jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
  ext2 small-poison GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1
  ext2 stress-ranges GARUBY_GC_STRESS=17 GARUBY_GC_BACKING=fresh-ranges
  [ -z "${CHECKING:-}" ] || ext2 calls GARUBY_GC_STRESS=101 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges
fi

# socket, and what is built on it (stage3b/; apps.rb needs openssl and zlib too): only 127.0.0.1, ::1 and UNIX sockets.  The other side is a child process, CRuby.
case " $built " in *" socket "*)
  export CHILD_RUBY=$ruby
  for t in addr conn apps block fuzz; do cap 60 "$ruby" "$here/stage3b/$t.rb" > "$out/$t.cruby" 2> "$out/$t.cruby.err" < /dev/null || fail "stage3b $t stops under CRuby"; done
  ext3b() {
    local n=$1 t d; shift
    for t in addr conn apps block fuzz; do
      cap "${LIMIT:-300}" env GARUBY_GC_QUIET=1 GARUBY_EXTDIR="$out/ext2" "$@" "$g" "$here/stage3b/$t.rb" > "$out/$t.$n" 2> "$out/$t.$n.err" < /dev/null || fail "stage3b $t $n: exit $?: $(tail -1 "$out/$t.$n.err" | cut -c1-200)"
      d=$(diff "$out/$t.cruby" "$out/$t.$n" | grep '^[<>]' | cut -c3- | names | sed "s/^/$t /" | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
      [ -z "$d" ] || fail "stage3b $n differs in: $(echo $d | cut -c1-300)"
    done
    echo "cext stage3b $n: $(cat "$out/addr.$n" "$out/conn.$n" "$out/apps.$n" "$out/block.$n" "$out/fuzz.$n" | wc -l) lines of addr conn apps block fuzz"
  }
  ext3b plain
  ext3b jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
  ext3b small-poison GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1
  ext3b stress-ranges FEW=1 GARUBY_GC_STRESS=17 GARUBY_GC_BACKING=fresh-ranges
  # (a collection at each call: conn takes 3 to 4 minutes, zlib 6, on a machine with nothing else)
  [ -z "${CHECKING:-}" ] || LIMIT=${LIMIT:-1200} ext3b calls FEW=1 GARUBY_GC_STRESS=101 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges
  ;;
*) echo "cext: stage3b (socket) did NOT run" ;;
esac

# etc, io/nonblock, io/console (also with a terminal, by script(1)), zlib, and nokogiri where a gem and the sources of its libraries are
# (stage3/; racc as the gem has it for CRuby: its messages are not those of its Ruby version).  What they write to stderr is not compared: zlib's warnings of what a collection finds open.
three="etc nonblock console zlib"
if "$here/../build-ext.sh" "$out/ext3" racc etc io-nonblock io-console zlib > "$out/build-ext3.txt" 2>&1; then
  ng=${NOKOGIRI_GEM:-$(ls -d "$HOME"/.rbenv/versions/*/lib/ruby/gems/*/gems/nokogiri-[0-9]* 2> /dev/null | awk -F/ '{print $NF "\t" $0}' | sort -V | tail -1 | cut -f2)}
  export NOKOGIRI_GEM=$ng NOKOGIRI_PORTS=${NOKOGIRI_PORTS:-$out/nokogiri-ports}
  if [ -z "$ng" ] || ! "$here/../build-nokogiri-ports.sh" "$NOKOGIRI_PORTS" > "$out/build-ports.txt" 2>&1; then echo "cext: no nokogiri gem, or not the sources of its libraries, to build from"
  elif "$here/../build-ext.sh" "$out/ext3" nokogiri > "$out/build-nokogiri.txt" 2>&1 && RUBY=$ruby "$here/../build-ext.sh" "$out/cruby3" nokogiri >> "$out/build-nokogiri.txt" 2>&1; then three="$three nokogiri"
  else fail "nokogiri does not build: $(grep -m1 error "$out/build-nokogiri.txt")"; fi
  export RACC_LIB=${RACC_LIB:-}
  # one NAME OUTFILE COMMAND...: without a terminal of its own
  one() { local o=$2; case $1 in tty) shift 2; TTY=1 cap "${LIMIT:-300}" setsid -w script -qec "$(printf '%q ' "$@")" /dev/null > "$o" 2> "$o.err" < /dev/null ;; *) shift 2; cap "${LIMIT:-300}" setsid -w "$@" > "$o" 2> "$o.err" < /dev/null ;; esac; }
  command -v script > /dev/null && three="$three tty" || echo "cext: no script(1): io/console is not tried with a terminal"
  src3() { case $1 in tty) echo "$here/stage3/console.rb" ;; *) echo "$here/stage3/$1.rb" ;; esac; }
  for t in $three; do one $t "$out/$t.cruby" "$ruby" -I "$out/cruby3" -I "$ng/lib" -I "$RACC_LIB" "$(src3 $t)" || fail "stage3 $t stops under CRuby"; done
  ext3() {
    local n=$1 t d; shift
    for t in $three; do
      one $t "$out/$t.$n" env GARUBY_GC_QUIET=1 GARUBY_EXTDIR="$out/ext3" "$@" "$g" -I "$ng/lib" -I "$RACC_LIB" "$(src3 $t)" || fail "stage3 $t $n: exit $?: $(tail -1 "$out/$t.$n.err" | cut -c1-200)"
      d=$(diff "$out/$t.cruby" "$out/$t.$n" | grep '^[<>]' | cut -c3- | names | sed "s/^/$t /" | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
      [ -z "$d" ] || fail "stage3 $n differs in: $(echo $d)"
    done
    echo "cext stage3 $n: $(for t in $three; do cat "$out/$t.$n"; done | wc -l) lines of $three"
  }
  ext3 plain
  ext3 jit GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
  ext3 small-poison GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_POISON=1
  ext3 stress-ranges GARUBY_GC_STRESS=17 GARUBY_GC_BACKING=fresh-ranges
  # io/console that reads, where IO can: the terminal is fed what console_input.rb asks for
  feed() { sleep 1; for x in 'xy' 'word\n' 's3cret\n' 'l1\n' 'l2\n' 'pqr\n' '\033[5;7R' '\033[1;2R' 'pw2\n'; do printf "$x"; sleep 0.4; done; sleep 2; }
  if [ "$("$g" -e 'print $stdin.respond_to?(:getc) && $stdin.respond_to?(:wait_readable)')" = true ] && command -v script > /dev/null; then
    rm -f "$out/input.cruby" "$out/input.plain"
    feed | cap 60 script -qec "env OUT=$out/input.cruby $ruby $here/stage3/console_input.rb" /dev/null > "$out/input.cruby.tty" 2>&1
    feed | cap 60 script -qec "env OUT=$out/input.plain GARUBY_EXTDIR=$out/ext3 $g $here/stage3/console_input.rb" /dev/null > "$out/input.plain.tty" 2>&1
    [ "$(tail -1 "$out/input.cruby")$(tail -1 "$out/input.plain")" = donedone ] || fail "stage3 console_input stops: $(tail -1 "$out/input.plain.tty" | cut -c1-200)"
    d=$(diff "$out/input.cruby" "$out/input.plain" | grep '^[<>]' | cut -c3- | names | sed "s/^/input /" | LC_ALL=C comm -13 <(grep -v '^#' "$here/known-diff.txt" | names) -)
    [ -z "$d" ] || fail "stage3 console_input differs in: $(echo $d)"
    echo "cext stage3 input: $(wc -l < "$out/input.plain") lines"
  else echo "cext: io/console is not tried with input (no IO#getc yet, or no script(1))"; fi
  case " $three " in *" nokogiri "*) n=1 ;; *) n= ;; esac
  one memory "$out/memory" env NOKOGIRI="$n" GARUBY_GC_QUIET=1 GARUBY_EXTDIR="$out/ext3" "$g" -I "$ng/lib" -I "$RACC_LIB" "$here/stage3/memory.rb"
  [ "$(tail -1 "$out/memory")" = done ] || fail "stage3 memory: stopped: $(tail -1 "$out/memory.err" | cut -c1-200)"
  d=$(grep -vE ': ok$|^done$' "$out/memory"); [ -z "$d" ] || fail "stage3 memory: $(echo $d)"
  echo "cext stage3 memory: $(grep -c ': ok$' "$out/memory") kinds"
  [ -z "${CHECKING:-}" ] || LIMIT=${LIMIT:-1200} ext3 calls DROP=100 GARUBY_GC_STRESS=101 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges
else
  fail "a stage 3 extension does not build: $(grep -m1 error "$out/build-ext3.txt")"
fi

# CRuby's own .so is no extension of garuby: not by its name, and not when it is misnamed
mkdir -p "$out/misnamed" && cp "$out/cruby/cext_api_test.so" "$out/misnamed/cext_api_test.garuby.so"
for d in cruby misnamed; do
  m=$(cap 20 "$g" -I "$out/$d" -e 'begin; require "cext_api_test"; puts "LOADED"; rescue LoadError => e; puts "refused"; end' 2>&1)
  [ "$m" = refused ] || fail "the .so of $d was not refused: $m"
done
# an extension in C++
if command -v "${CXX:-c++}" > /dev/null; then
  "$build" "$out/garuby" cext_cxx_test "$here/cxx_test.cc" > /dev/null || fail "cxx_test.cc does not build"
  m=$(cap 20 "$g" -I "$out/garuby" -e 'require "cext_cxx_test"; puts hi("there")' 2>&1)
  [ "$m" = "hi there" ] || fail "cxx_test: $m"
fi
# a dmark that makes an object must stop the program with a message
"$build" "$out/garuby" cext_bad_dmark "$here/bad_dmark.c" > /dev/null || fail "bad_dmark.c does not build"
m=$(ulimit -c 0; cap 60 "$g" -I "$out/garuby" -e 'require "cext_bad_dmark"; o = CextBadDmark.new; CextBadDmark.churn(3_000_000); p o' 2>&1 | grep -c 'called by a mark or free function')
[ "$m" = 1 ] || fail "a dmark that allocates was not caught"
[ $bad = 0 ] && echo "cext: ok" || echo "cext: FAILED"
exit $bad
