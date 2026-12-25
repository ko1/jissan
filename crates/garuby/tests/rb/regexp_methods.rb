require 'strscan'
# (re-1) String methods and MatchData by a table of regexps and texts
RES = [/a/, /b+/, /(a)(b)?/, /(?<x>a)(?<y>z)?/, //, /\b/, /é/, /[[:alpha:]]+/, /(?<=a)b/, /x*/, /\s+/, /(?i)AB/, /$/, "a", "", ".", "ab"]
TX = ["", "a", "ab", "aab b", "éaéb", "日本a語b", " ab\n"]
def tr = (yield rescue [$!.class, $!.message])
RES.each do |r|
  TX.each do |t|
    a = []
    a << tr { t.sub(r, '<\0\1>') } << tr { t.gsub(r, '[\k<x>]') } << tr { t.gsub(r, 'a' => '1', 'b' => '2') } << tr { t.gsub(r) { |m| m.upcase + $~.pre_match.size.to_s } } << tr { t.gsub(r).with_index.map { |m, i| [m, i] } }
    a << tr { t.scan(r) } << tr { x = []; t.scan(r) { |m| x << [m, $~.begin(0)] }; x } << tr { t.split(r) } << tr { t.split(r, -1) } << tr { t.split(r, 2) }
    a << tr { t.index(r) } << tr { t.index(r, 1) } << tr { t.index(r, -1) } << tr { t.rindex(r) } << tr { t.rindex(r, 1) } << tr { t.rindex(r, -2) } << tr { t.byteindex(r) } << tr { t.byteindex(r, 1) } << tr { t.byterindex(r) }
    a << tr { t.partition(r) } << tr { t.rpartition(r) } << tr { t.start_with?(r) } << tr { t[r] } << tr { t.dup.slice!(r) } << tr { u = t.dup; u[r] = "Q"; u } << tr { t =~ r } << tr { t.match(r)&.to_a } << tr { t.match(r, 1)&.offset(0) } << tr { t.match?(r, 1) }
    a << tr { u = t.dup; [u.sub!(r, "-"), u] } << tr { u = t.dup; [u.gsub!(r, "-"), u] } << [$~, $1, $2, $+, $`, $']
    a << tr { t.each_line.grep(r) } << tr { t.tr('a', 'b').then { |x| x.sub(r) { $&.inspect } } }
    if Regexp === r
      a << tr { t[r, 1] } << tr { t[r, :x] } << tr { u = t.dup; u[r, 1] = "W"; u }
      a << tr { m = r.match(t); m && [m.regexp, m.names, m.captures, m.named_captures, m.named_captures(symbolize_names: true), m.values_at(0, 1, -1), m.values_at(0..1), m[0, 2], m[0..], m[-1], m.begin(0), m.end(0), m.byteoffset(0), m.pre_match, m.post_match, m.to_s, m.inspect, m.size, m.string, m == r.match(t), m.eql?(1), m.hash == r.match(t).hash, m.deconstruct, m.deconstruct_keys(nil), m.match(0), m.match_length(0), m.string.frozen?] }
      a << tr { r.match(t)[:nope] } << tr { r.match(t).begin(9) } << tr { r.match(t).offset(-1) } << tr { r.match(t).match(:x) } << tr { r.match(t)[9] }
    end
    a << tr { s = StringScanner.new(t); x = []; until s.eos?; x << [s.scan(r), s.pos, s.matched, s.pre_match, s.post_match]; x << [s.getch, s.pos]; end; x }
    a << tr { s = StringScanner.new(t); [s.scan_until(r), s.pos, s.matched, s.pre_match, s.post_match, s.matched_size, s[0], s.check_until(r), s.skip_until(r), s.exist?(r), s.pos, s.rest, s.unscan.pos] }
    a << tr { s = StringScanner.new(t, fixed_anchor: true); s.getch; [s.scan(r), s.pos, s.scan_until(r), s.pre_match, s.pos] }
    puts "#{r.inspect} #{t.inspect}", a.map(&:inspect).join(" ")
  end
end
