def t(label)
  r = yield
  r = r.map { |x| x.is_a?(String) && x.bytesize > 200 ? [x.bytesize, x.sum, x.encoding] : x } if r.is_a?(Array)
  r = [r.bytesize, r.sum, r.encoding] if r.is_a?(String) && r.bytesize > 200
  puts "#{label}: #{r.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "zlib"
require "stringio"

# bytes that repeat, and bytes that do not (the same in every run)
def text(n) = ("The quick brown fox jumps over the lazy dog. " * (n / 45 + 1)).byteslice(0, n)
def noise(n, x = 1)
  a = Array.new((n + 3) / 4) { x = (x * 1103515245 + 12345) & 0xffffffff }
  a.map { |v| [v & 255, v >> 8 & 255, v >> 16 & 255, v >> 24 & 255].map(&:chr).join.b }.join.b.byteslice(0, n)
end
SIZES = [0, 1, 2, 100, 1023, 1024, 1025, 4095, 4096, 4097, 16383, 16384, 16385, 32767, 32768, 32769, 65535, 65536, 65537, 100_000]
N = noise(100_000)

# --- the module
t(:consts) { [Zlib::VERSION, Zlib::ZLIB_VERSION == Zlib.zlib_version, Zlib.constants.sort] }
t(:crc) { [Zlib.crc32, Zlib.crc32("abc"), Zlib.crc32("abc", 5), Zlib.crc32("c", Zlib.crc32("ab")), Zlib.crc32(nil), Zlib.crc32(""), Zlib.crc32(N)] }
t(:adler) { [Zlib.adler32, Zlib.adler32("abc"), Zlib.adler32("abc", 5), Zlib.adler32("c", Zlib.adler32("ab")), Zlib.adler32(nil), Zlib.adler32(N)] }
t(:crc_neg) { [Zlib.crc32("a", -1), Zlib.crc32("a", 2**32 - 1)] }
t(:crc_big) { Zlib.crc32("a", 2**64) }
t(:crc_type) { Zlib.crc32(1) }
t(:crc_io) { Zlib.crc32(StringIO.new(N)) }
t(:crc_io_like) { o = Object.new; a = ["ab", "c", nil]; o.define_singleton_method(:read) { |*x| a.shift }; Zlib.crc32(o) }
t(:combine) { [Zlib.crc32_combine(Zlib.crc32("ab"), Zlib.crc32("cde"), 3) == Zlib.crc32("abcde"), Zlib.adler32_combine(Zlib.adler32("ab"), Zlib.adler32("cde"), 3) == Zlib.adler32("abcde")] }
t(:table) { x = Zlib.crc_table; [x.size, x.first(3), x.last, x.sum] }
t(:errors) { [Zlib::Error, Zlib::DataError, Zlib::BufError, Zlib::StreamEnd, Zlib::NeedDict, Zlib::MemError, Zlib::StreamError, Zlib::VersionError, Zlib::GzipFile::Error, Zlib::GzipFile::NoFooter].map(&:superclass) }

# --- deflate and inflate
SIZES.each do |n|
  t("size #{n}") do
    [text(n), N.byteslice(0, n)].flat_map { |s| d = Zlib.deflate(s); i = Zlib.inflate(d); [d.bytesize, Zlib.crc32(d), i == s.b, i.encoding] }
  end
