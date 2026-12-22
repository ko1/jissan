# A conversion that allocates (a GC point), then the operand is named in the message.
def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
def junk = Array.new(3) { |i| "junk#{i}" }

class NilAry; def to_ary; junk; nil; end; end
t { p [1].to_h { NilAry.new } }
t { p({a: 1}.to_h { NilAry.new }) }
t { p [NilAry.new].to_h }

class BadInt; def to_int; junk; "x"; end; def <=>(o) = 0; end
t { p "abcdef"[BadInt.new..BadInt.new] }

class BadStr; def to_str; junk; 1; end; end
t { p String.try_convert(BadStr.new) }

# format: the value of `n$` is kept while the width's `to_int` runs.
class Wide; def to_int; junk; 8; end; end
t { p format("%1$*2$s|", "ab" + "cd", Wide.new) }
t { p format("%1$-*2$s|", "ab" + "cd", Wide.new) }
t { p format("%1$.*2$f", 1.0e100 + 1.5, Wide.new) }

# const_set of a constant set before: the value is returned after the warning (an allocation).
module Warning; def self.warn(m, **) = junk; end
GcRootX = 1
t { p Object.const_set(:GcRootX, "ab" + "cd") }
