# $0 = obj converts with to_str.
class A; def to_str; 1; end; end
class B; def to_str; "bb"; end; end
class C; end
def t; yield; rescue Exception => e; p e; end
t { $0 = A.new }
t { $0 = C.new }
t { $0 = nil }
t { $PROGRAM_NAME = B.new; p $0, $PROGRAM_NAME }
t { $0 = "x"; p $0 }
t { $0 = :a }
t { $0 = 1 }
