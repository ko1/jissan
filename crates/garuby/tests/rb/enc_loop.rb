# A loop of one small change of a growing text is linear: what is known of the text stays known
N = ENV["GARUBY_GC_STRESS"] ? 300 : 40_000
def now = Process.clock_gettime(Process::CLOCK_MONOTONIC)
texts = {
  "utf8" => ["あ", "い"], "ascii" => ["a", "b"], "bin" => ["\xff".b, "\xfe".b], "bin7" => ["a".b, "b".b],
  "us" => ["a".dup.force_encoding("US-ASCII"), "b"], "us broken" => ["\xff".dup.force_encoding("US-ASCII"), "b"], "utf8 and us" => ["あ", "b".dup.force_encoding("US-ASCII")],
}
ops = {
  "<< x" => ->(s, x) { s << x }, "<< 97" => ->(s, x) { s << 97 }, "<< 200" => ->(s, x) { s << 200 }, "concat" => ->(s, x) { s.concat(x, x) },
  "insert" => ->(s, x) { s.insert(-1, x) }, "[]=" => ->(s, x) { s << "a"; s[0] = "b" }, "setbyte" => ->(s, x) { s << x; s.setbyte(0, 98); s.setbyte(-1, 98) },
  "interpolation" => ->(s, x) { s << "#{x}#{1}" }, "valid" => ->(s, x) { s << x; s.start_with?("a") }, "byteslice" => ->(s, x) { s << x; s.byteslice(-1, 1) },
}
texts.each do |k, (first, x)|
  ops.each do |o, f|
    s = first.dup
    t = now
    N.times { f.(s, x) }
    d = now - t
    puts "#{k} #{o}: #{s.encoding} #{s.valid_encoding?} #{d < 4 ? "ok" : "#{d} s"}"
  end
end

# matches of a long text: counted once
s = ("あ" * 40_000).b.force_encoding("UTF-8")
{ "match?" => -> { s.match?(/\A./) }, "match? at" => -> { s.match?(/./, 0) }, "start_with?" => -> { s.start_with?(/./) }, "=~" => -> { s =~ /\A./ }, "===" => -> { /\A./ === s } }.each do |o, f|
  t = now
  (N / 2).times { f.() }
  d = now - t
  puts "#{o} #{d < 3 ? "ok" : "#{d} s"}"
end
