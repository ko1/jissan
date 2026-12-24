# What a review of the refinements found (2026-12-24).
class C; end
module I; def im(x) = [(x.z rescue :none), (x.w rescue :none)]; end
module RZ; refine(Integer) { def z = :rz } end
module R; using RZ; refine(Integer) { def w = :rw }; refine(C) { import_methods I; def direct(x) = x.z } end
module U; using R; def self.r(c) = [c.im(1), c.direct(1)]; end
p U.r(C.new)
class Cb; end
module Ib; def im(x) = (x.z rescue :none); end
module RZb; refine(Integer) { def z = :rz } end
using RZb
module Rb; refine(Cb) { import_methods Ib } end
using Rb
p Cb.new.im(1)
class Cc; end; class C2; end
module RZc; refine(Integer) { def z = :rz } end
module Ic; using RZc; def im(x) = (x.z rescue :none); K = 5; def k = K; def later(x) = (x.w rescue :none); end
module Rc; refine(Cc) { import_methods Ic } end
module Rc; refine(Integer) { def w = :rw } end
using Rc
p Cc.new.im(1), Cc.new.k, Cc.new.later(1)
