# The encoding of a mode and of the options of StringIO.new
require "stringio"
def t = (yield rescue [$!.class, $!.message])
p t { StringIO.new(+"hi", "r:UTF-32LE") }
[["r:UTF-16LE:UTF-8", {}], ["r:ISO-8859-1", {}],["r:BOM|UTF-8",{}],["rb",{}],["rt",{}],["r",{external_encoding: "EUC-JP"}],["r",{encoding: "ISO-8859-1:UTF-8"}],["r:UTF-8",{encoding: "EUC-JP"}],["r",{binmode: true}],["r",{foo: 1}],[nil,{encoding: "EUC-JP"}],["r",{external_encoding: Encoding::UTF_16LE}],["r",{internal_encoding: "UTF-8"}],["r",{textmode: true}],["rb",{encoding: "UTF-16LE"}]].each { |m,kw|
 x = t { io = StringIO.new(+"é\n", *m, **kw); [io.external_encoding, io.internal_encoding, io.gets&.encoding, io.string.encoding, io.rewind, io.read.encoding, io.read(1), (io.rewind; io.getc.encoding), (io.rewind; io.read(1).encoding)] }
 p [m, kw, x]
}
p t { StringIO.new(+"é", mode: "r:ISO-8859-1").external_encoding }
io = StringIO.new(+"", "w:ISO-8859-1"); p t { io.write("é"); [io.string, io.string.encoding, io.external_encoding] }
p t { StringIO.open(+"é", "r", encoding: "ISO-8859-1") { |i| i.read } }