end
t(:levels) { (-1..9).map { |l| Zlib.deflate(text(5000), l).bytesize } }
t(:level_bad) { Zlib.deflate("a", 10) }
t(:level_nil) { Zlib.deflate("a", nil) }
t(:utf8) { s = "日本語" * 100; r = Zlib.inflate(Zlib.deflate(s)); [r.encoding, r.bytesize, r.force_encoding("UTF-8") == s] }
t(:frozen) { Zlib.inflate(Zlib.deflate("abc".freeze).freeze) }
t(:deflate_type) { Zlib.deflate(1) }
t(:inflate_empty) { Zlib.inflate("") }
t(:inflate_bad) { Zlib.inflate("not zlib at all") }
t(:inflate_cut) { d = Zlib.deflate(text(5000)); Zlib.inflate(d.byteslice(0, d.bytesize - 5)) }
t(:inflate_cut2) { d = Zlib.deflate(N); Zlib.inflate(d.byteslice(0, 50_000)) }
t(:inflate_flip) { d = Zlib.deflate(text(5000)); d.setbyte(20, d.getbyte(20) ^ 0xff); Zlib.inflate(d) }
t(:inflate_sum) { d = Zlib.deflate("abc"); d.setbyte(-1, d.getbyte(-1) ^ 1); Zlib.inflate(d) }
t(:inflate_more) { Zlib.inflate(Zlib.deflate("abc") + "rest") }
t(:flips) { d = Zlib.deflate(text(300) + N.byteslice(0, 100)); d.bytesize.times.map { |i| x = d.dup; x.setbyte(i, x.getbyte(i) ^ 0x55); begin; Zlib.inflate(x).bytesize; rescue Zlib::Error => e; "#{e.class}: #{e.message}"; end }.tally }
t(:cuts) { d = Zlib.deflate(text(300) + N.byteslice(0, 100)); (0...d.bytesize).map { |i| begin; Zlib.inflate(d.byteslice(0, i)); rescue Zlib::Error => e; "#{e.class}: #{e.message}"; end }.tally }
t(:error_args) { Zlib.inflate("xxxx") rescue [$!.message, $!.is_a?(StandardError), $!.backtrace.class] }

t(:block) { a = []; r = Zlib::Deflate.new.deflate(N, Zlib::FINISH) { |c| a << c }; [r, a.map(&:bytesize), a.join.bytesize] }
t(:iblock) { d = Zlib.deflate(N); a = []; z = Zlib::Inflate.new; r = z.inflate(d) { |c| a << c }; [r, a.map(&:bytesize), a.join == N, z.finished?] }
t(:iblock_break) { d = Zlib.deflate(N); z = Zlib::Inflate.new; z.inflate(d) { |c| break c.bytesize } }
t(:iblock_raise) { d = Zlib.deflate(N); z = Zlib::Inflate.new; z.inflate(d) { |c| raise KeyError, "in block" } }
t(:iblock_after) { d = Zlib.deflate(N); z = Zlib::Inflate.new; (z.inflate(d) { |c| raise KeyError, "x" }) rescue 0; [z.finished?, z.total_out, z.inflate(nil)&.bytesize, z.finished?] }
t(:iblock_keep) { d = Zlib.deflate(N); a = []; Zlib::Inflate.new.inflate(d) { |c| c << "x"; a << c }; a.map(&:bytesize) }
t(:sblock) { a = []; r = Zlib::Inflate.inflate(Zlib.deflate("q" * 50_000)) ; [r.bytesize, a] }
t(:buffer) { z = Zlib::Inflate.new; b = +"old"; r = z.inflate(Zlib.deflate(text(20_000)), buffer: b); [r.equal?(b), b.bytesize, z.finish.bytesize] }
t(:buffer_block) { z = Zlib::Inflate.new; b = +""; n = []; z.inflate(Zlib.deflate(N), buffer: b) { |c| n << [c.bytesize, c.equal?(b)] }; n }
t(:buffer_frozen) { Zlib::Inflate.new.inflate(Zlib.deflate("a"), buffer: "f".freeze) }
t(:buffer_type) { Zlib::Inflate.new.inflate(Zlib.deflate("a"), buffer: 1) }

t(:stream) do
  z = Zlib::Deflate.new
  a = [z.avail_in, z.avail_out, z.total_in, z.total_out, z.data_type, z.adler, z.finished?, z.closed?]
  z << text(3000)
  b = [z.total_in, z.finished?]
  z << N.byteslice(0, 3000)
  s = z.finish
  c = [s.bytesize, z.total_in, z.total_out, z.finished?, z.stream_end?, z.adler]
  z.close
  [a, b, c, z.closed?, z.ended?]
