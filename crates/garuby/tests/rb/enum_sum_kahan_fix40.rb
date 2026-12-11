p [0.1, 0.2, 0.3].sum, ([0.1] * 10).sum, [3, 0.1, 0.2].sum, [1, 2r, 0.5].sum
p (1..3).sum { |x| x * 0.1 }, [0.1, 0.2, 0.3].sum(0.0), [0.1, 0.2, 0.3].sum(1)
p [1e100, 1.0, -1e100].sum, [Float::INFINITY, 1.0].sum, [Float::INFINITY, -Float::INFINITY].sum
p [Float::NAN, 1.0].sum.nan?, [1.0, Float::NAN].sum.nan?, [Float::INFINITY, Float::INFINITY].sum
p [1, 2, 3].sum, [1, 2, 3].sum(10), [[1], [2]].sum([]), %w[a b].sum(""), [1, 2r].sum, [0.1, 1r].sum
p [1.5, "a"].sum rescue p $!.class
p [0.1, 0.2, 0.3].each.sum, { a: 0.1, b: 0.2 }.sum { |k, v| v }, [].sum, [].sum(0.0), (1..4).sum, (1..4).sum(0.5)
