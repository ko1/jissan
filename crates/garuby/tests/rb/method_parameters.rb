class C
  def a; end
  def b(x, y = 1, *r, z, k:, o: 2, **kw, &blk); end
  def c(*, **, &); end
  def d(...); end
  def e(x, (y, z)); end
  def f(k: 1); end
end
%i[a b c d e f].each do |m|
  p C.instance_method(m).parameters
  p C.new.method(m).parameters
end
p [].method(:push).parameters
p [].method(:size).parameters
