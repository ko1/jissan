# The one Ractor garuby has: identity, sharing rules, Ractor-local storage.
def t(label)
  r = yield
  puts "#{label}: #{r.inspect}"
rescue Exception => e
  puts "#{label}: #{e.class}: #{e.message.sub(/0x\h+/, "XX")[0, 70]}"
end
t("current") { [Ractor.current.class, Ractor.current.equal?(Ractor.main), Ractor.main?, Ractor.count] }
t("inspect") { Ractor.current.inspect }
t("name") { Ractor.current.name }
t("shareable? basic") { [nil, true, 1, 1.5, :a, 2**70, Object, Kernel, "a".freeze, "a", [], [].freeze].map { |x| Ractor.shareable?(x) } }
t("shareable? nested") { [Ractor.shareable?([["a"].freeze].freeze), Ractor.shareable?([["a".freeze].freeze].freeze), Ractor.shareable?({a: "x".freeze}.freeze)] }
t("shareable? range") { [Ractor.shareable?(1..2), Ractor.shareable?("a".freeze.."b".freeze)] }
S = Struct.new(:a)
class Foo; def initialize; @a = [1, "s"]; @h = {k: "v"}; end; end
t("make_shareable array") { a = [1, "x", [2, "y"], {k: "v"}]; r = Ractor.make_shareable(a); [r.equal?(a), a.frozen?, a[1].frozen?, a[2].frozen?, a[2][1].frozen?, a[3].frozen?, a[3][:k].frozen?, Ractor.shareable?(a)] }
t("make_shareable object") { o = Foo.new; Ractor.make_shareable(o); [o.frozen?, o.instance_variable_get(:@a).frozen?, o.instance_variable_get(:@a)[1].frozen?, o.instance_variable_get(:@h)[:k].frozen?] }
t("make_shareable struct") { s = S.new("q"); Ractor.make_shareable(s); [s.frozen?, s.a.frozen?] }
t("make_shareable cycle") { a = []; a << a; Ractor.make_shareable(a); [a.frozen?, Ractor.shareable?(a)] }
t("make_shareable hash default") { h = Hash.new("d"); Ractor.make_shareable(h); [h.frozen?, h.default.frozen?] }
t("not shareable") { o = Foo.new.freeze; Ractor.shareable?(o) }
t("storage") { Ractor.current[:a] = 1; Ractor[:b] = 2; [Ractor[:a], Ractor.current[:b], Ractor["a"]] }
t("store_if_absent") { [Ractor.store_if_absent(:z) { 5 }, Ractor.store_if_absent(:z) { 6 }] }
t("new no block") { Ractor.new }
t("errors") { [Ractor::Error.superclass, Ractor::IsolationError.superclass, Ractor::RemoteError.superclass, Ractor::ClosedError.superclass] }
