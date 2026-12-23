# A value read before a GC point (a conversion, a warning) and used after it.
def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
def junk = Array.new(3) { |i| "junk#{i}" }

# Random.rand: the argument is named in the message after its `to_int`.
class ZeroInt; def to_int; junk; 0; end; def to_s = "zero-int" + "!"; end
t { p Random.rand(ZeroInt.new) }
t { p Random.new(1).rand(ZeroInt.new) }

# const_get of a deprecated constant: the value is returned after the warning (an allocation).
Warning[:deprecated] = true
module Warning; def self.warn(m, **) = junk; end
class GcRootDep; OLD = "ab" + "cd"; deprecate_constant :OLD; end
t { p GcRootDep.const_get(:OLD) }
t { p Object.const_get("GcRootDep::OLD") }
