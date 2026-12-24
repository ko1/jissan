$LOAD_PATH.unshift ARGV[0]; require "adv2"; X = Adv2; SM = ENV["ADV_SMALL"]; def sm(n) = SM ? n / 100 : n
$only = ENV["ONLY"]; $skip = (ENV["SKIP"] || "").split("|")
def t(l); return if $only && $only != l.to_s or $skip.include?(l.to_s)
  puts "@@#{l}"; $stdout.flush
  r = yield; puts "#{l}: #{r.inspect}"
rescue Exception => e; puts "#{l}: raised #{e.class}: #{e.message}"; ensure $stdout.flush; end
def e; yield; rescue Exception => x; [x.class, x.message]; end
LONG = ("0123456789" * 30).freeze
# --- String
t(:write) { s = +"abc"; h = { "abc" => 1 }; X.s_write(s, 1); [s, h[s], h["abc"], s.upcase, s.hash == "aXc".hash, s == "aXc", :"abc"] }
t(:write_dup) { [+"abcd", +LONG].map { |s| d = s.dup; c = s.clone; sub = s[1..]; f = -s; X.s_write(d, 0); X.s_write(sub, 0); r = [s[0, 4], d[0, 4], c[0, 4], sub[0, 4], f[0, 4]]; X.s_write(s, 2); r << s[0, 4] << d[0, 4] << c[0, 4] << f[0, 4] } }
t(:write_lit) { 3.times.map { s = "literal".dup; X.s_write(s, 0); s } + 3.times.map { s = +"literal long enough to be shared, perhaps, by the parser" ; X.s_write(s, 1); s[0, 5] } }
t(:write_interp) { a = "zz"; 3.times.map { s = "#{a}"; X.s_write(s, 0); [s, a] } }
t(:write_key) { s = +"kkkk"; h = { s => 1 }; X.s_write(s, 0); [h, h["kkkk"], s] }
t(:write_sym) { s = :symbol_s.to_s; X.s_write(s, 0); [s, :symbol_s, :symbol_s.to_s, :symbol_s.name] }
t(:write_ary) { a = [+"one", +"two"]; b = a.map(&:dup); X.s_write(a[0], 0); [a, b, a.join, "#{a[0]}"] }
t(:write_pinned) { s = +"abcdef"; X.s_hold(s); d = s.dup; t = s[1..3]; s2 = s + ""; X.s_write(s, 0); X.s_write(d, 1); [s, d, t, s2] }
t(:write_utf8) { s = +"あいう"; s.size; X.s_write(s, 0); [s.valid_encoding?, s.size, s.bytes] }
t(:write_ascii) { s = +"abc"; s.ascii_only?; s.size; [X.s_write(s, 0), s.ascii_only?] }
t(:write_frozen) { [e { X.s_write("lit".freeze, 0) }, e { X.s_write(:a.name, 0) }, e { X.s_modify("q".freeze) }, e { X.s_modify("é\n".freeze) }] }
t(:hold) { [+"", +"a", +"a\0b", +LONG, +(LONG * 100), +"あ" * 50, :sym.to_s, "lit"].map { |s| r = X.s_hold(s); [r[0], r[1] == s, r[1].size] } }
MUT = { shl: ->(s) { s << "more" }, cat_big: ->(s) { s << LONG * 40 }, replace: ->(s) { s.replace("rep") }, up: ->(s) { s.upcase! }, clear: ->(s) { s.clear }, slice: ->(s) { s.slice!(0, 2) }, sub: ->(s) { s.sub!(/b/, "ZZZ") }, gsub: ->(s) { s.gsub!(/./) { "#{_1}#{_1}" } }, setbyte: ->(s) { s.setbyte(0, 65) }, prepend: ->(s) { s.prepend("pre") }, insert: ->(s) { s.insert(1, "ins") }, aset: ->(s) { s[0, 1] = "WWWW" }, squeeze: ->(s) { s.squeeze! }, rev: ->(s) { s.reverse! }, tr: ->(s) { s.tr!("a", "あ") }, chomp: ->(s) { s.chop! }, enc: ->(s) { s.force_encoding("BINARY") }, times: ->(s) { s << s << s }, succ: ->(s) { s.succ! }, delete: ->(s) { s.delete!("a") }, gc: ->(s) { GC.start }, freeze: ->(s) { s.freeze } }
MUT.each { |k, f| t("reread #{k}") { [+"aabbcc", +"a" * 5000].map { |s| r = X.s_yield_reread(s, &f); [r[0] == s.b || r[0] == s, r[1], r[2], s[0, 20], r[0].sum] } } }
t(:catmany) { s = X.s_catmany(sm(30000)); [s.size, s == (0...sm(30000)).map { "#{_1}," }.join] }
t(:catself) { [X.s_catself(+"ab", 8).size, X.s_catself(+"abc" * 200, 5).sum, X.s_appself(+"xy", 6), X.s_appself(+"q" * 1000, 4).size] }
t(:setlen) { [X.s_setlen(+"abcdef", 3), X.s_setlen(+LONG, 0), X.s_setlen(+"あ", 1).then { [_1[0].bytes, _1[0].valid_encoding?] }] }
t(:setlen_bad) { [e { X.s_setlen("abc".freeze, 1) }] }
t(:setlen_dup) { s = +LONG; d = s.dup; X.s_setlen(s, 5); [s, d.size] }
t(:expand) { [X.s_expand(+"ab", 3), X.s_expand(+"ab", 5000).size, X.s_expand(+"", 0), e { X.s_expand(+"ab", -1) }, e { X.s_expand("fr".freeze, 1) }] }
t(:resize) { [X.s_resize(+"abc", 1), X.s_resize(+"abc", 6), X.s_resize(+"abc", 0), X.s_resize(+"abc", 3000)[0].sum, e { X.s_resize(+"abc", -1) }, e { X.s_resize("abc".freeze, 1) }] }
t(:static) { X.s_static }
t(:cstr) { [X.s_cstr("ok"), e { X.s_cstr("a\0b") }, e { X.s_cstr("a\0") }, e { X.s_cstr(nil) }, e { X.s_cstr(:a) }, X.s_cstr("")] }
t(:vptr) { [X.s_vptr("a\0b"), e { X.s_vptr(1) }, X.s_vptr(Class.new { def to_str = "ts" }.new), e { X.s_vptr(Class.new { def to_str = 1 }.new) }] }
t(:checkfrozen) { [e { X.s_checkfrozen("a".freeze) }, X.s_checkfrozen(+"a"), e { X.s_checkfrozen([1].freeze) }, e { X.s_checkfrozen(:a) }, e { X.s_checkfrozen(1) }, e { X.s_checkfrozen(nil) }, e { X.s_checkfrozen(Object.new.freeze).size }.first] }
t(:lock) { s = +"abc"; [e { X.s_lock(s) { s << "d" } }, e { X.s_lock(s) { s.size } }, s] }
t(:lock2) { s = +"abc"; e { X.s_lock(s) { X.s_lock(s) { 1 } } } }
t(:drop) { s = +"abcdefgh"; [X.s_drop(s, 3), s, X.s_drop(+LONG * 9, 2690), X.s_drop(+"ab", 9)] }
t(:substr) { [["あいう", 1, 1], ["abc", -2, 5], ["abc", 3, 1], ["abc", 4, 1], ["abc", 0, -1], ["", 0, 0]].map { X.s_sub(*_1) } }
t(:sops) { [X.s_ops("a,b,,", "zz"), X.s_ops("あ\n", "b"), X.s_ops(LONG, LONG).map { _1.is_a?(String) ? _1.size : _1 }] }
NUMS = ["12", " 12", "12 ", "1_2", "1__2", "0x1f", "0b11", "0o17", "017", "z", "", "-5", "- 5", "+7", "12abc", "9" * 40, "-" + "f" * 30, "0x", "1.5", "_1", "1_"]
[0, 2, 8, 10, 16, 36, -8].each { |b| t("inum #{b}") { NUMS.map { |s| [e { X.s_num(s, b, true) }, X.s_num(s, b, false)] } } }
t(:inum_nul) { [e { X.s_num2("1\0002", 10, true) }, X.s_num2("1\0002", 10, false), e { X.s_num("1", 99, true) }, e { X.s_num("1", 1, true) }] }
t(:dbl) { ["1.5", " 1.5 ", "1e3", "1.", ".5", "1_0.5", "1e", "x", "", "1.5x", "0x1p3", "Infinity", "NaN", "1e400", "-0", "1__0", "4.9e-324", "0.1" + "0" * 80 + "1"].map { |s| [e { X.s_dbl(s, true) }, X.s_dbl(s, false), e { X.s_cdbl(s, false) }] } }
t(:format) { [X.s_format("%05d|%s|%-5s|%x", 3, :a, "b", 255), e { X.s_format("%d") }, e { X.s_format("%d", "x") }, X.s_format("%<a>d", { a: 1 })] }
t(:catf) { [X.s_catf(+"s", [1]), e { X.s_catf("fr".freeze, 1) }] }
t(:tmp) { X.s_tmp }
t(:buf) { X.s_buf("mid") }
t(:sfreeze) { [X.s_freeze(+"a"), X.s_freeze("a".freeze), X.s_freeze(1), X.s_freeze([])] }
t(:neglen) { e { X.s_neglen(-1) } }
t(:sbig) { X.s_big(8_000_000) }
t(:enc) { ["abc", "aあ😀", "a\xffb", "", "\xe3\x81"].map { X.s_enc(_1) } }
t(:cpbad) { [e { X.s_codepoint_bad("\xff") }, X.s_codepoint_bad("é"), e { X.s_codepoint_bad("") }] }
t(:symptr) { [X.s_symptr(:abc), X.s_symptr(:"あ b"), X.s_symptr(:+), X.s_symptr(:"")] }
t(:interned) { X.s_interned(+"in tern") }
# --- Array
t(:aops) { [[1, 2, 3], [2], [], [nil, "s", 2, [4]]].map { |a| [X.a_ops(a), a] } }
t(:astore) { [X.a_store([1], 3, 9), X.a_store([1, 2], -1, 9), e { X.a_store([1], -2, 9) }, e { X.a_store([1].freeze, 0, 9) }, e { X.a_store([], 1 << 62, 0) }] }
t(:acatself) { [X.a_catself([1, "a"]), X.a_catself([]), X.a_catself((1..50).to_a).size] }
13.times { |i| t("amut #{i}") { [X.a_mut([1, 2, 1], i), e { X.a_mut([1, 2].freeze, i) }, e { X.a_mut([].freeze, i) }] } }
t(:amut_dup) { a = (1..40).to_a; b = a.dup; c = a[5..]; X.a_store(a, 6, :x); X.a_mut(b, 2); [b[5], c[1], a[6], b.size] }
t(:aptr) { a = Array.new(2000) { |i| i.odd? ? "s#{i}" : i }; [X.a_ptr(a) == a, X.a_ptr([]), X.a_ptr([nil])] }
t(:abig) { X.a_big(sm(60000)) }
t(:agrow) { a = [1, 2]; [X.a_grow(a, 50) { |x| a << x + 1; a.shift if x == 7 }, a.size, X.a_grow(b = [1, 2, 3, 4], 9) { b.pop }] }
t(:anewfrom) { [X.a_new_from, X.a_new_from(1, nil), X.a_new_from(*0..200).size] }
t(:atypes) { [nil, 1, [1], { a: 1 }, 1..2, "s", Struct.new(:a).new(1)].map { X.a_types(_1) } }
t(:atypes_bad) { o = Class.new { def to_ary = 1; def to_a = 2 }.new; [e { X.a_types(o) }.first] }
t(:asplat) { [X.a_splat([1, 2]) { |a, b| [b, a] }, X.a_splat([]) { |a| a }] }
t(:aaref) { a = [1, 2, 3]; [X.a_aref(a, 1), X.a_aref(a, 1, 5), X.a_aref(a, 0..1), X.a_aref(a, -9), e { X.a_aref(a, "x") }, e { X.a_aref(a) }] }
# --- Hash
t(:heach) { [X.h_each({ a: 1, b: 2, c: 3 }) { |k, v| k == :b ? :stop : 0 }, X.h_each({ a: 1, b: 2, c: 3 }) { |k, v| k != :b ? :del : 0 }, X.h_each({}) { 1 }, X.h_each({ "s" => [1] }) { :del }] }
t(:heach_add) { h = { a: 1 }; [e { X.h_each(h) { h[:new] = 1 } }, h, e { X.h_each(h) { h[:a] = 5 } }, (h[:z] = 1)] }
t(:heach_del) { h = (1..30).to_h { [_1, _1] }; [X.h_each(h) { |k, _| h.delete(k + 1); 0 }[0].size, h.keys] }
t(:heach_clear) { h = { a: 1, b: 2 }; [e { X.h_each(h) { h.clear; 0 } }, h] }
t(:heach_rehash) { h = { a: 1, b: 2 }; [e { X.h_each(h) { h.rehash; 0 } }, h] }
t(:heach_nest) { h = { a: 1, b: 2 }; X.h_each(h) { X.h_each(h) { |k, _| k == :a ? :stop : 0 }; 0 } }
t(:heach_big_del) { h = (1..(SM ? 50 : 500)).to_h { ["k#{_1}", _1] }; X.h_each(h) { |k, v| GC.start if v % 100 == 0; v.even? ? :del : 0 }; [h.size, h["k3"], h["k4"], (h["zz"] = 1), h.size] }
t(:heach_break) { h = { a: 1, b: 2 }; [X.h_each(h) { break 7 }, (h[:c] = 1), h] }
t(:heach_frozen) { e { X.h_each({ a: 1 }.freeze) { :del } } }
t(:hops) { h = Hash.new { |_, k| [:dp, k] }; h[1] = nil; h["s"] = 2; [X.h_ops(h, 1), X.h_ops(h, "s"), X.h_ops(h, :none), X.h_ops(Hash.new(5), 5), X.h_ops({ 1.0 => 2, 2**70 => 3 }, 2**70)] }
t(:hset) { k = +"key"; h = X.h_set({}, k, 1); [h.keys[0].frozen?, h.keys[0].equal?(k), k.frozen?, X.h_set({ a: 1 }, :a, 2), e { X.h_set({}.freeze, 1, 1) }] }
t(:hset_id) { h = {}.compare_by_identity; X.h_set(h, "a", 1); X.h_set(h, "a".dup, 2); h.size }
6.times { |i| t("hmut #{i}") { [e { X.h_mut({ 1 => 2, 3 => 4 }, i) }, e { X.h_mut({ 1 => 2 }.freeze, i) }, e { X.h_mut({}, i)[:zork] }] } }
t(:hconv) { [[nil], [[]], [{ a: 1 }], [[[1, 2]]], [1], [Class.new { def to_hash = { z: 1 } }.new]].map { |a| e { X.h_conv(*a) } } }
t(:hbig) { X.h_big(sm(30000)) }
# --- Struct
t(:stdef) { X.st_def.then { |a| [a[0].to_a, *a[1..-2]] } }
t(:stnamed) { X.st_named(7) }
t(:sttop) { [X.st_top, AdvTop.new(5).x] }
t(:staref) { s = Struct.new(:a, :b).new(1, 2); [X.st_aref(s, 0), X.st_aref(s, -1), X.st_aref(s, :b), X.st_aref(s, "a"), e { X.st_aref(s, 2) }, e { X.st_aref(s, -3) }, e { X.st_aref(s, :z) }, e { X.st_aref(s, "z") }, X.st_aref(s, 1.5), e { X.st_aref(s, nil) }] }
t(:staset) { s = Struct.new(:a, :b).new(1, 2); [X.st_aset(s, :b, 5).to_a, e { X.st_aset(s, 5, 5) }, e { X.st_aset(s.dup.freeze, 0, 1) }.first, X.st_getm(s, :a), e { X.st_getm(s, :q) }.first] }
t(:stnew_err) { e { X::Pt.new(1, 2, 3) } }
# --- Symbol
t(:yid) { ["abc", "a b", "@iv", "@@cv", "$gv", "Const", "x=", "x?", "あ", "+", "a" * 500, "[]", "", "0a", "nil"].map { |s| X.y_id(s).then { |r| r.map { _1.is_a?(String) || _1.is_a?(Symbol) ? _1[0, 12] : _1 } } } }
t(:yid_bad) { [e { X.y_toid(1) }, e { X.y_toid(nil) }, X.y_toid(:a), X.y_toid("b"), X.y_toid(Class.new { def to_str = "conv" }.new)] }
t(:ycheck) { [X.y_check("puts"), X.y_check(:puts), X.y_check("never_seen_#{"xyz" * 3}"), e { X.y_check(5) }] }
t(:yops) { X.y_ops }
t(:ydyn) { [X.y_dyn(sm(2500)).map(&:to_s), :dyn_sym_7.to_proc.class] }
# --- numbers
VALS = [0, 1, -1, 127, 128, 255, 256, 32767, 32768, -32768, -32769, 65535, 65536, 2**31 - 1, 2**31, -2**31, -2**31 - 1, 2**32 - 1, 2**32, -2**32, 2**62 - 1, 2**62, -2**62, -2**62 - 1, 2**63 - 1, 2**63, -2**63, -2**63 - 1, 2**64 - 1, 2**64, -2**64, 2**100, 1.9, -1.9, 0.0, -0.5, 1e10, 2.0**31, 2.0**62, 2.0**63, 2.0**64, -2.0**63, 1e300, Float::NAN, Float::INFINITY, nil, true, false, "5", :a, [], Rational(7, 2)]
%i[n_int n_uint n_long n_ulong n_ll n_ull n_short n_ushort n_dbl n_size].each { |m| VALS.each_slice(13).with_index { |vs, i| t("#{m} #{i}") { vs.map { |v| e { X.send(m, v) } } } } }
t(:n_chr) { ["abc", "", 65, 300, -1, nil].map { |v| e { X.n_chr(v) } } }
t(:n_toint_obj) { a = Class.new { def to_int = 9 }.new; b = Class.new { def to_int = "x" }.new; c = Class.new { def to_i = 9 }.new; [a, b, c].map { |o| [:n_long, :n_int, :n_toint, :n_ull, :n_conv].map { |m| r = e { X.send(m, o) }; r.is_a?(Array) ? r[0] : r } } }
t(:n_conv) { [1, 1.9, "12", "0x1f", "x", nil, [], 2**70, Float::NAN, " 7 ", "1_000"].map { |v| [e { X.n_conv(v) }, e { X.n_float(v) }, X.n_string(v)] } }
t(:n_ctypes) { X.n_ctypes(1, 2**62, 1.5, 1e300, 0.0, :a, :"a b", nil, true, false, "s", [], {}, Object, Kernel, Object.new, 1..2, /a/, Struct.new(:a).new(1), 1r, 1i, proc {}, $stderr, Class.new.new, Exception.new, method(:p)) }
t(:n_lims) { X.n_lims }
PK = { ms_lsw: 0x01 | 0x10, ms_be: 0x01 | 0x10, ls_le: 0x02 | 0x20, ls_be: 0x02 | 0x10, native: 0x02 | 0x40, ls2c: 0x02 | 0x20 | 0x80, ms2c: 0x01 | 0x10 | 0x80 }
PK.each { |k, fl| t("pack #{k}") { [0, 1, -1, 255, 256, -256, 0x123456789abcdef0, -0x123456789abcdef0, 2**70 + 5, -2**70 - 5, 2**64, -2**64, 2**128 - 1].map { |n| [[1, 8, 0], [4, 2, 0], [2, 8, 0], [1, 1, 0], [3, 4, 0], [2, 4, 3]].map { |c, s, nails| X.n_pack(n, c, s, nails, fl) } } } }
t(:absint) { [0, 1, -1, 255, 256, 2**64, -2**64, 2**100 - 1].map { X.n_absint(_1) } }
t(:nbig) { [2**70, -2**70, 2**64, 10**50, -(3**99)].map { X.n_big(_1) } }
t(:nbig2) { [2**62, 2**63 - 1, 2**63, -2**63, -2**63 - 1, 2**64 - 1, 2**64].map { |v| [e { X.n_big2ll(v) }, e { X.n_big2ull(v) }] } }
t(:npow) { [X.n_pow(3, 40), X.n_pow(-2, 63), X.n_pow(2, 200), X.n_pow(0, 0), X.n_pow(-1, 5)] }
t(:nrat) { [X.n_rat(6, 4), X.n_rat(-3, 9), e { X.n_rat(1, 0) }] }
t(:ncmpint) { [[1, 1, 2], [0, 1, 2], [-5, 1, 2], [2**70, 1, 2], [-2**70, 1, 2], [nil, 1, "x"], [1.5, 1, 2]].map { |a| e { X.n_cmpint(*a) } } }
t(:ncmperr) { [e { X.n_cmperr(1, "x") }, e { X.n_cmperr("a", nil) }, e { X.n_cmperr([], 1.5) }, e { X.n_cmperr(Object, :s) }, e { X.n_div }] }
# --- Range
t(:rvals) { [1..2, 1...2, (1..), (..3), (nil..nil), "a".."b", 1, nil, [1, 2], (1..10).step(2), 1.step(9, 3), Class.new { def begin = 1; def end = 4; def exclude_end? = true }.new].map { |v| e { X.r_vals(v) } } }
[0, 1, 2].each { |er| t("rbeg #{er}") { [0..3, 1...3, 5..9, 6..7, -3..-1, -9..2, 3..1, (2..), (..-2), 5..5, 1.5..3.2, "a".."b", 7].map { |r| e { X.r_beg(r, 5, er) } } } }
t(:rnew) { [X.r_new(1, 2, true), X.r_new(nil, nil, false), e { X.r_new(1, "a", false) }, X.r_new(1, 2, false).frozen?] }
# --- ivars, constants, classes
t(:iall) { [Object.new, +"str", [1], { a: 1 }, Class.new, Struct.new(:q).new(1)].map { |o| r = X.i_all(o); r << o.instance_variables << o.instance_variable_get(:@two) } }
t(:iforeach) { o = Object.new; o.instance_variable_set(:@a, 1); o.instance_variable_set(:@b, "x"); s = +"s"; s.instance_variable_set(:@z, 5); [X.i_foreach(o), X.i_foreach(s), X.i_foreach(Object.new)] }
t(:iset) { [X.i_set(Object.new, 5), e { X.i_set(Object.new.freeze, 5) }.first, e { X.i_set(1, 5) }, e { X.i_set(:a, 5) }, e { X.i_set("a".freeze, 5) }] }
t(:icopy) { a = +"a"; a.instance_variable_set(:@g, 7); b = X.i_copy(+"b", a); b.instance_variables }
t(:cvar) { k = Class.new; [X.c_cvar(k), k.class_variables, k.class_variable_get(:@@cv), e { X.c_cvget(String) }] }
t(:const) { k = Class.new; [X.c_const(k), k.constants.sort] }
t(:crem) { k = Class.new; [X.c_rem(k), k.constants] }
module Nest; IN = 1; class Kid; end; end
t(:cget) { [e { X.c_cget(Nest, :Zork) }, e { X.c_cget(Object, :Zork) }, X.c_cget(Nest, :IN), X.c_cget(Nest::Kid, :String), e { X.c_cget_at(Nest, :String) }, e { X.c_cget_from(Nest::Kid, :String) }, e { X.c_cget_at(Nest, :lower) }, e { X.c_cget_from(Nest, :IN) }] }
t(:cset) { k = Module.new; c = Class.new; Object.const_set(:NM, k); X.c_cset(k, :Named, c); [c.name, e { X.c_cset(k, :lower, 1) }, e { X.c_cset(k.freeze, :Up, 1) }.first] }
t(:cconst_missing) { k = Class.new { def self.const_missing(n) = [:cm, n] }; X.c_cget(k, :Whatever) }
t(:cpath) { [X.c_path("Nest::Kid"), X.c_path2("Nest"), e { X.c_path("Nest::Nope") }, e { X.c_path("nest") }, e { X.c_path("") }, e { X.c_path("Nest::IN") }, e { X.c_path("::String") }] }
t(:cnames) { [X.c_names(String), X.c_names(Nest::Kid), X.c_names(Class.new)[0], X.c_names(Class.new(String)).values_at(0, 3), X.c_names(Kernel)] }
t(:cobj) { ["s", 1, nil, :a, 1.5, [1], Nest, 2**80, true, 1..2].map { |o| X.c_obj(o) } }
t(:cobj_sing) { o = Object.new; def o.inspect = "OO"; def o.to_s = "TS"; def o.x = 1; X.c_obj(o) }
t(:cobj_to_s) { X.c_obj(Class.new { def to_s = 5; def inspect = "I" }.new)[6].sub(/0x\h+/, "") }
t(:cdef) { [X.c_defcls(Object), e { X.c_defcls(String) }, e { X.c_defcls2("Koko", String) }, X.c_defcls2("Koko", String).name, e { X.c_defcls2("Koko", Array) }, e { X.c_defmod("String") }, X.c_defmod("AdvModX"), e { X.c_defcls2("s_write", 1) }.first, e { X.c_defcls2("Bad", 1) }] }
t(:cdef_inherited) { k = Class.new { def self.inherited(c) = ($inh ||= []) << c.name; }; X.c_defcls2("Inh", k); $inh }
t(:cnew) { [X.c_newcls(String), e { X.c_newcls(Class) }, e { X.c_newcls(5) }, e { X.c_newcls(Object.new.singleton_class) }.first] }
t(:cdup) { a = "s".freeze; [X.c_dup(a).map(&:frozen?), X.c_dup(1), X.c_dup(nil), X.c_dup(:a), X.c_dup([1, [2]])] }
t(:ckind) { [X.c_kind(1, Integer), X.c_kind(1, Comparable), e { X.c_kind(1, 5) }, X.c_inh(String, Object), X.c_inh(Object, String), X.c_inh(String, Array), e { X.c_inh(String, 1) }] }
t(:cchecktype) { [["s", 5], ["s", 7], [1, 0x15], [nil, 5], [:a, 5], [1.5, 7], [Object.new, 5], [[], 8], [String, 5], [true, 5], [false, 7]].map { |v, ty| e { X.c_checktype(v, ty) } } }
t(:cconvert) { [e { X.c_convert(1, 5, "String", "to_str") }, X.c_convert(1, 5, "String", "to_s"), e { X.c_convert(nil, 7, "Array", "to_ary") }, e { X.c_convert(Class.new { def self.name = "Nm"; def to_ary = 1 }.new, 7, "Array", "to_ary") }.last.gsub(/#<Class.*?>/, "K"), X.c_checkconvert(1, 5, "String", "to_str"), X.c_checkconvert("a", 5, "String", "to_str"), e { X.c_checkconvert(Class.new { def to_ary = 1 }.new, 7, "Array", "to_ary") }.first] }
t(:cextend) { m = Module.new { def exm = :em }; [X.c_extend(+"s", m).exm, e { X.c_extend("f".freeze, m) }, e { X.c_extend(1, m) }.first] }
t(:cinc) { k = Class.new { def z = [:k] }; m = Module.new { def z = [:m] }; q = Module.new { def z = [:q] + super }; X.c_inc(k, m, q); [k.new.z, k.ancestors.size, k.include?(m), e { X.c_inc(k, String) }] }
t(:calloc) { [X.c_alloc(String), X.c_alloc(Array), X.c_alloc(Hash), e { X.c_alloc(Integer) }, e { X.c_alloc(Symbol) }, e { X.c_alloc(Class) }.class, e { X.c_alloc(Object.new.singleton_class) }.first] }
t(:ccallinit) { k = Class.new { attr_reader :v; private def initialize(*a, **kw, &b) = @v = [a, kw, b&.call] }; [X.c_callinit(k, 1, 2).v, X.c_callinit(k, 1, { z: 1 }).v, X.c_callinit(k) { :blk }.v, X.c_callinit_kw(k, 1, { z: 1 }).v] }
t(:cobjid) { [Object.new, 1, nil, :a, "s", 2**70, String].map { X.c_objid(_1) } }
t(:canyto) { [X.c_anyto("s"), X.c_anyto(1), X.c_anyto(nil), X.c_anyto(Nest)].map { _1.sub(/0x\h+/, "") } }
# --- procs, methods
t(:pnew) { p = X.p_new; [p.call(1, 2), p.call, p.arity, p.lambda?, p.parameters, [5].map(&p), p.(3) { 1 }, p.curry.class, e { Object.new.instance_exec(9, &p) }] }
t(:pdefine) { p = X.p_new; k = Class.new { define_method(:dm, &p) }; [k.new.dm(1), k.new.dm(1, 2), k.instance_method(:dm).arity, e { k.new.dm }] }
t(:pinfo) { [proc {}, proc { |a| }, proc { |a, b = 1| }, lambda { |a, *b| }, proc { |a:| }, lambda { |x, k:| }, :up.to_proc, method(:p).to_proc, proc { |*| }, proc { || }].map { X.p_info(_1) } }
t(:pcall) { [X.p_call(proc { |a, b| [a, b] }, [1, 2]), X.p_call(->(a, b) { b }, [1, 2]), e { X.p_call(->(a) { a }, [1, 2]) }, X.p_call(proc { |a, b| [a, b] }, [[1, 2]]), X.p_callb(proc { |a, &b| b.call(a) }, proc { _1 * 2 }, 4), X.p_callb(proc { |&b| b }, nil)] }
t(:pmethod) { [X.p_method("abc", :sub)[1], X.p_method([], "push")[1], X.p_method(5, :+)[0].call(3), e { X.p_method(5, :nope) }] }
t(:pbound) { [X.p_bound(String, :sub), X.p_bound(String, :puts), X.p_bound(String, :nope), X.p_bound(Object, :initialize)] }
t(:papply) { [X.p_apply([3, 1], :push, [4, 5]), X.p_apply("a", :+, ["b"])] }
t(:peach) { r = []; [X.p_each([1, 2]) { r << _1 }, r] }
# --- sprintf
[nil, 1, "str", "あい\n", :sym, [1, "a"], { a: 1 }, 1.5, String, 2**70, "q\"\\", ""].each { |v| t("fall #{v.inspect}") { X.f_all(v) } }
t(:fall_obj) { X.f_all(Class.new { def to_s = "TO_S"; def inspect = "INSP" }.new) }
t(:fall_raise) { X.f_all(Class.new { def to_s = raise("in to_s"); def inspect = "INSP" }.new) }
t(:fc) { X.f_c }
t(:flong) { X.f_long }
t(:fraise) { [e { X.f_raise("va\nl") }, e { X.f_raise(nil) }, e { X.f_name }] }
class Cap; def initialize = @b = []; def write(*a) = (@b.concat(a); 1); def take = @b.join.tap { @b = [] }; def flush = self; def puts(*a) = write(*a.map { "#{_1}\n" }); end
t(:fwarn) { o = $stderr; $stderr = c = Cap.new; r = []; begin; [false, true, nil].each { |v| $VERBOSE = v; X.f_warn("w"); r << c.take }; ensure $stderr = o; $VERBOSE = false; end; r.map { _1.gsub(/^.*?adv2/, "adv2") } }
# --- misc
t(:rec) { a = [1, [2, 3], "x"]; a << a; a[1] << a << a[1]; [X.g_rec(a), X.g_rec([]), X.g_rec([[[[5]]]])] }
t(:recp) { [X.g_recp([1], [2]), X.g_recp(1, 2)] }
t(:recraise) { a = [1]; 3.times.map { e { X.g_recraise(a) } } }
t(:during) { X.g_during }
t(:st) { X.t_st }
t(:mtime) { X.m_time(Time.at(12, 345678, :usec)) }
t(:mtimeint) { [X.m_timeint(1), X.m_timeint(1.25), X.m_timeint(3r / 2), e { X.m_timeint(-1) }, e { X.m_timeint("x") }, e { X.m_timeint(nil) }] }
t(:mreg) { [X.m_reg("b(.)", "aBcd"), X.m_reg("q", "z")] }
t(:mreg_bad) { e { X.m_reg("(", "z") }.first }
t(:mgv) { [X.m_gv(5), $adv_gv, $adv_gv2] }
t(:mreq) { [X.m_req("set"), e { X.m_req("no/such/file") }] }
t(:mexit) { begin; X.m_exit(4); rescue SystemExit; [$!.status, $!.message, $!.success?]; end }
t(:msys) { [2, 13, 17, 22, 9999].map { |n| [e { X.m_syserr(n, nil) }, e { X.m_syserr(n, "file.x") }] } }
t(:mfrozen) { [e { X.m_frozenerr("s") }, e { X.m_frozenerr([1]) }, e { X.m_frozenerr2("s") }, (begin; X.m_frozenerr(:recv); rescue FrozenError; $!.receiver; end)] }
t(:mnotimp) { e { X.m_notimp } }
t(:mexc) { [e { X.m_excraise(IndexError.new("i")) }, e { X.m_excraise(IndexError) }, e { X.m_excraise("str") }, e { X.m_excraise(nil) }] }
t(:munex) { [1, nil, "s", :a, true, 1.5, Object.new].map { |v| e { X.m_unexpected(v) } } }
t(:mout) { e { X.m_outofint } }
t(:mscan) { X.m_scan }
t(:malloc) { [X.m_alloc, e { X.m_allocbad }] }
t(:marsh) { [X.c_marshal([1, "a", { b: 2.5 }])] }
puts "done"
