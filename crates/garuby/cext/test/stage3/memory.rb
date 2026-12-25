# What is dropped is given back: each does its work N times, then 3 N times more, and may grow by no more than 24 MB in those.
# One line for each: "NAME: ok", or how much it grew.  Not for CRuby (its malloc_increase lets more pile up).  Linux: /proc/self/statm.
require_relative "stub/gem" if ENV["NOKOGIRI"]
require "nokogiri" if ENV["NOKOGIRI"]
require "etc"
require "stringio"
require "zlib"
def rss = File.binread("/proc/self/statm").split[1].to_i * 4 / 1024
def grows(name, n)
  n.times { yield }
  a = rss
  (3 * n).times { yield }
  by = rss - a
  puts "#{name}: #{by <= 24 ? "ok" : "grew by #{by} MB"}"
end
T = "abc" * 30_000
grows(:deflate, 200) { Zlib.inflate(Zlib.deflate(T)) }
grows(:deflate_open, 300) { z = Zlib::Deflate.new; z << "abc" }
grows(:gzip, 60) { io = StringIO.new(+"".b); w = Zlib::GzipWriter.new(io); w << T; w.close; Zlib::GzipReader.new(StringIO.new(io.string)).read }
grows(:inflate_error, 2000) { Zlib.inflate("no zlib") rescue 0 }
grows(:passwd, 3000) { Etc.getpwnam("root") }
if ENV["NOKOGIRI"]
  X = "<r>" + (1..3000).map { |i| "<e i='#{i}'><v>#{i * 3}</v></e>" }.join + "</r>"
  H = "<html><body>" + "<p class=a>x <b>y</b></p>" * 300 + "</body></html>"
  S = Class.new(Nokogiri::XML::SAX::Document) { def start_element(n, a) = raise(KeyError, "out") }
  grows(:xml, 80) { Nokogiri::XML(X) }
  grows(:css, 100) { Nokogiri::HTML4(H).css("b").map(&:text) }
  grows(:edit, 300) { d = Nokogiri::XML("<a><b/></a>"); 20.times { d.root.add_child("<c>t</c>") }; d.css("c").unlink; d.to_xml }
  grows(:sax, 100) { Nokogiri::XML::SAX::Parser.new(Nokogiri::XML::SAX::Document.new).parse(H) }
  grows(:sax_raise, 1000) { Nokogiri::XML::SAX::Parser.new(S.new).parse(H) rescue 0 }
  grows(:reader, 300) { Nokogiri::XML::Reader(X.byteslice(0, 3000)).each { } rescue 0 }
  grows(:xpath_error, 1000) { Nokogiri::XML("<a/>").xpath("//[") rescue 0 }
  grows(:xpath_raise, 1000) { o = Object.new; def o.f(*) = raise(KeyError, "x"); Nokogiri::XML("<a><b/></a>").xpath("//*[nokogiri:f(.)]", o) rescue 0 }
  grows(:html5, 60) { Nokogiri::HTML5(H).to_html }
  grows(:schema, 300) { Nokogiri::XML::Schema("<xs:schema xmlns:xs='http://www.w3.org/2001/XMLSchema'><xs:element name='a'/></xs:schema>").valid?(Nokogiri::XML("<a/>")) }
end
puts "done"
