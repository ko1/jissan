# Assignments to special globals: conversions and read-only ones.
def t
  yield
rescue Exception => e
  puts "#{e.class}: #{e.message}"
end
t { $. = 1.5; p $. }
t { $. = "x" }
$. = 7.9
p $.
o = Object.new
def o.to_int = 5
$. = o
p $.
t { $* = 1 }
t { $-a = 1 }
t { $-l = 1 }
t { $-p = 1 }
t { $< = 1 }
t { $-W = 1 }
t { $-i = 1 }
t { $-i = "x"; p $-i }
$-i = nil
t { $-K = 1 }
t { $KCODE = 1 }
t { $-d = 1; p $DEBUG }
$DEBUG = false
t { $-v = 1; p $VERBOSE }
$VERBOSE = false
t { $stdin = 1; p $stdin }
