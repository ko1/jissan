def t
  r = yield
  p r
rescue Exception => e
  p [e.class, e.message]
end
t { [1,2,3,4].slice_before { |x| x.even? }.to_a }
t { [1,2,3,4].slice_before(3).to_a }
t { [1,2,3,4].slice_before(Integer).to_a }
t { [1,2,3,4].slice_before }
t { [1,2,3,4].slice_before(1, 2) }
t { [1,2,3,4].slice_before(1) { } }
t { [1,2,3,4].slice_after { |x| x.even? }.to_a }
t { [1,2,3,4].slice_after(3).to_a }
t { [1,2,3,4].slice_after }
t { [1,2,3,4].slice_after(1, 2) }
t { [1,2,3,4].slice_after(1) { } }
t { [].slice_before { true }.to_a }
t { [].slice_after { true }.to_a }
t { (1..6).slice_before { |x| x % 3 == 0 }.to_a }
t { (1..6).each_slice(2).slice_after { |a| a[0] == 3 }.to_a }
t { {a: 1, b: 2, c: 3}.slice_before { |k, v| v == 2 }.to_a }
t { [1,2,3].each_with_index.slice_before { |x, i| i == 1 }.to_a }
t { [1,2,3].slice_before { true }.size }
t { [1,2,3].slice_before { true }.inspect[0, 30] }
t { [1,2,3].slice_after(2).inspect[0, 30] }
t { (1..Float::INFINITY).lazy.slice_before { |x| x % 3 == 0 }.first(2) }
t { (1..Float::INFINITY).lazy.slice_after { |x| x % 3 == 0 }.first(2) }
t { [1,2,3].slice_before { true }.next }
t { e = [1,2,3,4].slice_after(2); [e.next, e.next, (e.next rescue 9)] }