end
t(:closed) { z = Zlib::Deflate.new; z.close; z << "a" }
t(:closed2) { z = Zlib::Deflate.new; z.close; z.close }
t(:closed3) { z = Zlib::Inflate.new; z.end; z.total_in }
t(:flush) { z = Zlib::Deflate.new; a = z.deflate(text(100)); b = z.flush; c = z.flush; d = z.deflate("x", Zlib::SYNC_FLUSH); e = z.flush(Zlib::FULL_FLUSH); f = z.finish; r = Zlib.inflate(a + b + c + d + e + f); [[a, b, c, d, e, f].map(&:bytesize), r.bytesize] }
t(:flush_none) { z = Zlib::Deflate.new; z << "abc"; [z.flush(Zlib::NO_FLUSH), z.finish.bytesize] }
t(:bytewise) { z = Zlib::Inflate.new; r = +""; Zlib.deflate(text(2000)).each_char { |c| r << z.inflate(c) }; r << z.finish; [r == text(2000), z.finished?, z.total_in, z.total_out] }
t(:add) { z = Zlib::Inflate.new; d = Zlib.deflate(text(20_000)); z << d.byteslice(0, 40); z << d.byteslice(40..); r = z.finish; [r.bytesize, z.total_in] }
t(:after_end) { z = Zlib::Inflate.new; a = z.inflate(Zlib.deflate("abc") + "tail"); b = z.inflate("more"); c = z.avail_in; [a, b, c, z.finish, z.flush_next_in] }
t(:next_in) { z = Zlib::Inflate.new; z.inflate(Zlib.deflate("a") + "zzz"); [z.avail_in, z.total_in, z.flush_next_in, z.avail_in, z.flush_next_out] }
t(:avail_out) { z = Zlib::Deflate.new; z.avail_out = 5000; a = z.avail_out; z << text(100); z.avail_out = 10; [a, z.finish.bytesize] }
t(:reset) { z = Zlib::Deflate.new; z << "abc"; z.reset; [z.total_in, z.deflate("xyz", Zlib::FINISH) == Zlib.deflate("xyz")] }
t(:reset_i) { z = Zlib::Inflate.new; 3.times.map { r = z.inflate(Zlib.deflate("n")); z.reset; r } }
t(:need_finish) { z = Zlib::Inflate.new; z.inflate(Zlib.deflate(text(500)).byteslice(0, 20)); z.finish }
t(:close_unfinished) { z = Zlib::Inflate.new; z << Zlib.deflate(text(500)).byteslice(0, 20); z.close }
t(:dup) { z = Zlib::Deflate.new; z << text(1000); y = z.dup; z << "a"; y << "b"; [Zlib.inflate(z.finish)[-1], Zlib.inflate(y.finish)[-1]] }
t(:idup) { d = Zlib.deflate(text(20_000)); z = Zlib::Inflate.new; z << d.byteslice(0, 50); y = z.dup; [z.inflate(d.byteslice(50..)).bytesize, y.inflate(d.byteslice(50..)).bytesize] }
t(:params) { z = Zlib::Deflate.new(9); a = z.deflate(text(30_000)); z.params(1, Zlib::HUFFMAN_ONLY); z << text(1000); [Zlib.inflate(a + z.finish).bytesize] }
t(:params_bad) { Zlib::Deflate.new.params(100, 0) }
t(:strategies) { [Zlib::FILTERED, Zlib::HUFFMAN_ONLY, Zlib::RLE, Zlib::FIXED].map { |s| z = Zlib::Deflate.new(nil, nil, nil, s); z.deflate(text(2000), Zlib::FINISH).bytesize } }
t(:wbits) { [-15, -9, 9, 15, 31].map { |w| z = Zlib::Deflate.new(nil, w, 1); d = z.deflate(text(2000), Zlib::FINISH); [d.bytesize, Zlib::Inflate.new(w).inflate(d).bytesize] } }
t(:wbits_auto) { z = Zlib::Deflate.new(nil, 31); Zlib::Inflate.new(47).inflate(z.deflate("auto", Zlib::FINISH)) }
t(:wbits_bad) { Zlib::Deflate.new(nil, 100) }
t(:wbits_bad2) { Zlib::Inflate.new(100) }
t(:raw) { z = Zlib::Inflate.new(-15); z.inflate(Zlib::Deflate.new(nil, -15).deflate("raw", Zlib::FINISH)) }
t(:dict) { z = Zlib::Deflate.new; a = z.set_dictionary("hello world"); d = z.deflate("hello world hello", Zlib::FINISH); i = Zlib::Inflate.new; (i.inflate(d) rescue i.set_dictionary("hello world")); [a, d.bytesize, i.inflate("")] }
t(:dict_need) { z = Zlib::Deflate.new; z.set_dictionary("hello"); Zlib.inflate(z.deflate("hello", Zlib::FINISH)) }
t(:dict_wrong) { z = Zlib::Deflate.new; z.set_dictionary("hello"); d = z.deflate("hello", Zlib::FINISH); i = Zlib::Inflate.new; (i.inflate(d) rescue 0); i.set_dictionary("jello") }
t(:dict_add) { z = Zlib::Deflate.new; z.set_dictionary("hello"); d = z.deflate("hello hello", Zlib::FINISH); i = Zlib::Inflate.new; i.add_dictionary("other"); i.add_dictionary("hello"); i.inflate(d) }
t(:sync) { z = Zlib::Deflate.new; a = z.deflate("first" * 20, Zlib::FULL_FLUSH); b = z.deflate("second" * 20, Zlib::FINISH); i = Zlib::Inflate.new; (i.inflate(a.byteslice(0, 5) + "\xff\xff\xff".b) rescue 0); [i.sync(a.byteslice(-6..) + b), i.sync_point?] }
t(:alloc) { Zlib::Deflate.allocate.finish }
t(:base_new) { Zlib::ZStream.new }
t(:sub) { k = Class.new(Zlib::Deflate) { def initialize = super(9); def extra = 1 }; z = k.new; [z.deflate("a", 4).bytesize, z.extra] }
t(:user_string) { k = Class.new(String); r = Zlib.deflate(k.new("abc")); [r.class, Zlib.inflate(k.new(r)).class] }
t(:to_str) { o = Object.new; def o.to_str = "abc"; Zlib.inflate(Zlib.deflate(o)) }
t(:input_kept) { s = Zlib.deflate(text(100)); c = s.dup; Zlib.inflate(s); [s == c, s.frozen?, s.instance_variables] }
t(:result_plain) { s = Zlib.deflate("abc"); s << "x"; [s.frozen?, s.instance_variables, s.dup.bytesize, s.class] }

