p "héllo wörld".index("o"), "héllo".index("l", 3), "héllo".rindex("l"), "hello".index(/l+/), "hello".index(/l/, -2), "hello".index(""), "hello".index("", 9), "hello".rindex("")
s = "hello world"
s[0] = "J"; s[-5..] = "there"; s[/t/] = "T"; s["Th"] = "thaa"
p s
s = "hello"; p s.slice!(1..2), s, s.slice!(9), s.slice!("l"), s
p "abc".partition("b"), "abc".partition(/x/), "abcb".rpartition("b"), "abc".delete_prefix("a"), "abc".delete_suffix("c")
p "a".casecmp("A"), "a".casecmp?("A"), "a".casecmp(1), "é".ord, "héé".codepoints
p 10.coerce(2), 10.coerce(2.5), 1.5.coerce(2), 255.digits, 255.digits(16), 255.bit_length, 12.gcd(18), 4.lcm(6), 7.ceildiv(2), 7.divmod(-2), -7.remainder(3), 7.pow(2, 5), 5.finite?, 5.integer?, 5.size
p 5.allbits?(5), 5.anybits?(2), 5.nobits?(2), 15.floor(-1), 15.ceil(-1), 15.round(-1), 25.round(-1, half: :even), 15.truncate(-1), 5.numerator, 5.denominator, 5.floor, 5.round(1)
p 1.5.quo(2), 7.5.divmod(2), -7.5.modulo(2), 1.5.fdiv(2), 3.fdiv(2)
a = [1, 2, 3, 4]
p a.combination(2).to_a, a.permutation(2).first(3), a.combination(0).to_a, a.permutation.size
p [1, [2, [3]]].flatten!, [1].flatten!, a.bsearch { |x| x >= 3 }, [[1, 2], [3, 4]].assoc(3), [[1, 2], [3, 4]].rassoc(2)
b = [1, 2, 3, 4]; p b.delete_if(&:even?), b.keep_if { |x| x > 1 }, [1, 2, 3].select! { |x| x > 5 }, [1, 2].reject! { false }, [3, 1, 2].sort_by! { |x| x }
p [1, 2, 4, 9, 10, 11].chunk_while { |x, y| y == x + 1 }.to_a, [1, 2, 4].slice_when { |x, y| y > x + 1 }.to_a
p [1, 2].intersect?([2]), [1, 2, 3].intersection([2, 3], [3]), [1].union([2], [1, 3]), [1, 2, 3].difference([2], [3])
h = { a: 1, b: 2, c: 3 }
p h.select! { |k, v| v > 1 }, h.reject! { |k, v| false }, h.transform_values!(&:to_s), h.transform_keys!(&:to_s), h.slice("b"), h.except("b"), h.assoc("b"), h.rassoc("3")
p :abc.length, :abc.succ, :abc.start_with?("a"), :abc.end_with?("c"), :abc.upcase, :abc.capitalize, :abc[1], nil.to_h, 3.itself
printf("%d-%s\n", 1, "x")
putc "A"; putc 66; puts
p catch(:x) { throw :x, 5; 1 }, catch { |t| throw t }, (throw :nope rescue [$!.class, $!.message])
p Hash(nil), Hash([])
