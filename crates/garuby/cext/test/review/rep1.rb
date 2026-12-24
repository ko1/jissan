$LOAD_PATH.unshift ARGV[0]; require "rep1"; R = Rep1
def t(l) = ($stdout.write("#{l}: #{(begin; yield.inspect; rescue Exception => e; "raised #{e.class}: #{e.message} (cause #{e.cause.inspect})"; end)}\n"); $stdout.flush)
t("the pointer of a Symbol's String after a GC") { R.symptr(:ab, 3000) }
t("a Symbol's String is one") { R.sameobj(:ab) }
t("an interned String is one") { R.interned }
t("rb_id2name of a literal") { R.lit }
t("rb_check_id of no Symbol") { R.chk("no_such_symbol_#{1 + 1}") }
# rb_errinfo is what C handles, not the exception of a `rescue` around the call (sqlite3's Statement#step raises it)
t("rb_errinfo in a rescue") { begin; raise "outer"; rescue; R.step; end }
t("rb_errinfo in a rescue of a builtin's error") { begin; Integer("x"); rescue ArgumentError; R.step; end }
t("rb_errinfo in an ensure") { r = nil; begin; raise "a"; rescue; begin; 1; ensure; r = R.step; end; end; r }
t("rb_errinfo in a rescue after rb_protect") { begin; raise "a"; rescue; R.err_after { raise "b" }; end }
t("rb_errinfo after rb_protect of no error") { begin; raise "a"; rescue; [R.err_after { 1 }, $!.message]; end }
t("$! after rb_protect in a rescue") { begin; raise "a"; rescue; R.err_after { raise "b" }; $!.message; end }
t("the cause of an error in a rescue") { begin; raise "a"; rescue; R.ens { 1 }; end }
t("the cause of an error in the clean-up of an error") { R.ens { raise "first" } }
t("the cause of an error in the clean-up of a break") { [1].each { R.ens { break 5 } } }
t("the cause of an error in the clean-up of a throw") { catch(:x) { R.ens { throw :x } } }
t("rb_yield_splat of no Array") { R.splat(1) { |x| x } }
t("rb_yield_splat") { R.splat([1, 2]) { |*x| x } }
t("an address registered twice, taken back once") { R.twice }
