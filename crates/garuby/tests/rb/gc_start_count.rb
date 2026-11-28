keep = [+"alive", { k: [1, 2, 3] }, Object.new]
c0 = GC.count
p c0.class
p GC.start
p GC.start(full_mark: true, immediate_sweep: true)
junk = [1, 2].map { |x| "s#{x}" }
p GC.count > c0
p keep[0], keep[1], junk
3.times { GC.start; "x" * 10 }
p GC.count >= c0 + 3
p GC.class, GC.name