# --- gzip
def gz(s, *a, **k)
  io = StringIO.new(+"".b)
  w = Zlib::GzipWriter.new(io, *a, **k)
  w.mtime = 1
  yield w if block_given?
  w.write(s)
  w.close
  io.string
end
SIZES.each { |n| t("gzip #{n}") { s = N.byteslice(0, n); g = gz(s); r = Zlib::GzipReader.new(StringIO.new(g)); x = r.read; [g.bytesize, Zlib.crc32(g), x == s, x.encoding, r.crc, r.eof?, r.close.class] } }
t(:gzip) { g = Zlib.gzip(text(1000)); [Zlib.gunzip(g).bytesize, Zlib.gunzip(g).encoding, g.byteslice(0, 4), g.byteslice(10..) == gz(text(1000)).byteslice(10..)] }
t(:gzip_level) { [Zlib.gzip(text(1000), level: 1).bytesize, Zlib.gzip(text(1000), level: 9, strategy: Zlib::HUFFMAN_ONLY).bytesize] }
t(:gzip_kw) { Zlib.gzip("a", foo: 1) }
t(:gunzip_bad) { Zlib.gunzip("nope, no gzip here") }
t(:gunzip_empty) { Zlib.gunzip("") }
t(:gunzip_crc) { g = Zlib.gzip("abc"); g.setbyte(-6, g.getbyte(-6) ^ 1); Zlib.gunzip(g) }
t(:gunzip_len) { g = Zlib.gzip("abc"); g.setbyte(-1, 9); Zlib.gunzip(g) }
t(:gunzip_cuts) { g = Zlib.gzip(text(200)); (0...g.bytesize).map { |i| begin; Zlib.gunzip(g.byteslice(0, i)).bytesize; rescue Zlib::Error => e; "#{e.class}: #{e.message}"; end }.tally }
t(:reader_cuts) { g = gz(text(200)); (0...g.bytesize).map { |i| begin; Zlib::GzipReader.new(StringIO.new(g.byteslice(0, i))).read.bytesize; rescue Zlib::Error => e; "#{e.class}: #{e.message}"; end }.tally }
t(:header) { r = Zlib::GzipReader.new(StringIO.new(gz("abc") { |w| w.orig_name = "name.txt"; w.comment = "a comment" })); [r.orig_name, r.comment, r.mtime.to_i, r.level, r.os_code, r.crc, r.orig_name.encoding, r.sync, r.lineno] }
t(:header_extra) { g = gz("abc"); g.setbyte(3, 4 | 2); h = g.byteslice(0, 10) + "\x03\x00xyz\x12\x34".b + g.byteslice(10..); Zlib::GzipReader.new(StringIO.new(h)).read }
t(:header_method) { g = gz("abc"); g.setbyte(2, 7); Zlib::GzipReader.new(StringIO.new(g)) }
t(:header_multi) { g = gz("abc"); g.setbyte(3, 2 | 0x20); Zlib::GzipReader.new(StringIO.new(g)) }
t(:header_late) { gz("abc") { |w| w.write("x"); w.orig_name = "late" } }
t(:header_nul) { io = StringIO.new(+""); w = Zlib::GzipWriter.new(io); w.orig_name = "a\0b"; w.close; Zlib::GzipReader.new(StringIO.new(io.string)).orig_name }
t(:mtime) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); a = w.mtime.to_i; w.mtime = Time.at(77); b = w.mtime.to_i; w.mtime = 5.9; c = w.mtime.to_i; w.close; [a, b, c, io.string.byteslice(4, 4)] }
t(:mtime_0) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); w.mtime = 0; w.close; io.string.byteslice(4, 4) }
L = "one\ntwo\n\nthree\r\nfour\n\n\n\nfive"
def rd(s = L, **k) = Zlib::GzipReader.new(StringIO.new(gz(s)), **k)
t(:gets) { r = rd; a = []; while (l = r.gets); a << [l, r.lineno]; end; [a, r.gets, r.eof?, $_] }
t(:gets_sep) { r = rd; [r.gets("e"), r.gets(""), r.gets(nil), r.gets(nil), r.gets("")] }
t(:gets_limit) { r = rd; [r.gets(2), r.gets("\n", 3), r.gets("o", 0), r.gets(100), r.gets(nil, 4)] }
t(:gets_para) { r = rd; a = []; while (l = r.gets("")); a << l; end; a }
t(:gets_limit_utf8) { r = rd("日本語\nあ"); [r.gets(1), r.gets(4), r.gets(100), r.gets] }
t(:gets_bad) { rd.gets(1, 2, 3) }
t(:gets_enc) { r = rd("日本語\n"); l = r.gets; [l.encoding, l, l.valid_encoding?] }
t(:gets_chomp) { rd.gets(chomp: true) }
t(:readline) { r = rd("a\nb"); [r.readline, r.readline, (r.readline rescue [$!.class, $!.message])] }
t(:readlines) { [rd.readlines, rd.readlines("o"), rd.readlines(nil), rd.readlines("")] }
t(:each) { a = []; r = rd; x = r.each { |l| a << l }; [a.size, x.equal?(r), rd.each_line.class, rd.each_line.to_a.size, rd.each_line("e").first] }
t(:each_byte) { r = rd("abc"); a = []; r.each_byte { |b| a << b }; [a, rd("abc").each_byte.to_a, rd("abc").each_char.to_a] }
t(:lineno) { r = rd; r.lineno = 10; r.gets; r.gets; [r.lineno, $_] }
t(:read_n) { r = rd(text(300)); [r.read(0), r.read(10), r.read(10).encoding, r.pos, r.read(1000).bytesize, r.read(1), r.read(0), r.read] }
t(:read_neg) { rd.read(-1) }
t(:read_buf) { r = rd(text(300)); b = +"zz"; x = r.read(5, b); [x.equal?(b), b.dup, r.read(1000, b).bytesize, r.read(5, b), b] }
t(:read_buf_all) { r = rd("日本"); b = +"zz"; x = r.read(nil, b); [x.equal?(b), b, b.encoding] }
t(:read_buf_frozen) { rd.read(3, "f".freeze) }
t(:readpartial) { r = rd(text(5000)); [r.readpartial(10), r.readpartial(100_000).bytesize, (r.readpartial(1) rescue [$!.class, $!.message])] }
t(:readpartial_buf) { r = rd("abcdef"); b = +""; r.readpartial(4, b); a = b.dup; r.readpartial(4, b); [a, b, r.readpartial(0)] }
t(:getc) { r = rd("aあ\xff"); a = []; while (c = r.getc); a << c; end; [a, a.map(&:encoding), r.readchar] rescue [a, $!.class, $!.message] }
t(:getbyte) { r = rd("aあ"); [r.getbyte, r.readbyte, r.getbyte, r.getbyte, r.getbyte, (r.readbyte rescue [$!.class, $!.message])] }
t(:unget) { r = rd("abc"); c = r.getc; r.ungetc(c); r.ungetc("あ"); r.ungetbyte(0x41); [r.read, r.crc, r.eof?] }
t(:unget_nil) { r = rd("abc"); r.ungetbyte(nil); r.ungetc(nil) }
t(:unget_int) { r = rd("abc"); r.ungetc(0x3042); r.read }
t(:unget_long) { r = rd("abc"); r.getc; r.ungetc("x" * 5000); x = r.read; [x.bytesize, x[-3..]] }
t(:unget_end) { r = rd("ab"); r.read; r.ungetbyte(0x5a); [r.eof?, r.read, r.eof?] }
t(:pos) { r = rd; r.gets; a = r.pos; r.tell == a ? a : :no }
t(:rewind) { r = rd; a = r.gets; r.gets; r.rewind; [r.pos, r.lineno, r.gets == a, r.rewind] }
t(:rewind_io) { o = StringIO.new(gz("ab")); r = Zlib::GzipReader.new(o); r.read; o.define_singleton_method(:seek) { |*a| raise IOError, "no seek" }; r.rewind }
t(:unused) { g = gz("abc") + "rest of it"; r = Zlib::GzipReader.new(StringIO.new(g)); r.read; a = r.unused; r.finish; [a, a&.encoding] }
t(:unused_none) { r = rd("a"); a = r.unused; r.read; [a, r.unused] }
t(:multi) { g = gz("abc") + gz("def"); io = StringIO.new(g); r = Zlib::GzipReader.new(io); a = r.read; u = r.unused; r.finish; io.pos -= u.bytesize; [a, Zlib::GzipReader.new(io).read] }
t(:zcat) { g = gz("abc") + gz("def\nx\n"); a = []; r = Zlib::GzipReader.zcat(StringIO.new(g)); Zlib::GzipReader.zcat(StringIO.new(g)) { |l| a << l }; [r, a] }
t(:finish) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); w << "a"; x = w.finish; [x.equal?(io), io.closed?, w.closed?, (w.write("b") rescue [$!.class, $!.message])] }
t(:close) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); x = w.close; [x.equal?(io), io.closed?, w.closed?, (w.close rescue [$!.class, $!.message]), (w.to_io rescue $!.class)] }
t(:wrap) { io = StringIO.new(+"".b); r = Zlib::GzipWriter.wrap(io) { |w| w.mtime = 1; w << "q"; 5 }; [r, io.closed?, Zlib::GzipReader.wrap(StringIO.new(io.string)) { |x| x.read }] }
t(:wrap_raise) { io = StringIO.new(+"".b); Zlib::GzipWriter.wrap(io) { |w| raise KeyError, "in wrap" } rescue [$!.class, io.closed?] }
t(:wrap_closed) { io = StringIO.new(+"".b); Zlib::GzipWriter.wrap(io) { |w| w.close; 1 } }
t(:write) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io, 9, Zlib::FILTERED); a = [w.write("a", 1, :c), w << "d" << "e", w.putc(0x166), w.putc("xy"), w.print("p", 2), w.puts(["l", ["m"]], "n\n"), w.printf("%03d", 7), w.pos, w.tell, w.level]; w.close; a[1] = a[1].class; [a, Zlib.gunzip(io.string)] }
t(:write_none) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); [w.write, w.write("")] }
t(:write_enc) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io, external_encoding: "UTF-16LE"); w.write("aあ"); w.close; Zlib.gunzip(io.string) }
t(:flush_w) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); w.mtime = 1; w << text(100); a = io.string.bytesize; w.flush; b = io.string.bytesize; w.sync = true; w << "x"; c = io.string.bytesize; w.close; [a, b, c, w.closed?, io.string.bytesize] }
t(:level) { Zlib::GzipWriter.new(StringIO.new, 11) }
t(:reader_enc) { r = rd("aあ", external_encoding: "UTF-16LE"); x = rd("caf\xe9", external_encoding: "ISO-8859-1").read; [r.external_encoding, r.read.encoding, x.encoding, x] }
t(:reader_int) { r = rd("caf\xe9 \xe8", external_encoding: "ISO-8859-1", internal_encoding: "UTF-8"); [r.external_encoding, r.getc, r.getc, r.read, r.read] }
t(:reader_int2) { r = rd("a\xe9\nb\xe8\n", encoding: "ISO-8859-1:UTF-8"); [r.gets, r.gets(3), r.gets].map { |x| [x, x&.encoding] } }
t(:reader_undef) { rd("a\x81", external_encoding: "Windows-1252", internal_encoding: "UTF-8").read }
t(:reader_undef2) { rd("a\x81", external_encoding: "Windows-1252", internal_encoding: "UTF-8", undef: :replace, replace: "!").read }
t(:reader_invalid) { rd("a\xffb", external_encoding: "UTF-8", internal_encoding: "UTF-16BE", invalid: :replace).read }
t(:reader_opt_bad) { rd("a", external_encoding: "UTF-8", internal_encoding: "UTF-16BE", invalid: :foo) }
t(:reader_16) { r = rd("aあ😀b\n".encode("UTF-16"), external_encoding: "UTF-16", internal_encoding: "UTF-8"); [r.getc, r.getc, r.getc, r.getc, r.read] }
t(:reader_16le) { r = rd("\xff\xfe".b + "aあ😀b".encode("UTF-16LE").b, external_encoding: "UTF-16", internal_encoding: "UTF-8"); [r.getc, r.read] }
t(:reader_32) { r = rd("aあ😀b".encode("UTF-32"), external_encoding: "UTF-32", internal_encoding: "UTF-8"); r.read }
t(:reader_16_nomark) { rd("ab", external_encoding: "UTF-16", internal_encoding: "UTF-8").read }
# (what a conversion that raised leaves behind: the same reader is asked again and again)
def again(s, from, n = 100, **o)
  r = rd(s, external_encoding: from, internal_encoding: "UTF-8", **o)
  a = n.times.map { begin; yield r; rescue => e; "#{e.class}: #{e.message}"; end }
  a.chunk_while { |x, y| x == y }.map { |c| [c[0], c.size] }.then { |c| c.size > 12 ? [c.size, c.first(6), c.last(3)] : c }
