module M; def hi = :hi; end
include M
p hi
p self.class.include?(M)
p Object.include?(M)
p 3.hi
p Float::INFINITY.next_float, 1.0.next_float, 1.0.prev_float, 0.0.next_float, 0.0.prev_float, (-1.0).next_float
p Float::NAN.next_float.nan?, Float::MAX.next_float, Float::INFINITY.prev_float
h = Hash.new { |hh, k| hh[k] = k * 2 }
p h.default_proc.class, h.default_proc.arity
h.default_proc = nil
p h[1], h.default_proc
h.default_proc = ->(hh, k) { k + 1 }
p h[5]
begin; h.default_proc = 1; rescue TypeError => e; p e.message; end
begin; h.default_proc = ->(a) { }; rescue TypeError => e; p e.message; end
h.default = 3
p h.default_proc, h[9]
s = +"abc"
p s.setbyte(0, 65), s
s.setbyte(-1, 0x7a)
p s
begin; s.setbyte(3, 1); rescue IndexError => e; p e.message; end
p [0x3042, 0x41, 0x1F600].pack("U*")
p "あA😀".unpack("U*")
p "abc".unpack("U*")
