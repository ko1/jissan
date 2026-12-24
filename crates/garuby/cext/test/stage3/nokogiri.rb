def t(label)
  r = yield
  r = [r.bytesize, r.sum] if r.is_a?(String) && r.bytesize > 600
  puts "#{label}: #{r.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require_relative "stub/gem"
require "nokogiri"
require "stringio"
include Nokogiri
%i[XML HTML4 HTML5 XSLT Slop].each { |m| define_method(m) { |*a, **k, &b| Nokogiri.send(m, *a, **k, &b) } }

X = <<~XML
  <?xml version="1.0" encoding="UTF-8"?>
  <!DOCTYPE shop [ <!ENTITY co "Company &amp; Sons"> <!ELEMENT shop ANY> <!ATTLIST item id ID #REQUIRED k (a|b) "a"> <!NOTATION gif SYSTEM "gif"> ]>
  <?go now="1"?>
  <shop xmlns:x="urn:x" name="S">
    <!-- a comment -->
    <item id="i1" x:price="10">Pen &amp; ink</item>
    <item id="i2" x:price="25"><b>Bo</b>ok<![CDATA[ <raw> & ]]></item>
    <x:item id="i3">日本語 &co;</x:item>
    <empty/>
  </shop>
XML
H = <<~HTML
  <!DOCTYPE html><html lang="en"><head><title>T &amp; t</title><meta charset="utf-8"><script>if (a < b) { x("</p>"); }</script></head>
  <body class="main wide"><div id="top"><p class="a b">One<br>two<p class="b">Three <a href="/x?a=1&amp;b=2" title="q">link</a>
  <ul><li>1<li class="on">2<li>3</ul><table><tr><td>c1<td>c2</table><img src=a.png alt='it"s'><input type="checkbox" checked disabled></div>
  <p>unclosed <b>bold <i>both</b> italic</i> &nbsp;&copy; &euro; café</p></body></html>
HTML
def xd(s = X, &b) = XML(s, &b)
def hd = HTML4(H)

# --- versions
t(:version) { v = VERSION_INFO; [v["nokogiri"], v["libxml"], v["libxslt"], v["other_libraries"], VersionInfo.instance.warnings, LIBXML_MEMORY_MANAGEMENT] }
t(:uses) { [Nokogiri.uses_libxml?, Nokogiri.uses_libxml?(">= 2.9"), Nokogiri.uses_gumbo?, Nokogiri.jruby?] }

# --- XML
t(:xml) { d = xd; [d.class, d.version, d.encoding, d.root.name, d.errors, d.children.map(&:class)] }
t(:xml_s) { xd.to_xml }
t(:xml_s2) { xd.root.to_s }
t(:xml_indent) { XML("<a><b><c/></b><d>t</d></a>").to_xml(indent: 4) }
t(:xml_indent2) { XML("<a><b><c/></b></a>").to_xml(indent: 1, indent_text: "\t") }
t(:xml_save) { d = XML("<a><b/></a>"); [d.to_xml(save_with: 0), d.root.to_xml(save_with: XML::Node::SaveOptions::NO_DECLARATION), d.to_xml(save_with: XML::Node::SaveOptions::NO_EMPTY_TAGS)] }
t(:xml_enc) { d = XML("<a>café あ</a>"); s = d.to_xml(encoding: "ISO-8859-1"); [s, s.encoding, d.to_xml(encoding: "UTF-16").encoding, d.to_xml(encoding: "US-ASCII")] }
t(:xml_enc_bad) { XML("<a/>").to_xml(encoding: "nope") }
t(:xpath) { d = xd; [d.xpath("//item").size, d.xpath("//item/@id").map(&:value), d.at_xpath("//item[2]").text, d.xpath("count(//item)"), d.xpath("string(//item[1])"), d.xpath("1 = 1"), d.xpath("//none").to_a] }
t(:xpath_ns) { d = xd; [d.xpath("//x:item").map(&:text), d.xpath("//y:item", "y" => "urn:x").size, d.xpath("//item/@x:price").map(&:to_s), d.root.namespaces, d.collect_namespaces] }
t(:xpath_var) { xd.xpath("//item[@id=$i]", nil, { "i" => "i2" }).map { |n| n["id"] } }
t(:xpath_bad) { xd.xpath("//[") }
t(:xpath_bad2) { xd.xpath("//z:item") }
t(:xpath_bad3) { xd.xpath("nofunc(1)") }
class Fn
  def big(set, n) = set.find_all { |a| a["price"].to_i > n }
  def up(s) = s.map(&:text).join("|").upcase
  def yes = true
  def num(x) = x * 2
  def nul(*) = nil
  def bad(*) = raise(KeyError, "in xpath")
  def arr(s) = s.to_a.reverse
  def strs(*) = %w[a b]
  def obj(*) = Object.new
end
t(:xpath_fn) { d = xd; [d.xpath("//item[nokogiri:big(., 12)]", Fn.new).size, d.xpath("nokogiri:up(//item)", Fn.new), d.xpath("nokogiri:yes()", Fn.new), d.xpath("nokogiri:num(4)", Fn.new), d.xpath("nokogiri:arr(//item)", Fn.new).map { |n| n["id"] }] }
t(:xpath_fn_nil) { xd.xpath("nokogiri:nul()", Fn.new) }
t(:xpath_fn_raise) { xd.xpath("nokogiri:bad()", Fn.new) }
t(:xpath_fn_after) { d = xd; (d.xpath("//item[nokogiri:bad(.)]", Fn.new) rescue 0); d.xpath("//item").size }
t(:xpath_fn_strs) { xd.xpath("nokogiri:strs()", Fn.new).map(&:to_s) }
t(:xpath_fn_obj) { xd.xpath("nokogiri:obj()", Fn.new) }
t(:xpath_fn_throw) { o = Object.new; def o.out(*) = throw(:o, 8); catch(:o) { xd.xpath("nokogiri:out()", o) } }
t(:xpath_fn_nest) { d = xd; o = Object.new; o.define_singleton_method(:n) { |s| d.xpath("//item").size + s.first.xpath("..").size }; d.xpath("nokogiri:n(//item)", o) }
t(:xpath_fn_gc) { d = xd; o = Object.new; def o.g(s) = (GC.start; Array.new(50) { "x" * 50 }; s); d.xpath("//*[nokogiri:g(.)]", o).size }
t(:css) { d = xd; [d.css("item").size, d.css("item#i2 b").text, d.css("shop > item:nth-child(3)").size, d.css("x|item").size, d.css("item[id^=i]").size, d.at_css("empty").name] }
t(:css_bad) { xd.css("a[") }
t(:css_sel) { CSS.xpath_for("div.a > p#b:first-child, a[href$='.png']:not(.x) ~ b") }
t(:node) { n = xd.at_xpath("//item"); [n.name, n.text, n.path, n.line, n.css_path, n.type, n.element?, n.attributes.keys, n.keys, n.values, n["id"], n["zip"], n.key?("id"), n.parent.name, n.node_type] }
t(:kinds) { d = xd; d.traverse.nil? rescue a = []; d.traverse { |n| (a ||= []) << n.class.name.split("::").last }; a.tally }
t(:siblings) { n = xd.at_xpath("//item[2]"); [n.next.class, n.next_element.name, n.previous_element["id"], n.next_sibling.text?, n.ancestors.map(&:name), n.children.map(&:class), n.element_children.size, n.first_element_child.name, n.last_element_child.name] }
t(:attrs) { n = xd.at_xpath("//item"); a = n.attribute_nodes; [a.map { |x| [x.name, x.value, x.namespace&.prefix, x.namespace&.href] }, n.attribute_with_ns("price", "urn:x").value, n.attribute("id").to_s, a[0].content] }
t(:set_attr) { d = XML("<a/>"); r = d.root; r["x"] = "1 & <2>"; r["y"] = 5; r.set_attribute("z", "\"q\""); r.delete("y"); r.remove_attribute("no"); [r["x"], d.root.to_xml, (r["k"] = nil)] }
t(:set_attr_type) { XML("<a/>").root["x"] = Object }
t(:rename) { d = xd; n = d.at_xpath("//item"); n.name = "thing"; n.at_xpath("@id").name = "ident"; [n.to_s, d.css("thing").size] }
t(:content) { d = XML("<a>x<b/>y</a>"); a = d.root; a.content = "p & <q>"; r = a.to_s; a.children = "<z>1</z>w"; [r, a.to_s, a.inner_html, a.inner_text, a.text] }
t(:add) do
  d = XML("<a><b/></a>")
  b = d.at("b")
  c = d.create_element("c", "text", k: "v")
  b.add_child(c)
  b.add_next_sibling("<n1/><n2/>")
  b.add_previous_sibling(XML::Comment.new(d, " note "))
  b << XML::Text.new("t & t", d) << XML::CDATA.new(d, "<cd>")
  b.before("<bef/>").after("<aft/>")
  d.root.prepend_child("<first/>")
  d.root.to_xml
end
t(:move) { d = XML("<a><b>1</b><c>2</c></a>"); d.at("c").add_child(d.at("b")); d.root.to_s }
t(:move_doc) { d = XML("<a/>"); e = XML("<z><y w='1'>t</y></z>"); y = e.at("y"); d.root << y; [d.root.to_s, e.root.to_s, y.document.equal?(d), y["w"]] }
t(:unlink) { d = xd; n = d.at_xpath("//item"); n.unlink; [n.parent, d.css("item").size, n.to_s, n.document.equal?(d), n.text] }
t(:replace) { d = XML("<a><b/><c/></a>"); x = d.at("b").replace("<n>1</n>two"); d.at("c").swap("<s/>"); [x.class, d.root.to_s] }
t(:wrap) { d = XML("<a><b/><b/></a>"); d.css("b").wrap("<w/>"); d.at("b").wrap("<v k='1'/>"); d.root.to_s }
t(:text_merge) { d = XML("<a>x</a>"); d.root.add_child(XML::Text.new("y", d)); t = d.root.children; [t.size, d.root.text] }
t(:add_self) { d = XML("<a><b/></a>"); d.at("b").add_child(d.root) }
t(:add_root2) { d = XML("<a/>"); d.add_child(d.create_element("b")) }
t(:add_type) { XML("<a/>").root.add_child(5) }
t(:dup) { d = xd; n = d.at_xpath("//item[2]"); m = n.dup; m["id"] = "copy"; e = d.dup; e.root["name"] = "E"; [n["id"], m.to_s, d.root["name"], e.root["name"], n.dup(0).to_s, n.clone.children.size] }
t(:dup_doc) { d = XML("<a><b/></a>"); e = XML("<z/>"); m = d.at("b").dup(1, e); [m.document.equal?(e), m.parent] }
t(:eq) { d = xd; a = d.at_css("item"); b = d.at_css("item"); [a == b, a.equal?(b), a <=> d.at_css("empty"), a.pointer_id == b.pointer_id, a.object_id == b.object_id, a.eql?(b)] }
t(:ivar) { d = xd; d.at_css("item").instance_variable_set(:@mine, 5); GC.start; 100.times { d.css("*").to_a }; d.at_css("item").instance_variable_get(:@mine) }
t(:builder) do
  XML::Builder.new(encoding: "UTF-8") { |x|
    x.root("xmlns" => "urn:d", "xmlns:p" => "urn:p") {
      x.one("1", a: 1)
      x["p"].two { x.text "t<"; x.cdata "c]]"; x.comment "no" }
      3.times { |i| x.n_(i).cls.ident! }
      x << "<raw/>"
    }
  }.to_xml
end
t(:builder_eval) { v = 7; XML::Builder.new { root { item(:v) { text "x" } } }.doc.root.to_s }
t(:builder_with) { d = XML("<a><b/></a>"); XML::Builder.with(d.at("b")) { |x| x.c "in" }; d.root.to_s }
t(:fragment) { f = XML.fragment("<a/>text<b>x</b>"); [f.class, f.children.map(&:name), f.to_s, f.css("b").size, f.xpath("./b").size] }
t(:fragment_ctx) { d = xd; f = d.root.parse("<x:q/><w/>"); [f.class, f.map(&:name), f[0].namespace&.href] }
t(:doctype) { s = xd.internal_subset; [s.name, s.external_id, s.system_id, s.entities.map { |k, v| [k, v.content, v.entity_type] }, s.notations, s.elements.keys.sort, s.attributes.keys.sort, s.children.map(&:class)] }
t(:dtd_valid) { XML("<!DOCTYPE a [<!ELEMENT a (b)><!ELEMENT b EMPTY>]><a><c/></a>") { |c| c.dtdvalid }.internal_subset.validate(XML("<!DOCTYPE a [<!ELEMENT a (b)><!ELEMENT b EMPTY>]><a><c/></a>")).map(&:message) }
t(:decl) { s = xd.internal_subset; e = s.elements["shop"]; a = s.attributes.values.sort_by(&:name)[1]; [e.class, e.element_type, e.prefix, e.content.class, a&.attribute_type, a&.default, a&.enumeration] }
t(:element_content) { s = XML("<!DOCTYPE a [<!ELEMENT a (b,(c|d)*)>]><a/>").internal_subset; c = s.elements["a"].content; GC.start; [c.type, c.occur, c.children.map { |x| [x.name, x.type, x.occur] }] }
t(:entity) { d = XML("<!DOCTYPE a [<!ENTITY e 'val'>]><a>&e;</a>"); e = XML("<!DOCTYPE a [<!ENTITY e 'val'>]><a>&e;</a>") { |c| c.noent }; [d.root.children.map(&:class), d.root.text, e.root.children.map(&:class), e.root.text] }
t(:create_entity) { d = XML("<a/>"); d.create_internal_subset("a", nil, "a.dtd"); e = d.create_entity("foo", XML::EntityDecl::INTERNAL_GENERAL, nil, nil, "bar"); [e.class, e.content, e.name, d.to_s] }
t(:pi) { d = xd; q = d.children.find { |x| x.processing_instruction? }; [q.name, q.content, q.to_s, XML::ProcessingInstruction.new(d, "a", "b=1").to_s] }
t(:ns_add) { d = XML("<a><b/></a>"); n = d.root.add_namespace_definition("q", "urn:q"); d.at("b").namespace = n; d.root.default_namespace = "urn:def"; c = d.at("//q:b"); [d.root.to_s, n.prefix, n.href, n.class, n.document.equal?(d), c&.namespace == n, d.root.namespace_definitions.size] }
t(:ns_bad) { XML("<a/>").root.namespace = 1 }
t(:ns_scopes) { d = xd; [d.at_css("item").namespace_scopes.map { |n| [n.prefix, n.href] }, d.at_xpath("//x:item").namespace.prefix] }
t(:ns_axis) { XML("<a xmlns:q='u' xmlns='v'><b/></a>").xpath("//namespace::*").map { |n| [n.class, n.prefix, n.href] } }
t(:remove_ns) { d = xd; d.remove_namespaces!; [d.xpath("//item").size, d.root.namespaces] }
t(:errors) { d = XML("<a><b></a>"); [d.errors.map { |e| [e.class, e.message, e.line, e.column, e.code, e.level, e.domain, e.fatal?, e.str1] }, d.to_s] }
t(:strict) { XML("<a><b></a>") { |c| c.strict } }
t(:strict_info) { XML("<a>\n<b></a>", &:strict) rescue [$!.class, $!.line, $!.column, $!.level, $!.file, $!.to_s] }
t(:empty) { d = XML(""); [d.root, d.errors.size, d.children.size] }
t(:empty_strict) { XML("", &:strict) }
t(:nil_doc) { XML(nil).to_s }
t(:options) { o = XML::ParseOptions.new.strict.nonet; [o.strict?, o.nonet?, o.recover?, o.to_i, o.inspect.sub(/0x\h+/, "0x"), XML::ParseOptions::DEFAULT_XML] }
t(:noblanks) { XML("<a>\n <b/>\n</a>", &:noblanks).root.children.size }
t(:io) { d = XML(StringIO.new(X)); [d.root.name, d.css("item").size] }
t(:io_like) { o = Object.new; a = ["<a>", "<b/", "></a>", nil]; o.define_singleton_method(:read) { |*| a.shift }; XML(o).root.to_s }
t(:io_raise) { o = Object.new; def o.read(*) = raise(KeyError, "in read"); XML(o) }
t(:io_big) { s = "<a>" + "<b>#{"x" * 100}</b>" * 5000 + "</a>"; XML(StringIO.new(s)).root.element_children.size }
t(:canon) { d = XML("<a z='1' b='2'><!-- c --><c/></a>"); [d.canonicalize, d.canonicalize(XML::XML_C14N_1_0, nil, true), d.at("c").canonicalize, d.canonicalize { |n, p| n.name != "c" }] }
t(:canon_raise) { XML("<a><b/></a>").canonicalize { |n, p| raise KeyError, "c14n" } }
t(:write_to) { io = StringIO.new; xd.write_to(io, encoding: "UTF-8", indent: 2); s = io.string; [s.bytesize, s.encoding] }
t(:write_raise) { o = Object.new; def o.write(s) = raise(KeyError, "w"); XML("<a/>").write_to(o).equal?(o) }
t(:inspect) { XML("<a k='v'>t<b/></a>").root.inspect.gsub(/0x\h+/, "0x") }
t(:nodeset) do
  d = xd
  s = d.css("item")
  u = s | d.css("empty") | s
  [s.size, s.first["id"], s.last["id"], s[0, 1].size, s[-1]["id"], s[9], s[0..0].size, u.size, (u - s).size, (u & s).size, u.index(u.last), s.include?(u.last), s.empty?, s.reverse.map { |n| n["id"] }, s.map(&:name).uniq, s.text]
end
t(:nodeset_ops) { d = xd; s = d.css("item"); n = d.at_css("empty"); s.push(n); a = s.size; s.delete(n); b = s.size; s2 = s.dup; s2 << n; c = [s.size, s2.size, s.pop["id"], s.shift["id"], s.size]; [a, b, c, XML::NodeSet.new(d).size, s.to_a.class, (s <=> 1), s == s.dup] }
t(:nodeset_type) { XML::NodeSet.new(xd) << 1 }
t(:nodeset_unlink) { d = xd; d.css("item").remove; d.css("item").size }
t(:nodeset_attr) { d = xd; s = d.css("item"); s.attr("z", "1"); s.add_class("k l").remove_class("l"); s.set("q") { |n| n["id"] * 2 }; s.remove_attr("id"); s.map(&:to_s) }
t(:nodeset_css) { xd.css("shop").css("item").css("b").text }
t(:text_node) { x = XML::Text.new("a < b", XML("<r/>")); x.content = "c > d"; [x.to_s, x.content, x.name, x.text?, x.blank?] }
t(:cdata) { d = xd; n = d.at_xpath("//item[2]").children.last; [n.cdata?, n.content, n.to_s] }
t(:new_types) { d = XML("<r/>"); [XML::Element.new("e", d).to_s, XML::Attr.new(d, "at").name, XML::EntityReference.new(d, "ent").to_s, XML::Comment.new(d, "c").to_s, XML::DocumentFragment.new(d).children.size] }
t(:new_bad) { XML::Element.new("e", nil) }
t(:new_bad2) { XML::Text.new(nil, XML("<r/>")) }
t(:new_alloc) { XML::Node.allocate.name }
t(:line) { xd.css("*").map(&:line) }
t(:url) { d = XML("<a/>", "http://e.x/y"); a = d.url; [a, d.root.document.url] }
t(:to_hash) { xd.at_css("item").to_h }
t(:slop) { d = Slop("<a><b k='1'>t</b><b>u</b></a>"); [d.a.b.class, d.a.b.first.text, d.a.b[1].content] }
t(:decorators) { m = Module.new { def shout = text.upcase }; d = xd; d.decorators(XML::Node) << m; d.decorate!; d.at_css("item").shout }
t(:marshal_no) { XML("<a/>").frozen? }

# --- encodings
t(:enc) { ["UTF-8", "ISO-8859-1", "UTF-16", "UTF-16LE", "Windows-1252"].map { |e| s = "<?xml version='1.0' encoding='#{e}'?><a>café</a>".encode(e); d = XML(s); [d.encoding, d.root.text, d.root.text.encoding, d.errors.size] } }
t(:enc_jp) { s = "<?xml version='1.0' encoding='EUC-JP'?><a>\xC6\xFC\xCB\xDC</a>".b; d = XML(s); [d.encoding, d.root.text, d.errors.size] }
t(:enc_arg) { d = XML("<a>\xe9</a>".b, nil, "ISO-8859-1"); [d.encoding, d.root.text] }
t(:enc_obj) { d = XML("<a>\xe9</a>".b, nil, Encoding::ISO_8859_1); [d.encoding, d.root.text] }
t(:enc_bad) { d = XML("<a>\xe9 z</a>"); [d.root&.text, d.errors.map(&:message)] }
t(:enc_unknown) { XML("<a/>", nil, "nope").encoding }
t(:enc_set) { d = XML("<a>é</a>"); d.encoding = "ISO-8859-1"; [d.encoding, d.to_xml] }
t(:enc_handler) { [EncodingHandler["UTF-8"].name, EncodingHandler["nope"], EncodingHandler.alias("UTF-8", "UTF-18"), EncodingHandler["UTF-18"]&.name, EncodingHandler.delete("UTF-18"), EncodingHandler.clear_aliases!] }

# --- HTML
t(:html) { d = hd; [d.class, d.title, d.encoding, d.meta_encoding, d.errors.map(&:message), d.root["lang"], d.type] }
t(:html_s) { hd.to_html }
t(:html_x) { hd.to_xhtml }
t(:html_css) { d = hd; [d.css("p.b").size, d.css("li.on").text, d.css("body.wide > div p").map(&:text), d.css("td").map(&:text), d.at_css("a")["href"], d.css("li:nth-child(2n+1)").map(&:text), d.css("input[checked]").size, d.css("p:contains('link')").size, d.css("ul li:last-child").text] }
t(:html_set) { d = hd; d.title = "new <t>"; d.at_css("p")["class"] = nil; d.meta_encoding = "ISO-8859-1"; [d.title, d.at_css("title").to_s, d.at_css("meta").to_s, d.to_html.encoding] }
t(:html_frag) { f = HTML4.fragment("<p>a<p>b &amp; <script>1<2</script>"); [f.to_html, f.children.size, f.css("p").size, HTML4::DocumentFragment.parse("<td>x</td>").to_s] }
t(:html_frag_ctx) { HTML4("<body><ul></ul>").at("ul").tap { |u| u.inner_html = "<li>1<li>2" }.to_s }
t(:html_enc) { ["ISO-8859-1", "UTF-8"].map { |e| HTML4("<meta charset='#{e}'><p>é</p>".encode(e).b).at("p").text } }
t(:html_enc_arg) { HTML4("<p>\xe9</p>".b, nil, "ISO-8859-1").at("p").text }
t(:html_noenc) { d = HTML4("<p>あ</p>"); [d.encoding, d.at("p").text] }
t(:html_io) { d = HTML4(StringIO.new(H)); [d.title, d.encoding] }
t(:html_empty) { d = HTML4(""); [d.root, d.to_html] }
t(:html_builder) { HTML4::Builder.new { |d| d.html { d.body(onload: "f") { d.span.bold { d.text "Hi" } } } }.to_html }
t(:html_desc) { e = HTML4::ElementDescription["a"]; [e.name, e.inline?, e.empty?, e.deprecated?, e.description, e.required_attributes, e.optional_attributes.size, HTML4::ElementDescription["zz"], HTML4::NamedCharacters["copy"], HTML4::NamedCharacters.get("nbsp").value] }
t(:html_strict) { HTML4("<p><foo></p>") { |c| c.strict } }
t(:html_comments) { HTML4("<!-- a --><p>x<!-- b --></p>").xpath("//comment()").map(&:text) }
t(:html_text) { hd.text }
t(:html_script) { hd.at("script").text }

# --- HTML5 (gumbo)
t(:h5) { d = HTML5(H); [d.class, d.title, d.errors.size, d.quirks_mode, d.css("tbody td").size, d.at("a")["href"]] }
t(:h5_s) { HTML5(H).to_html }
t(:h5_errors) { HTML5("<p <b>x</i>", max_errors: 5).errors.map(&:to_s) }
t(:h5_frag) { f = HTML5.fragment("<td>a</td><p>b", max_errors: 9); [f.to_html, f.errors.map(&:message)] }
t(:h5_frag_ctx) { HTML5::DocumentFragment.new(HTML5::Document.new, "<td>a</td>", "tr").to_html }
t(:h5_svg) { d = HTML5("<svg viewbox='0 0 1 1'><circle r=1 /></svg><math><mi>x</mi></math>"); [d.at_xpath("//svg:svg", "svg" => "http://www.w3.org/2000/svg")&.attributes&.keys, d.css("circle").size, d.to_html] }
t(:h5_depth) { HTML5("<div>" * 500) }
t(:h5_attrs) { HTML5("<a " + "x " * 5 + (1..500).map { |i| "a#{i}=1" }.join(" ") + ">") }
t(:h5_enc) { HTML5("<p>\xe9".b, encoding: "ISO-8859-1").at("p").text }
t(:h5_serialize) { d = HTML5("<pre>\n\nx</pre><textarea>\ny</textarea>&nbsp;<a t='&quot;&nbsp;<'>"); [d.to_html, d.to_html(preserve_newline: true)] }
t(:h5_inner) { d = HTML5("<ul></ul>"); d.at("ul").inner_html = "<li>1<li>2"; d.at("ul").to_html }
t(:h5_ctx_doc) { HTML5::DocumentFragment.new(HTML5("<p>"), "<b>x", HTML5("<div>").at("div")).to_html }

# --- SAX, push, reader
class Log < XML::SAX::Document
  attr_reader :log
  def initialize = @log = []
  %i[xmldecl start_document end_document start_element_namespace end_element_namespace characters comment cdata_block processing_instruction warning error reference].each do |m|
    define_method(m) { |*a| @log << [m, *a.map { |x| x.is_a?(Array) ? x.map { |y| y.respond_to?(:localname) ? y.to_a : y } : x }]; super(*a) if m == :start_element_namespace || m == :end_element_namespace }
  end
  def start_element(n, a = []) = @log << [:se, n, a]
  def end_element(n) = @log << [:ee, n]
end
t(:sax) { l = Log.new; XML::SAX::Parser.new(l).parse(X); s = l.log.inspect; [s.bytesize, s.sum, l.log.map(&:first).tally] }
t(:sax_log) { l = Log.new; XML::SAX::Parser.new(l).parse("<?xml version='1.0'?><a k='1' xmlns:p='u'><p:b p:z='2'/>t<!--c--><![CDATA[d]]><?q r?></a>"); l.log.each { |x| puts "  #{x.inspect}" }; l.log.size }
t(:sax_io) { l = Log.new; XML::SAX::Parser.new(l).parse_io(StringIO.new(X)); l.log.size }
t(:sax_error) { l = Log.new; XML::SAX::Parser.new(l).parse("<a><b></a>"); l.log.last(3) }
t(:sax_raise) { l = Log.new; def l.start_element(*) = raise(KeyError, "in sax"); XML::SAX::Parser.new(l).parse(X) }
t(:sax_throw) { l = Log.new; def l.comment(*) = throw(:c, 4); catch(:c) { XML::SAX::Parser.new(l).parse(X) } }
t(:sax_ctx) { r = []; l = Log.new; XML::SAX::Parser.new(l).parse("<a>\n<b/></a>") { |c| r << [c.class, c.line, c.column, c.replace_entities, c.recovery]; c.recovery = true }; r }
t(:sax_enc) { l = Log.new; XML::SAX::Parser.new(l, "ISO-8859-1").parse("<a>\xe9</a>".b); l.log.find { |x| x[0] == :characters } }
t(:sax_gc) { l = Log.new; def l.characters(s) = (GC.start if @log.size % 7 == 0; super); XML::SAX::Parser.new(l).parse("<a>" + "<b>x</b>" * 200 + "</a>"); l.log.size }
t(:sax_html) { l = Log.new; HTML4::SAX::Parser.new(l).parse("<p>a<br>b<i>c</p>"); l.log.map(&:first).tally }
t(:push) { l = Log.new; q = XML::SAX::PushParser.new(l); q << "<a><b" << " k='1'>te" << "xt</b>"; q << "</a>"; q.finish; l.log }
t(:push_bad) { q = XML::SAX::PushParser.new(Log.new); q << "<a></b>" }
t(:push_html) { l = Log.new; q = HTML4::SAX::PushParser.new(l); q << "<p>x" << "<b>y"; q.finish; l.log.map(&:first).tally }
t(:reader) { r = XML::Reader(X); r.map { |n| [n.name, n.node_type, n.depth, n.value&.strip, n.attributes, n.empty_element?] } }
t(:reader_more) { r = XML::Reader("<a x='1' xmlns='u' y='2'><b>in</b></a>"); r.read; [r.attribute("x"), r.attribute_at(0), r.attribute_count, r.attributes?, r.namespaces, r.namespace_uri, r.local_name, r.outer_xml, r.inner_xml, r.xml_version, r.encoding, r.state, r.value?, r.default?, r.lang, r.prefix] }
t(:reader_io) { XML::Reader(StringIO.new("<a><b/></a>")).map(&:name) }
t(:reader_bad) { XML::Reader("<a><b></a>").each { } }
t(:reader_keep) { r = XML::Reader("<a>" + "<b>t</b>" * 300 + "</a>".dup); GC.start; n = 0; r.each { |x| n += 1; "z" * 100 }; n }

# --- schema, relax ng, xslt
XSD = "<xs:schema xmlns:xs='http://www.w3.org/2001/XMLSchema'><xs:element name='a'><xs:complexType><xs:sequence><xs:element name='n' type='xs:int'/></xs:sequence></xs:complexType></xs:element></xs:schema>"
t(:schema) { s = XML::Schema(XSD); [s.valid?(XML("<a><n>1</n></a>")), s.validate(XML("<a><n>x</n></a>")).map(&:message), s.validate(XML("<b/>")).map { |e| [e.class, e.line] }, s.errors] }
t(:schema_bad) { XML::Schema("<xs:schema xmlns:xs='http://www.w3.org/2001/XMLSchema'><xs:element name='a' type='nope'/></xs:schema>") }
t(:schema_type) { XML::Schema(XSD).validate(1) }
t(:relax) { s = XML::RelaxNG("<element name='a' xmlns='http://relaxng.org/ns/structure/1.0'><oneOrMore><element name='b'><text/></element></oneOrMore></element>"); [s.valid?(XML("<a><b/></a>")), s.validate(XML("<a/>")).map(&:message)] }
XSL = "<xsl:stylesheet version='1.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:output method='xml' omit-xml-declaration='yes'/><xsl:param name='p' select=\"'d'\"/><xsl:template match='/'><r p='{$p}'><xsl:for-each select='//item'><i><xsl:value-of select='@id'/></i></xsl:for-each></r></xsl:template></xsl:stylesheet>"
t(:xslt) { x = XSLT(XSL); [x.transform(xd).root.to_s, x.apply_to(xd, ["p", "'q'"]), x.serialize(x.transform(xd, { "p" => "1+1" }))] }
t(:xslt_quote) { XSLT.quote_params({ "a" => "it's", "b" => 1 }) }
t(:xslt_bad) { XSLT("<a/>") }
t(:xslt_bad2) { XSLT(XSL.sub("value-of", "value-off")).transform(xd) }
t(:xslt_fn) { XSLT.register("urn:f", Class.new { def dbl(s) = s.to_s * 2 }); XSLT(XSL.sub("<xsl:stylesheet", "<xsl:stylesheet xmlns:f='urn:f' extension-element-prefixes='f'").sub("select='@id'", "select='f:dbl(string(@id))'")).apply_to(xd) }

# --- large, many, dropped
t(:large) { s = "<r>" + (1..20_000).map { |i| "<e i='#{i}'><v>#{i * 3}</v></e>" }.join + "</r>"; d = XML(s); [d.css("e").size, d.xpath("sum(//v)"), d.at_xpath("//e[@i=12345]/v").text, d.to_xml.bytesize, d.css("v").inject(0) { |n, x| n + x.text.to_i }] }
t(:deep) { d = XML("<a>" * 200 + "</a>" * 200); [d.xpath("count(//a)"), d.root.to_s.bytesize] }
t(:too_deep) { d = XML("<a>" * 300 + "</a>" * 300); [d.errors.first&.message, XML("<a>" * 300 + "</a>" * 300, &:huge).xpath("count(//a)")] }
t(:keep_node) { n = (1..50).map { |i| XML("<a><b>#{i}</b></a>").at("b") }; GC.start; n.map { |x| x.document.root.name + x.text }.tally.size }
t(:keep_set) { s = (1..50).map { |i| XML("<a><b>#{i}</b><b/></a>").css("b") }; GC.start; s.sum(&:size) + s.sum { |x| x.first.text.to_i } }
t(:keep_ns) { n = (1..50).map { |i| XML("<a xmlns:p='u#{i}'/>").root.namespace_definitions[0] }; GC.start; n.map(&:href).last }
t(:unlinked) { d = XML("<a/>"); 2000.times { |i| e = d.create_element("e#{i % 9}"); d.root << e if i % 100 == 0; e = nil }; d.root.children.size }
t(:fiber) { d = xd; f = Fiber.new { d.xpath("//item[nokogiri:y(.)]", Class.new { def y(s) = (Fiber.yield s.first["id"]; true) }.new).size }; a = [f.resume]; a << XML("<q/>").root.name; a << f.resume << f.resume; a }
t(:many) { 500.times { |i| HTML4("<p>#{i}</p>").css("p").text }; :ok }
puts "done"