end
LONG = "no mark in this text. " * 100
t(:again_16_getc) { again(LONG, "UTF-16", &:getc) }
t(:again_32_getc) { again(LONG, "UTF-32", &:getc) }
t(:again_16_read) { again(LONG, "UTF-16", 5, &:read) }
t(:again_32_read) { again(LONG, "UTF-32", 5, &:read) }
t(:again_16_gets) { again("a\nb\nc\n" * 9, "UTF-16", 9, &:gets) }
t(:again_16_mixed) { i = 0; again(LONG, "UTF-16", 20) { |r| (i += 1).odd? ? r.getc : r.gets } }
t(:again_16_short) { again("a", "UTF-16", 5, &:getc) }
t(:again_32_short) { again("abc", "UTF-32", 5, &:getc) }
t(:again_16_half) { again("\xfe\xff\xd8\x00\x00a\x00b".b, "UTF-16", &:getc) }
t(:again_16_half_read) { again("\xfe\xff\x00a\xd8\x00\x00a\x00b".b, "UTF-16", 5, &:read) }
t(:again_16_lone_low) { again("\xff\xfea\x00\x00\xdcb\x00".b, "UTF-16", &:getc) }
t(:again_32_big) { again("\x00\x00\xfe\xff\x00\x00\x00a\x7f\xff\xff\xff\x00\x00\x00b".b, "UTF-32", &:getc) }
t(:again_16_cut) { again("\xfe\xff\x00a\x00".b, "UTF-16", 5, &:getc) }
t(:again_16_replace) { again(LONG, "UTF-16", 3, invalid: :replace, &:getc) }
t(:reader_euc) { rd("\xC6\xFC\xCB\xDC".b, external_encoding: "EUC-JP", internal_encoding: "UTF-8").read }
t(:reader_enc_bad) { rd("ab", external_encoding: "no-such").read }
t(:reader_enc_str) { rd("ab", encoding: "no-such:UTF-8").read.encoding }
t(:reader_enc_both) { rd("ab", encoding: "UTF-16", external_encoding: "US-ASCII").read.encoding }
t(:reader_enc_dash) { r = rd("a", encoding: "ISO-8859-1:-"); [r.external_encoding, r.read.encoding] }
t(:writer_enc2) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io, external_encoding: "ISO-8859-1", internal_encoding: "UTF-8"); w.write("é"); w.putc("é"); w.close; Zlib.gunzip(io.string) }

