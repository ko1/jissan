# Array#fill uniq! slice! []=(start, len, v) []=(range, v) rotate! pack("C*")
def t
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

# fill
a = [1, 2, 3]
p a.fill(0xff).equal?(a), a
p [].fill(1)
t { [1, 2, 3].fill(0, 1) }
t { [1, 2, 3].fill(0, -1) }
t { [1, 2, 3].fill(0, -5) }
t { [1, 2, 3].fill(0, 5) }
t { [1, 2, 3].fill(0, 1, 1) }
t { [1, 2, 3].fill(0, 2, 4) }
t { [1, 2, 3].fill(0, 5, 2) }
t { [1, 2, 3].fill(0, 1, 0) }
t { [1, 2, 3].fill(0, 1, -1) }
t { [1, 2, 3].fill(0, nil, 2) }
t { [1, 2, 3].fill(0, 1, nil) }
t { [1, 2, 3, 4].fill(0, 1..2) }
t { [1, 2, 3, 4].fill(0, 1...-1) }
t { [1, 2, 3, 4].fill(0, 2..6) }
t { [1, 2, 3, 4].fill(0, 2..) }
t { [1, 2, 3, 4].fill(0, -6..1) }
t { [1, 2, 3].fill }
t { [1, 2, 3].fill(1, 2, 3, 4) }
t { [1, 2, 3].fill(0, "a") }
s = "x"
b = [1, 2].fill(s)
p b[0].equal?(s), b[1].equal?(s)
ram = [0] * 0x800
ram.fill(0xff)
p ram.size, ram.uniq

# uniq!
t { [1, 2, 3].uniq! }
t { [].uniq! }
t { [1, 2, 1, 3, 2].uniq! }
t { ["a", "b", "a", [1], [1]].uniq! }
t { [1, 2, 3, 4, 5].uniq! { |x| x % 2 } }
t { [1, 2, 3].uniq! { |x| x } }
t { [[1, 2], [1, 3], [2, 2]].uniq! { |x, _| x } }
e1, e2 = [1], [1]
c = [e1, e2, e1, e2]
p c.uniq! { |x| x.object_id }, c[0].equal?(e1), c[1].equal?(e2)
d = [1, 2, 3, 2, 1]
p d.uniq!.equal?(d), d
t { r = []; [1, 2, 1].uniq! { |x| r << x; x }; r }
t { [1, 2, 3].uniq! { |x| raise "in block" if x == 2; x } }
t { [3, 1, 3].uniq! { |x| break x * 10 } }

# slice!
t { a = [1, 2, 3, 4, 5]; [a.slice!(1, 2), a] }
t { a = [1, 2, 3]; [a.slice!(0, 3), a] }
t { a = [1, 2, 3]; [a.slice!(0, 30), a] }
t { a = [1, 2, 3]; [a.slice!(5, 2), a] }
t { a = [1, 2, 3]; [a.slice!(3, 2), a] }
t { a = [1, 2, 3]; [a.slice!(-2, 5), a] }
t { a = [1, 2, 3]; [a.slice!(-3, 1), a] }
t { a = [1, 2, 3]; [a.slice!(-4, 1), a] }
t { a = [1, 2, 3]; [a.slice!(1, -1), a] }
t { a = [1, 2, 3]; [a.slice!(1, 0), a] }
t { a = []; [a.slice!(0, 1), a] }
t { a = [1, 2, 3]; [a.slice!(1), a] }
t { a = [1, 2, 3]; [a.slice!(-1), a] }
t { a = [1, 2, 3]; [a.slice!(-4), a] }
t { a = [1, 2, 3]; [a.slice!(5), a] }
t { a = [1, 2, 3, 4]; [a.slice!(1..2), a] }
t { a = [1, 2, 3, 4]; [a.slice!(1...-1), a] }
t { a = [1, 2, 3, 4]; [a.slice!(5..6), a] }
t { a = [1, 2, 3, 4]; [a.slice!(4..6), a] }
t { a = [1, 2, 3, 4]; [a.slice!(-6..1), a] }
t { a = [1, 2, 3, 4]; [a.slice!(2..), a] }
t { a = [1, 2, 3, 4]; [a.slice!(..1), a] }
t { a = [1, 2, 3, 4]; [a.slice!(3..1), a] }
t { [1, 2, 3].slice! }
t { [1, 2, 3].slice!(1, 2, 3) }
t { [1, 2, 3].slice!("a") }
buf = (0...40).to_a
hdr = buf.slice!(0, 16)
banks = (0...2).map { buf.slice!(0, 10) }
p hdr, banks, buf

# []=
t { a = [1, 2, 3, 4]; a[1, 2] = [9]; a }
t { a = [1, 2, 3, 4]; [(a[1, 2] = 9), a] }
t { a = [1, 2, 3, 4]; a[1, 0] = [7, 8]; a }
t { a = [1, 2, 3, 4]; a[4, 0] = [7, 8]; a }
t { a = [1, 2, 3, 4]; a[6, 1] = [7]; a }
t { a = [1, 2, 3, 4]; a[-1, 5] = []; a }
t { a = [1, 2, 3, 4]; a[-4, 2] = [0]; a }
t { a = [1, 2, 3, 4]; a[-5, 1] = 0; a }
t { a = [1, 2, 3, 4]; a[1, -1] = 0; a }
t { a = [1, 2, 3, 4]; a[1, 2] = nil; a }
t { a = [1, 2, 3, 4]; a[0, 2] = a; a }
t { a = [1, 2, 3, 4]; a[1..2] = [5, 6, 7]; a }
t { a = [1, 2, 3, 4]; a[1...1] = 5; a }
t { a = [1, 2, 3, 4]; a[6..7] = 5; a }
t { a = [1, 2, 3, 4]; a[-6..1] = 5; a }
t { a = [1, 2, 3, 4]; a[-6...] = 5; a }
t { a = [1, 2, 3, 4]; a[2..] = 5; a }
t { a = [1, 2, 3, 4]; a[..1] = []; a }
t { a = [1, 2, 3, 4]; a[3..1] = [9]; a }
t { a = [1, 2, 3, 4]; a[-1..-1] = [8, 9]; a }
t { a = [1, 2, 3]; a.[]=(1) }
t { a = [1, 2, 3]; a.[]=(1, 2, 3, 4) }
t { a = [1, 2, 3]; a["a", 1] = 2 }
px = [0] * 16
px[3, 8] = [1] * 8
p px
src = (0...8).map { |i| "s#{i}" }
dst = [nil] * 12
dst[2, 8] = src
p dst, dst[2].equal?(src[0])

# rotate!
t { a = [1, 2, 3]; [a.rotate!.equal?(a), a] }
t { a = [1, 2, 3]; a.rotate!(2) }
t { a = [1, 2, 3]; a.rotate!(-4) }
t { a = [1, 2, 3]; a.rotate!(0) }
t { a = [1, 2, 3]; a.rotate!(3000) }
t { [].rotate!(3) }
t { [1].rotate!(-1) }
t { [1, 2].rotate!(1, 2) }
t { [1, 2].rotate!("a") }
bg = (0...16).to_a
bg.rotate!(8)
p bg

# pack("C*")
s = [1, 2, 255, 256, -1, -256, 65].pack("C*")
p s.bytesize
p [].pack("C*").bytesize
p [72, 105].pack("C*")
p [72, 105 + 256, 33 - 256].pack("C*")
t { [1, nil].pack("C*") }
t { ["a"].pack("C*") }
t { [1].pack(1) }
t { [1].pack }
