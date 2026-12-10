p true & false, true & 1, true & nil, true | false, true | nil, true ^ true, true ^ nil, true ^ 1
p false & true, false & 1, false | true, false | nil, false | 3, false ^ true, false ^ nil
p nil & true, nil & 1, nil | true, nil | nil, nil | 1, nil ^ nil, nil ^ 2
x = 0
p false & (x += 1), x
p true | (x += 1), x
p true.method(:&).arity, nil.method(:|).owner, false.method(:^).owner
def t
  yield
rescue => e
  puts "#{e.class}: #{e.message}"
end
t { 1 & 1.5 }
t { 1 | 2.5 }
t { 1 ^ -0.25 }
t { 1 & 1e300 }
t { 1 & 1e-300 }
t { 1 & nil }
t { 1 | true }
t { 1 ^ :a }
t { 1 & "a" }
t { 1 & [] }
t { 1 & 2r }
