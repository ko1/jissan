# Constants of a module included in / prepended to Object (CRuby: found from a module's body,
# `A::K`, const_get, const_defined?, const_source_location, and from hot code too)
def t(n); r = begin; yield; rescue Exception => e; "#{e.class}: #{e.message}"; end; puts "#{n}: #{r.inspect}"; end
module M; K = 1; end
module P; Q = 2; K2 = :p; end
module Mod; def self.k = K; def self.q = Q; def self.k2 = K2; end
class A; end
module Mod2; end
KK = :obj
K2 = :own
def hot = Mod.k2
def hotk = Mod.k
t(:pre) { Mod.k }
t(:pre2) { A::K }
t(:hot0) { 300.times.map { hot }.uniq }
Object.include(M)
Object.prepend(P)
t(:k) { Mod.k }
t(:q) { Mod.q }
t(:k2) { Mod.k2 }
t(:hot1) { 300.times.map { hot }.uniq }
t(:hotk) { 300.times.map { hotk }.uniq }
t(:ak) { A::K }
t(:aq) { A::Q }
t(:ak2) { A::K2 }
t(:cg) { Mod.const_get(:K) }
t(:cgq) { Mod.const_get(:Q) }
t(:cd) { Mod.const_defined?(:K) }
t(:cd2) { Mod.const_defined?(:Q) }
t(:cdA) { A.const_defined?(:K) }
t(:cgA) { A.const_get(:K) }
t(:cgA2) { A.const_get(:K, false) }
t(:cgM) { Mod.const_get(:K, false) }
t(:mod2) { Mod2.const_get(:K) }
t(:objK) { Object::K }
t(:aob) { A::Object }
t(:aobj) { A::KK }
t(:mstr) { Mod.const_get(:String) }
t(:src) { Mod.const_source_location(:K)&.last }
t(:mod_str) { Mod::String }
t(:modK) { Mod::K }
t(:cnst) { Mod.constants.include?(:K) }
t(:evalK) { Mod.module_eval("K") }
t(:ofm) { A.new.instance_eval { K } }
t(:dm) { defined?(Mod::K) }
t(:dA) { defined?(A::K) }
# a module mixed into Object later changes what hot code finds
module R; K3 = :r; end
module Mod; def self.k3 = K3; end
def hot3 = Mod.k3
t(:hot3a) { 300.times.map { hot3 rescue :none }.uniq }
Object.include(R)
t(:hot3b) { 300.times.map { hot3 rescue :none }.uniq }
