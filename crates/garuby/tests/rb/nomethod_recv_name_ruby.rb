# NoMethodError names the receiver's class by its #name, else #inspect, in Ruby (CRuby's
# name_err_mesg_to_str): errors in them are dropped, a non-String gives #<Class:0x...>.
def msg
  yield
rescue NameError => e
  e.message.gsub(/0x\h+/, "XX")
end
class Named; def self.name = (GC.start; Array.new(100) { "x" }; "Gee"); end
p msg { Named.new.zzz }
p msg { Named.zzz }
p msg { Named.new.instance_eval { yyy } }
class NilName; def self.name = nil; end
p msg { NilName.new.zzz }
class NilNameInspect; def self.name = nil; def self.inspect = "Insp"; end
p msg { NilNameInspect.new.zzz }
class RaiseName; def self.name = raise("no"); def self.inspect = "Insp2"; end
p msg { RaiseName.new.zzz }
class BothRaise; def self.name = raise("no"); def self.inspect = raise("no"); end
p msg { BothRaise.new.zzz }
class SymName; def self.name = :sym; end
p msg { SymName.new.zzz }
class InspectOnly; def self.inspect = "never"; end
p msg { InspectOnly.new.zzz }
class SelfMissing; def self.name = zzz_missing; end
p msg { SelfMissing.new.zzz }
module ModName; def self.name = "Mod!"; end
p msg { ModName.zzz }
anon = Class.new { def self.name = "Anon!" }
p msg { anon.new.zzz }
anon2 = Class.new { def self.inspect = "AnonInsp" }
p msg { anon2.new.zzz }
class Integer; def self.name = "Int!"; end
p msg { 1.zzz }
class Priv; def self.name = "P"; private def pm = 1; end
p msg { Priv.new.pm }
class SuperName < Named; def foo = super; end
p msg { SuperName.new.foo }
o = Named.new
def o.sing = 1
p msg { o.zzz }
p msg { nil.zzz }
p msg { zzz }
class MM; def self.name = "MMname"; def method_missing(m, *a) = super; end
p msg { MM.new.zzz }