# --- objects of the program as the IO
class Source
  attr_reader :log
  def initialize(s, step = nil) = (@s = s.b; @at = 0; @step = step; @log = [])
  def read(n = nil, buf = nil)
    @log << n
    n = [n || @s.bytesize, @step || 1 << 30].min
    r = @s.byteslice(@at, n)
    @at += r.bytesize if r
    r = nil if r && r.empty? && n > 0
    buf ? (buf.replace(r || ""); r && buf) : r
  end
end
class Sink
  attr_reader :parts
  def initialize = @parts = []
  def write(s) = (@parts << s; s.bytesize)
end
t(:source) { o = Source.new(gz(N)); r = Zlib::GzipReader.new(o); x = r.read(70_000).bytesize; y = r.read.bytesize; [x, y, o.log.uniq, o.log.size, r.close.equal?(o)] }
t(:source_1) { o = Source.new(gz(text(500)), 1); Zlib::GzipReader.new(o).read.bytesize }
t(:source_lines) { o = Source.new(gz((1..3000).map { |i| "line #{i}\n" }.join), 77); r = Zlib::GzipReader.new(o); [r.each_line.count, r.lineno] }
t(:source_no_read) { Zlib::GzipReader.new(Object.new).read }
t(:source_not_str) { o = Object.new; def o.read(*) = 5; Zlib::GzipReader.new(o) }
t(:source_raise) { o = Source.new(gz(N)); def o.read(*) = @log.size > 3 ? raise(IOError, "gone") : super; r = Zlib::GzipReader.new(o); [(r.read rescue [$!.class, $!.message]), (r.read(3) rescue $!.class)] }
t(:source_throw) { o = Object.new; def o.read(*) = throw(:out, 9); catch(:out) { Zlib::GzipReader.new(o) } }
t(:source_gc) { o = Source.new(gz(N), 500); def o.read(*a) = (GC.start if @log.size % 20 == 0; super); r = Zlib::GzipReader.new(o); n = 0; while (x = r.read(1000)); n += x.bytesize; end; n }
t(:sink) { o = Sink.new; w = Zlib::GzipWriter.new(o); w.mtime = 1; 40.times { |i| w.write(noise(1000, i)) }; w.close; [o.parts.map(&:bytesize), Zlib.gunzip(o.parts.join).bytesize, o.parts[0].encoding] }
t(:sink_raise) { o = Object.new; def o.write(s) = raise(KeyError, "sink"); w = Zlib::GzipWriter.new(o); w << "a"; w.close }
t(:sink_none) { w = Zlib::GzipWriter.new(Object.new); w << "a"; w.close }
t(:sink_path) { o = Sink.new; def o.path = "p.gz"; w = Zlib::GzipWriter.new(o); [w.path, w.close.equal?(o), Zlib::GzipWriter.new(Sink.new).respond_to?(:path)] }
t(:deflate_fiber) { f = Fiber.new { Zlib::Deflate.new.deflate(N, Zlib::FINISH) { |c| Fiber.yield c.bytesize } ; :end }; a = []; while (x = f.resume) != :end; a << x; Zlib.inflate(Zlib.deflate("between")); end; a }
t(:reenter) { z = Zlib::Inflate.new; z.inflate(Zlib.deflate(N)) { |c| z.inflate("x") } }
t(:signal) { 20.times { Zlib.inflate(Zlib.deflate(N)) }; :ok }

