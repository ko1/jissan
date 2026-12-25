# Exception#message and #inspect are of the to_s that the class of the exception has.
class E1 < StandardError
  def to_s = "[" + super + "]"
end
class E2 < E1; end
class E3 < StandardError
  def to_s = nil
end
class E4 < StandardError
  def to_s = ""
end
class E5 < StandardError
  def to_s = raise(KeyError, "in to_s")
end
class E6 < StandardError
  def to_s = "two\nlines"
end
def t(label)
  puts "#{label}: #{yield.inspect}"
rescue => e
  puts "#{label}: raised #{e.class}: #{e.message.inspect}"
end
t(:message) { [E1.new("a").message, E2.new("b").message, E1.new.message, E1.new("é").message] }
t(:inspect) { [E1.new("a").inspect, E2.new.inspect] }
t(:nil) { E3.new("x").message }
t(:nil_inspect) { E3.new("x").inspect.sub(/0x\h+/, "0x") }
t(:empty) { [E4.new("x").message, E4.new("x").inspect] }
t(:raise) { E5.new("x").message }
t(:raise_inspect) { E5.new("x").inspect }
t(:lines) { [E6.new.message, E6.new.inspect] }
t(:rescued) { raise E2, "up" }
t(:message_of_its_own) { Class.new(E1) { def message = "m" }.new("a").then { |e| [e.message, e.to_s] } }
t(:singleton) { e = StandardError.new("a"); def e.to_s = "own"; [e.message, e.inspect] }
t(:detailed) { E1.new("a").detailed_message }
t(:full) { E1.new("a").full_message(highlight: false).lines.first[/\[a\].*/] }
t(:eq) { E1.new("a") == E1.new("a") }
t(:eq_raw) { [E1.new("a") == E1.new("b"), E4.new("a") == E4.new("b"), E5.new("a") == E5.new("a")] }
# each of the methods, with none, one or both of to_s and message of the class's own (or detailed_message)
def show(e) = [e.message, e.to_s, e.inspect, e.detailed_message, e.full_message(highlight: false).lines.first.chomp.sub(/\A.*?: (?=\S)/, "")]
KINDS = {
  none: Class.new(StandardError),
  to_s: Class.new(StandardError) { def to_s = "ts" },
  message: Class.new(StandardError) { def message = "ms" },
  both: Class.new(StandardError) { def to_s = "ts"; def message = "ms" },
  detailed: Class.new(StandardError) { def detailed_message(highlight: false, **) = "d(#{super})" },
  to_s_detailed: Class.new(StandardError) { def to_s = "ts"; def detailed_message(highlight: false, **) = "d(#{super})" },
}
KINDS.each { |k, c| self.class.const_set("K#{k}", c) }
KINDS.each do |k, c|
  t("own #{k}") { show(c.new("raw")) }
  t("own #{k} raised") { begin; raise c, "raw"; rescue => e; show(e); end }
  t("eq #{k}") { [c.new("a") == c.new("a"), c.new("a") == c.new("b"), c.new("a") == StandardError.new("a"), StandardError.new("ts") == c.new("a")] }
end
t(:many) { e = E1.new("a"); 1000.times.map { e.message }.uniq }
