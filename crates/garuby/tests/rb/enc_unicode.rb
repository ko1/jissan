# encoding: utf-8
# Grapheme clusters and unicode_normalize (enc-1, 2026-12-24).
s=["é","é","가","ㅎ가힣","ﬀ①","각","aé".b, "Ạ̊"]
%i[nfc nfd nfkc nfkd].each{|f| s.each{|x| p((x.unicode_normalize(f).then{|y| [y, y.codepoints]} rescue [$!.class,$!.message])); p((x.unicode_normalized?(f) rescue $!.class)) }}
g=["éa","👨‍👩‍👧x","🇯🇵🇺🇸🇫","\r\n\n","क्षि","각각","؀a","a‍b","👍🏽","\u{1f3f4}\u{e0067}\u{e0062}\u{e007f}", "क्‍ष", "क्̀ष","é".encode("UTF-16LE")]
g.each{|x| p x.grapheme_clusters.map(&:codepoints), x.each_grapheme_cluster.size}
r=Random.new(3); pool=[0x61,0x301,0x200d,0x1f468,0x1f1e6,0x915,0x94d,0x1100,0x1161,0x11a8,0xac00,0xac01,0xd,0xa,0x600,0x903,0x1f3fb,0x20,0xe33,0x0]
400.times{ x=Array.new(r.rand(1..6)){pool[r.rand(pool.size)]}.pack("U*"); puts x.codepoints.inspect+x.grapheme_clusters.map(&:size).inspect }
