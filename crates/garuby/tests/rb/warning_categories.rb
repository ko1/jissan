# Warning[] / Warning[]= / Warning.categories, and the argument checks of Warning.warn.
def t; yield; rescue Exception => e; p e; end
p Warning.categories
%i[deprecated experimental performance strict_unused_block].each { |c| p [c, Warning[c]] }
t { Warning[:foo] }
t { Warning["x"] }
t { Warning[nil] }
t { Warning[1] }
t { Warning[:foo] = 1 }
t { Warning[1] = true }
t { p(Warning[:deprecated] = 1) }
p Warning[:deprecated]
t { p(Warning[:performance] = :x) }
p Warning[:performance]
Warning[:performance] = false
p Warning[:performance]
Warning[:deprecated] = nil
p Warning[:deprecated]
t { Warning.warn(1) }
t { Warning.warn(nil) }
t { Warning.warn("a\n", category: :foo) }
t { Warning.warn("a\n", category: "x") }
t { p Warning.warn("a\n", category: :deprecated) }
t { p Warning.warn("", category: nil) }
t { Warning[] }
p Warning.singleton_class.include?(Warning)
p Warning.respond_to?(:[])
