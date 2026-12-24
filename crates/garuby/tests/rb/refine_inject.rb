class C; def x(o)=:x; def +(o)=:plus; end
module R; refine(C) { def x(o) = :rx; def +(o) = :rplus; def nw(o) = :nw; def -(o) = :m }; end
using R
c = C.new
p [c,c].inject(:x), [c,c].inject(:+), ([c,c].inject(:nw) rescue 0), ([c,c].inject(:-) rescue 0), ([c,c].inject("nw") rescue 0), ([c,c].inject(c, :nw) rescue 0), ([c,c].each_entry.inject(:nw) rescue 0), [c,c].reduce(:+), ([c,c].reduce(:nw) rescue 0)
