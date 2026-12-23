def show
  p yield
rescue StandardError => e
  p [e.class, e.message]
end

n = 2**62
a = [1, 2, 3]
show { a[n] }
show { a[-n] }
show { a[1, 2**63 - 1] }
show { a.slice(n, 1) }
show { a[n * 2] }
show { a.at(n) }
show { a.fetch(n, :missing) }
show { a.fetch(n) { |i| i } }
show { a.values_at(n, 0, -n) }
show { a.rotate(n) }
show { [1].sample(n) }
show { [1].sample(-n) }
show { [1].sample(nil) }
show { "abc"[1, n] }
show { "abc"[n] }

class LargeArrayIndex
  def to_int
    @scratch = ["root", "me"]
    2**62
  end
end

i = LargeArrayIndex.new
show { a[i] }
show { a.fetch(i) { |x| x.equal?(i) } }
show { a.first(i) }
show { a.last(i) }
show { a.first(-1) }
show { [].last(-1) }
show { a.first(0, 1) }
show { (1..2).last(1, 2) }

show { a = [1]; a[-5] = 0 }
show { a = []; a[-5] = 0 }
show { a = [1]; a[-5, 1] = 0 }
show { a = []; a[-5, 1] = 0 }
show { [1].insert(-5, 0) }
show { [1].insert(5) }
show { [1].insert }
