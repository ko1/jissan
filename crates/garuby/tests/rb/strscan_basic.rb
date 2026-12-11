require "strscan"

s = StringScanner.new("foo bar 12 é!")
p s
p s.scan(/\w+/), s.matched, s.pre_match, s.post_match, s.pos
p s.scan(/\d/), s.matched?, s.pos
p s.skip(/\s+/), s.match?(/b/), s.check(/\w+/), s.pos
p s.scan_until(/ /), s.pre_match, s.matched, s.pos
p s.check_until(/é/), s.exist?(/!/), s.skip_until(/\d\d/), s.pos
p s.getch, s.getch, s.charpos, s.pos
p s.eos?, s.rest, s.rest_size, s.peek(1)
s.unscan
p s.pos, s.peek_byte, s.bol?
s.terminate
p s.eos?, s.scan(/x/), s.getch, s
s.reset
p s.pos, s.beginning_of_line?
p s.scan(/(?<w>f)(o)(x)?/), s[0], s[1], s[:w], s["w"], s[2], s[3], s.captures, s.values_at(0, 1, -1), s.size
begin
  s[:zz]
rescue IndexError => e
  p e.message
end
p s.scan(/\Ao/), s.scan(/^ /), s.scan("bar"), s.scan(" "), s.scan("bar")
s.string = "ab"
s << "cd"
p s.string, s.pos, s.scan_until("c"), s.pre_match, s.search_full(/d/, false, true), s.scan_full(/d/, true, false)
begin
  s.unscan
rescue ScanError => e
  p e.class
end
s.pos = -1
p s.pos
begin
  s.pos = 9
rescue RangeError => e
  p e.message
end
