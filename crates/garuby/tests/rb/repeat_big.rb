def t
  yield
rescue => e
  [e.class, e.message]
end
p t { [0, 0, 0, 0] * (2**61) }
p(([] * (2**61)).size)
p [1, 2] * 3
p t { [1] * -1 }
p(("" * (2**61)).size)
p "ab" * 2
