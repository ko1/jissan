p "foo".intern, "foo bar".intern, "".intern
p "foo".intern.equal?(:foo)
p %w[a b].map(&:intern)
