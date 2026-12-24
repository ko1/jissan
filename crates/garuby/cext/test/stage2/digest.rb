def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "digest"
S = ["", "a", "abc", "x" * 1000]
[:MD5, :SHA1, :SHA256, :SHA384, :SHA512, :RMD160].each { |k| t(k) { c = Digest.const_get(k); [S.map { |s| c.hexdigest(s) }, c.new.digest_length, c.new.block_length, c.base64digest("abc")] } }
t(:incr) { d = Digest::SHA256.new; d << "a" << "bc"; e = d.dup; e << "d"; [d.hexdigest, e.hexdigest, d.hexdigest!, d.hexdigest] }
t(:eq) { [Digest::MD5.new.update("a") == Digest::MD5.hexdigest("a"), Digest::MD5.new.inspect] }
t(:sub) { Class.new(Digest::SHA256) { def x = hexdigest("q") }.new.x }
t(:bad) { Digest::Base.new }
t(:many) { 2000.times.map { |i| Digest::MD5.hexdigest(i.to_s)[0] }.tally.sort }
puts "done"
