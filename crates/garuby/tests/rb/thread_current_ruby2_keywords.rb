p [*'a'..'c']
x = [*'A'..'C', *'0'..'2']
p x
Thread.current[:a] ||= 5
Thread.current["b"] = 7
p Thread.current[:a], Thread.current[:b], Thread.current[:zz]
p Thread.current.equal?(Thread.current)
class C; ruby2_keywords def m(*a) = a; end
p C.new.m(1, k: 2)
