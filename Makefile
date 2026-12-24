# The shared Ruby test harness (~/ruby/rubyharness): `make test`, `make test CAT=array`,
# `make test STRESS=1`, `make test JIT=1` (also with STRESS=1).  The Rust tests are `cargo test`.

# JIT=1: JIT mode, everything hot at its first call (docs/jit.md 4.7)
JIT ?=
JIT_ENV = GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1
INTERP ?= $(if $(JIT),env $(JIT_ENV) ,)./target/release/garuby
# the oracle: installed CRuby master, as saruby and koruby use
RUBY ?= $(firstword $(wildcard $(HOME)/ruby/install/master/bin/ruby) ruby)
RUBYHARNESS ?= $(HOME)/ruby/rubyharness
# shared, busy machine: few parallel runs
JOBS ?= 2
GC_STRESS_ENV = GARUBY_GC_STRESS=1 GARUBY_GC_QUIET=1
# files that only wait for the timeout (SKIP_LIST= runs them all)
SKIP_LIST ?= $(if $(STRESS),tools/known-hangs-stress.list,tools/known-hangs.list)
-include $(RUBYHARNESS)/harness.mk
# also list the files whose exit status is not CRuby's (a Rust panic: 101), as RCDIFF lines
RUNSPECS += --rc-diff
test bench: garuby

garuby: FORCE
	cargo build --release

.PHONY: garuby FORCE
