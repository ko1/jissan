e = Encoding
p e::UTF_8, e::US_ASCII, e::ASCII_8BIT, e::BINARY
p e::UTF_8.name, e::UTF_8.to_s, e::BINARY.to_s, e::BINARY.name, e::BINARY.names, e::US_ASCII.names
p e.default_external, e.default_internal, e.find("utf-8"), e.find("binary"), e.find("ascii")
begin; e.find("nope"); rescue => x; p x.class, x.message; end
p e::UTF_8 == e::UTF_8, e::UTF_8 == e::BINARY, e::UTF_8.ascii_compatible?, e::UTF_8.dummy?
p e::UTF_8.equal?(e.find("UTF-8")), e::UTF_8.hash == e::UTF_8.hash, e.find(e::UTF_8)
p __ENCODING__, "é".encoding
s = "é"
p s.force_encoding("UTF-8").equal?(s), s.force_encoding(Encoding::UTF_8).equal?(s)
p "é".encode("UTF-8"), "é".encode(Encoding::UTF_8).equal?(s), "é".encode("UTF-8", "UTF-8")
p "a\xffb".valid_encoding?, "é".valid_encoding?, "a\xffb".scrub, "a\xffb".scrub("?"), "a\xffb".scrub { |b| "<#{b.bytes.map { |c| c.to_s(16) }.join}>" }
p "é".ascii_only?, "a".ascii_only?, "a".b, "a".b.frozen?
p Encoding.constants.include?(:UTF_8), Encoding::UTF_8.class, Encoding.name_list.include?("UTF-8")
p Encoding.list.size > 3
p Encoding::UTF_8.inspect
begin; Encoding.new; rescue NoMethodError => x; puts x.message; end
p Encoding::CompatibilityError.ancestors.take(3), Encoding::UndefinedConversionError.superclass
begin; "a".force_encoding("nope"); rescue ArgumentError => x; p x.message; end
p "caf\xC3".scrub, "a\xE3\x81b".scrub("?"), "ok".scrub.equal?("ok")
p "x\xff".encode("UTF-8", invalid: :replace)
p("é".encode("US-ASCII", undef: :replace))
begin; "é".encode("US-ASCII"); rescue Encoding::UndefinedConversionError => x; p x.class, x.message; end
