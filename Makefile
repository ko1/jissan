# The shared Ruby test harness (~/ruby/rubyharness): `make test`, `make test CAT=array`,
# `make test STRESS=1`.  The Rust tests are `cargo test`.

INTERP ?= ./target/release/garuby
# the oracle: installed CRuby master, as saruby and koruby use
RUBY ?= $(firstword $(wildcard $(HOME)/ruby/install/master/bin/ruby) ruby)
RUBYHARNESS ?= $(HOME)/ruby/rubyharness
# shared, busy machine: few parallel runs
JOBS ?= 2
GC_STRESS_ENV = GARUBY_GC_STRESS=1 GARUBY_GC_QUIET=1
-include $(RUBYHARNESS)/harness.mk
test bench: garuby

garuby: FORCE
	cargo build --release

.PHONY: garuby FORCE
