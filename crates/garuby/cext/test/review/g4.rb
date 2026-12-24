$stdout.sync = true; $LOAD_PATH.unshift(ARGV[0]); require "g4"
def t(l)
  r = yield
  puts "#{l}: #{r.inspect.gsub(/0x\h+/, "0x")[0, 200]}"
rescue Exception => e
  puts "#{l}: raised #{e.class}: #{e.message.gsub(/0x\h+/, "0x")[0, 200]}"
end
if w = ENV["W"]
  t(w) { r = G4.send(w); r.is_a?(String) ? r.bytesize : r }; puts "end"; exit
end
t(:fill) { G4.fill }
t(:fill2) { G4.fill2(+"head") }
class Px < BasicObject; def initialize(o) = @o = o; def method_missing(m, ...) = @o.__send__(m, ...); def respond_to_missing?(*) = false; end
class Bo < BasicObject; end
t(:chk_bo) { G4.chk(Bo.new) }
t(:cf_bo) { G4.cf(Bo.new) }
t(:chk_px) { G4.chk(Px.new([1])) }
t(:sing_bo) { G4.sing(Bo.new) }
t(:ivc_bo) { G4.ivc(Bo.new) }
class Par; def self.inherited(k) = (super; $nm = k.name); end
t(:inherited) { G4.defc(Par); [$nm, G4::Made.name] }
class LA; def initialize = @z = 1; end
t(:loop_alloc) { r = []; 200.times { |i| r << G4.isd(LA.new); G4.dalloc(LA) if i == 150 }; [r.index(true), r.count(true)] }
def lp(n) = (r = []; i = 0; while i < n; o = LB.new; r << G4.isd(o); G4.dalloc(LB) if i == 150; i += 1; end; [r.index(true), r.count(true)])
class LB; def initialize = @z = 1; end
t(:loop_alloc2) { lp(200) }
t(:cstr) { G4.cstr(+"abcde") }
t(:errno) { G4.errno }
t(:sysex) { begin; G4.sysex; rescue SystemExit => e; [e.status, e.message]; end }
t(:const) { G4.const }
t(:sprintf) { G4.sprintf }
t(:hidden) { [G4.hidden(Object.new), G4.hidden(+"a"), G4.hidden(Class.new)] }
t(:frozen_iv) { G4.frozeniv(Object.new.freeze) }
t(:frozen_iv_str) { G4.frozeniv("a".freeze) }
t(:frozen_iv_sym) { G4.frozeniv(:a) }
t(:frozen_iv_int) { G4.frozeniv(1) }
t(:frozen_iv_cls) { G4.frozeniv(Class.new.freeze) }
t(:frozen_def) { G4.deff(Class.new.freeze) }
puts "done"
