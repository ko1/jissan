# encoding: utf-8
# String#encode: results, errors and what they know (enc-1, 2026-12-24).
def t(s,*a,**k)
  r = s.encode(*a,**k); [r, r.encoding]
rescue => e
  x = [e.class, e.message]
  x << [e.source_encoding_name, e.destination_encoding_name, e.source_encoding, e.destination_encoding, e.respond_to?(:error_char) ? e.error_char : e.error_bytes, e.respond_to?(:readagain_bytes) ? e.readagain_bytes : nil, e.respond_to?(:incomplete_input?) ? e.incomplete_input? : nil] if e.respond_to?(:source_encoding_name)
  x
end
B="\xff".b
encs=%w[UTF-8 US-ASCII ASCII-8BIT UTF-16LE ISO-8859-1 Windows-1252 UTF-32BE]
strs={u:"aé",u3:"あ",bad:"a\xffb",inc:"a\xe3\x81",fol:"\xe3a", as:"abc", emo:"😀",bin:"a\xff".b,  l: "\xe9".dup.force_encoding("ISO-8859-1"), ue:"é".encode("UTF-16LE"), usb: "\xff".dup.force_encoding("US-ASCII"), u16b: "\x00\xd8a".dup.force_encoding("UTF-16LE")}
strs.each{|n,s| encs.each{|e| puts "#{n} #{e}: #{t(s,e).inspect}"}}
%w[ASCII-8BIT UTF-8 US-ASCII].each{|a| %w[UTF-8 US-ASCII ASCII-8BIT].each{|b| puts "3 #{a}->#{b} #{t("a\xffé",b,a).inspect} #{t("a\xffé",b,a,invalid: :replace).inspect} #{t("a\xffé",b,a,undef: :replace).inspect} #{t("a\xffé",b,a,invalid: :replace,undef: :replace, replace:"*").inspect}"}}
puts t("a<>&\"é","US-ASCII",xml: :text).inspect, t("a<>&\"é","US-ASCII",xml: :attr).inspect, t("a\nb\r\nc","UTF-8",universal_newline: true).inspect, t("a\nb","UTF-8",crlf_newline: true).inspect, t("a\nb",crlf_newline: true).inspect, t("é","US-ASCII",fallback: {"é"=>"e"}).inspect,t("é","US-ASCII",fallback: ->(c){c.inspect}).inspect, t("é", "nope").inspect, t("é", nil).inspect, t("a\xff").inspect, t("a\xff", invalid: :replace).inspect,t("a\xff", "UTF-8", invalid: :replace).inspect, t("é", "UTF-8","UTF-8",newline: :crlf).inspect
