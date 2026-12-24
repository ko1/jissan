$LOAD_PATH.unshift ARGV[0]; require "int"; I = IntT
def t(l) = ($stdout.write("#{l}: #{(begin; yield; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).inspect}\n"); $stdout.flush)
class Stop < StandardError; end
def kill = Process.kill(:USR1, $$)
got = []
trap(:USR1) { got << 1; GC.start; Array.new(100) { "x" * 9 } }
t("a handler in a callback") { [I.plain { kill; got << 2; :r }, got.dup] }
t("a handler in many callbacks") { got.clear; [I.many(300) { |i| kill if i % 7 == 0; i }, got.size] }
t("a handler while C loops") { next true if ENV["GARUBY_GC_STRESS"]; got.clear; `(sleep 0.1; kill -USR1 #{$$}) > /dev/null 2>&1 &`; I.spin(got) }
trap(:USR1) { raise Stop, "from the handler" }
t("a handler that raises") { I.plain { kill; 1 } }
t("a handler that raises, rb_ensure") { n = I.cleanups; [(I.ens { kill; 1 } rescue $!.message), I.cleanups - n] }
t("a handler that raises, rb_protect") { I.prot { kill; 1 } }
t("a handler that raises, rb_rescue") { I.resc { kill; 1 } }
t("a handler that raises, many times") { 500.times.map { (I.plain { kill } rescue $!.message) }.uniq }
trap(:USR1) { throw :out, 5 }
t("a handler that throws") { catch(:out) { I.ens { kill; 1 } } }
trap(:USR1) { I.plain { got << 3 } }
t("a handler that calls C") { got.clear; [I.plain { kill; 4 }[0], got] }
trap(:USR1) { exit 3 } if false
trap(:USR1, "DEFAULT")
