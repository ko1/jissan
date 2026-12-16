%i[next peek next_values peek_values rewind size].each do |m|
  e = [1,2].each.freeze
  p [m, (e.send(m) rescue $!.class)]
end
e = [1,2].each
e.next
p((e.clone rescue $!.message))
p((e.dup rescue $!.message))
f = [1,2].each.freeze
p f.clone.frozen?, f.dup.frozen?
e = [1,2].each
e.feed 1 rescue p $!
p((e.feed 2 rescue $!.message))
e.next
p e.next
p((e.feed 3))
p((e.feed 4 rescue $!.message))
begin; e.next; rescue StopIteration => x; p x.result; p x.message; end
begin; e.next; rescue StopIteration => x; p x.result; end
e.rewind
p e.next
e = [1,2,3].map
begin
  while true
    v = e.next
    e.feed v*10
  end
rescue StopIteration => x
  p x.result
end
p loop { raise StopIteration, "a" }
x = StopIteration.new("q"); p x.result
p loop.size
p loop.class
g = Enumerator.new { |y| y << 1; :done }
g.next
begin; g.next; rescue StopIteration => x; p x.result; end
e = [1,2].each; e.next; e.feed :a
e.rewind
p((e.feed :b), (e.feed :c rescue $!.message))
e=[1,2,3].each; e.next; e.rewind; p e.next
e = [1,2,3]. each
p e.dup.next, e.next
e.next
p((e.clone rescue $!.message))
