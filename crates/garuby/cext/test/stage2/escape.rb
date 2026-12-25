def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "erb/escape"; require "cgi/escape"
X = ["", "abc", "<a href='x'>\"&\"</a>", "あ<", "<" * 300]
t(:erb) { X.map { |s| ERB::Escape.html_escape(s) } }
t(:erb_nonstr) { [ERB::Escape.html_escape(12), ERB::Escape.html_escape(nil), ERB::Escape.html_escape(:"a<b")] }
t(:cgi) { X.map { |s| CGI.escapeHTML(s) } }
t(:same) { s = "abc"; [ERB::Escape.html_escape(s).equal?(s), CGI.escapeHTML(s).equal?(s)] }
t(:un) { X.map { |s| CGI.unescapeHTML(CGI.escapeHTML(s)) == s } + [CGI.unescapeHTML("&lt;&#x3042;&#65;&amp;&nope;&gt")] }
t(:url) { X.first(4).map { |s| [CGI.escape(s), CGI.unescape(CGI.escape(s)) == s, CGI.escapeURIComponent(s)] } }
puts "done"
