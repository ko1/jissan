$LOAD_PATH.unshift ARGV[0]; require "enc"; E = EncT
def t(l) = ($stdout.write("#{l}: #{(begin; yield; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).inspect.b}\n"); $stdout.flush)
def s(x) = [x.b, x.encoding, x.valid_encoding?, x.length, x.ascii_only?]
A = "あい"; SJ = "a\x82\xa0".dup.force_encoding("Shift_JIS"); EU = "a\xa4\xa2".dup.force_encoding("EUC-JP"); U16 = "a\0\x42\x30".dup.force_encoding("UTF-16LE")
t("new Strings") { E.news.map { s(_1) } }
t("sprintf of UTF-8") { E.fmt(A).map { s(_1) } }
t("sprintf of ASCII") { E.fmt("abc").map { s(_1) } }
t("sprintf of BINARY") { E.fmt("\xff".b).map { s(_1) } }
t("an error's message") { begin; E.boom(A); rescue => e; s(e.message); end }
t("an error's message, ASCII") { begin; E.boom0; rescue => e; s(e.message); end }
[A, "abc", SJ, EU, U16, "\xff", "\xe3\x81", "", "\xff".b].each_with_index do |x, i|
  t("characters #{i}") { [E.index_of(x), E.range(x), E.chars(x), s(E.fill(x)), s(E.setlen(x))] }
end
t("associate") { %w[UTF-8 ASCII-8BIT US-ASCII EUC-JP UTF-16LE].map { |e| [s(E.assoc(A.dup, e)), s(E.assoc(+"ab", e))] } }
t("associate, bad index") { E.assoc_i(+"a", 1000) }
t("associate, frozen") { E.assoc("a".freeze, "EUC-JP") }
t("write through the pointer") { x = +"abc"; [x.ascii_only?, s(E.poke(x, 0xff)), s(E.poke(x, 0x41))] }
t("write, UTF-8") { x = +"あ"; [x.valid_encoding?, s(E.poke(x, 0x41))] }
t("convert, ASCII only") { s(E.conv("abc", "UTF-8", "EUC-JP")) }
t("convert to BINARY") { s(E.conv(A, "UTF-8", "ASCII-8BIT")) }
t("convert UTF-16") { s(E.conv(U16, "UTF-16LE", "UTF-8")) }
t("convert, same") { x = "abc"; E.conv(x, "UTF-8", "UTF-8").equal?(x) }
t("interned by encoding") { [E.inter("UTF-8", "UTF-8"), E.inter("UTF-8", "US-ASCII"), E.inter("UTF-8", "EUC-JP")] }
t("ids") { [A, "abc", SJ, "\xff".b].map { E.ids(_1) } }
%w[UTF-8 BINARY ASCII UTF-16BE UTF-16LE UTF-32LE EUC-JP Shift_JIS Windows-31J ISO-8859-1 GB18030 EUC-KR Big5 CESU-8].each { |n| t("info of #{n}") { E.info(n) } }
t("find") { ["utf-8", "binary", "nope", "sjis", "eucJP", "locale", "external"].map { E.find(_1) } }
t("find, no such") { E.info("nope") }
t("info of an Encoding") { [E.info(Encoding::UTF_8), E.info(Encoding::EUC_JP)] }
t("codelen") { [[0x41, "UTF-8"], [0x3042, "UTF-8"], [0x1f600, "UTF-8"], [0x3042, "UTF-16LE"], [0x1f600, "UTF-16LE"], [0x41, "US-ASCII"]].map { E.codelen(*_1) } }
t("codelen, too large") { E.codelen(0x110000, "UTF-8") }
t("index of a Symbol, Regexp, Encoding, Integer") { [:a, :あ, /a/, /あ/, Encoding::EUC_JP, 1].map { E.index_of(_1) } }
