# if / unless on a && b, a || b and (x) branch on the parts (Compiler::cond).
def t(a, b, c)
  r = []
  r << (if a && b then 1 else 2 end)
  r << (if a || b then 3 else 4 end)
  r << (unless a && b then 5 else 6 end)
  r << (unless a || b then 7 else 8 end)
  r << (if (a && b) || c then 9 else 10 end)
  r << (if a && (b || c) then 11 else 12 end)
  r << (if (a) then 13 end)
  r << (if ((a || b)) && !c then 14 else 15 end)
  r << (if a and b or c then 16 else 17 end)
  r << (if (x = a) && (y = b) then [x, y] else [x, y] end)
  r << ((z = c) || (w = a) ? [z, w] : [z, w])
  r
end
vals = [nil, false, true, 0, "s"]
vals.each { |a| vals.each { |b| vals.each { |c| p [a, b, c, t(a, b, c)] } } }
calls = []
f = ->(v) { calls << v; v }
calls << :a if f.(1) && f.(nil) && f.(2)
calls << :b if f.(nil) || f.(false) || f.(3)
calls << :c unless f.(4) && f.(5)
p calls
x = if (s = [1, 2].dup) && s.size > 1 then s.sum end
p x, s
i = 0
i += 1 while i < 5 && i != 3
p i
y = (1 if false && raise("no"))
p y
p (true && 1), (nil || 2)