# --- files (garuby: with the IO of branch io2)
F = "#{ENV["TMPDIR"] || "/tmp"}/garuby-zlib-#{$$}.gz"
t(:file_open) { r = Zlib::GzipWriter.open(F) { |w| w.mtime = 1; w.puts "in a file", "second"; 7 }; [r, Zlib::GzipReader.open(F) { |x| [x.gets, x.read, x.path == F] }] }
t(:file_open_no) { Zlib::GzipReader.open(F + ".none") rescue [$!.class, $!.message.sub(F, "F")] }
t(:file_open_bad) { File.write(F, "not gzip at all"); Zlib::GzipReader.open(F) }
t(:file_wrap) { File.open(F, "wb") { |f| w = Zlib::GzipWriter.new(f); w << N; w.finish; f << "tail" }; File.open(F, "rb") { |f| r = Zlib::GzipReader.new(f); [r.read.b == N, r.unused, r.finish.equal?(f), f.closed?] } }
t(:file_zcat) { File.open(F, "wb") { |f| f << gz("a\nb\n") << gz("c\n") }; File.open(F, "rb") { |f| Zlib::GzipReader.zcat(f) } }
t(:file_rm) { File.delete(F) }

DROP = (ENV["DROP"] || 3000).to_i
# --- the memory of streams that nobody closed is given back
t(:drop) { DROP.times { |i| z = Zlib::Deflate.new; z << "abc"; z = Zlib::Inflate.new; z << "x\x9c".b }; :ok }
puts "done"
