def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { p nil.to_i }
t { p String("a") }
t { p String(1) }
t { p String(nil) }
t { p String(:a) }
t { p String([1, "a"]) }
class TS; def to_str; "ts"; end; def to_s; "s"; end; end
t { p String(TS.new) }
class TS2; def to_str; nil; end; def to_s; "s2"; end; end
t { p String(TS2.new) }
class TS3; def to_str; 1; end; end
t { p String(TS3.new) }
class TS4; def to_s; 1; end; end
t { p String(TS4.new) }
class TS5; def to_s; nil; end; end
t { p String(TS5.new) }
class TS6 < BasicObject; end
t { p String(TS6.new) }
class TS7 < BasicObject; def to_s; "b"; end; end
t { p String(TS7.new) }
class TS8; undef to_s; end
t { p String(TS8.new) }
class TS9; def to_str; raise "x"; end; end
t { p String(TS9.new) }
s = "abc"
t { p String(s).equal?(s) }
class SS < String; end
t { p String(SS.new("q")).class }
t { p String() }
t { p String(1, 2) }
t { p String(1.5) }
t { p String(Object) }
t { p String(1..2) }
t { p send(:String, 7) }
t { p 3.respond_to?(:String) }
