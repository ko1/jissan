p "a\nb\nc\n".lines, "a\nb\nc\n".lines(chomp: true), "a\nb\nc".lines(chomp: true), "a\r\nb\r\n".lines(chomp: true)
p "a-b-c".lines("-"), "a-b-c".lines("-", chomp: true), "".lines, "abc".lines(nil), "a\n\nb".lines
r = []; "x\ny\n".each_line(chomp: true) { |l| r << l }; p r
p "x\ny".each_line { }.class, "x\ny".each_line.to_a
p(("ab".lines("a", 1) rescue [$!.class, $!.message]))
p "héllo".chars, "".chars, "ab".each_char.to_a, "ab".each_char.size
r = []; p "añb".each_char { |c| r << c }; p r
p "a\xffb".chars.map(&:bytes)
s = +"abc"; t = s.replace("xyz"); p s, t.equal?(s)
p "abc".b, "abc".b.equal?("abc")
p (begin; "abc".replace(1); rescue TypeError => e; e.message; end)
p [1, "a", :b, 2.5, nil].grep(Integer), %w[apple bob].grep("bob"), [1, 2, 3, 4].grep(2..3) { |x| x * 10 }
p [1, "a", :b].grep_v(Integer), [1, 2, 3].grep_v(2) { |x| -x }
p({ a: 1 }.each.grep(Array))
p [1, 2, 3, 2].rindex(2), [1, 2, 3].rindex { |x| x < 3 }, [1].rindex(5), [].rindex(1)
