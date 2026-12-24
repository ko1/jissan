# UTF-16 and UTF-32: chomp, lines, casecmp, and encode with a decoration or a byte order mark
def show(x) = x.is_a?(String) ? [x.b, x.encoding.to_s, x.valid_encoding?].inspect : x.is_a?(Array) ? "[" + x.map { |y| show(y) }.join(", ") + "]" : x.inspect
def t(name)
  r = yield
  puts "#{name}: #{show(r)}"
rescue => e
  puts "#{name}: #{e.class}: #{e.message}"
end
ENCS = %w[UTF-16LE UTF-16BE UTF-32LE UTF-32BE]
ENCS.each do |e|
  t("chomp") { ["a\n\n", "a\r\n\n", "a\n\r\n", "a\r", "\n", "", "ਊ\n", "ഊ"].map { |s| s = s.encode(e); [s.chomp(""), s.chomp] } }
  t("lines") { ["a\n\nb", "a\n\n\nb\n", "a\r\n\r\nb", "੡\nb", "a\nb", "\n\na"].map { |s| [s.encode(e).lines(""), s.encode(e).lines("", chomp: true)] } }
  t("casecmp") { [["Ab", "aB"], ["䅂", "慢"], ["a", "ab"], ["é", "É"], ["B", "a"], ["Z", "é"]].map { |x, y| [x.encode(e).casecmp(y.encode(e)), x.encode(e).casecmp?(y.encode(e))] } }
  t("newline") { [{ crlf_newline: true }, { cr_newline: true }, { universal_newline: true }].map { |o| "é\r\n\n".encode(e).encode("UTF-8", **o) } }
  t("newline 2") { ["a\nb".encode(e).encode(crlf_newline: true), "a\r\nb".encode(e).encode("UTF-16BE", universal_newline: true), "a\nb".encode(e, crlf_newline: true)] }
  t("xml") { ["é<&\"".encode(e).encode("US-ASCII", xml: :text), "é<&\"".encode(e).encode("UTF-8", xml: :attr), "<".encode(e).encode(e, xml: :text), "é<".encode(e, xml: :attr)] }
  t("bom") { ["aé".encode(e).encode("UTF-16"), "aé".encode(e).encode("UTF-32"), "aé".encode("UTF-16").encode(e), "aé".encode("UTF-32").encode(e)] }
end
t("bom") { ["".encode("UTF-16"), "a".encode("UTF-16"), "a\n".encode("UTF-16", crlf_newline: true), "é".encode("UTF-32")] }
["\xFF\xFEa\0", "\xFE\xFF\0a", "a\0", "\0a", "", "\xFF\xFE", "\xFE"].each { |x| t("from UTF-16") { x.dup.force_encoding("UTF-16").encode("UTF-8") } }
["\xFF\xFE\0\0a\0\0\0", "\0\0\xFE\xFF\0\0\0a", "\0\0\0a", ""].each { |x| t("from UTF-32") { x.dup.force_encoding("UTF-32").encode("UTF-8") } }
require "strscan"
t("getch") { s = StringScanner.new("éab"); s.get_byte; [s.getch, s.pos, s.getch, s.getch, s.getch] }
t("getch 2") { s = StringScanner.new("é\xFFa"); [s.getch, s.getch, s.getch, s.pos] }
