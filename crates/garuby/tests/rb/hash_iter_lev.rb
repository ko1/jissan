# A new key while a Hash (or Set) is iterated is a RuntimeError; the level goes down on every exit.
def t(label)
  r = yield
  puts "#{label}: ok #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message}"
end

def ret_from_each(h)
  h.each { |k, v| return k }
  nil
end

h = {1 => 1}
t("add") { h.each { |k, v| h[k + 10] = 1 }; h }
t("update existing") { h.each { |k, v| h[k] = v + 1 }; h }
t("after add") { h[5] = 5; h }
t("delete") { h.each { |k, v| h.delete(k) }; h }
t("delete then add") { h[1] = 1; h[2] = 2; h.each { |k, v| h.delete(k); h[k] = 0 } }
h = {1 => 1, 2 => 2}
t("break") { h.each { break 9 } }
t("after break") { h[3] = 3; h }
t("raise") { (h.each { raise "x" } rescue nil); h[4] = 4; h }
t("return") { ret_from_each(h) }
t("after return") { h[6] = 6; h.size }
t("next") { h.each { next }; h[8] = 8; h.size }
t("nested") { h.each { h.each { }; h[100] = 1 } }
t("nested2") { h.each { h.each { h[200] = 1 } } }
t("after nested") { h[7] = 7; h.size }
t("each_key") { h.each_key { |k| h[k + 1000] = 1 } }
t("each_value") { h.each_value { |v| h[v.to_s] = 1 } }
t("each_pair") { h.each_pair { |k, v| h[:p] = 1 } }
t("map") { h.map { |k, v| h[:y] = 1 } }
t("any?") { h.any? { |k, v| h[:x] = 1 } }
t("count") { h.count { |k, v| h[:w] = 1 } }
t("find") { h.find { |k, v| h[:f] = 1 } }
t("store") { h.each { h.store(:s, 1) } }
t("merge!") { h.each { h.merge!(q: 1) } }
t("to_h blk") { h.to_h { |k, v| h[:tt] = 1; [k, v] } }
t("delete_if") { h.delete_if { |k, v| h[:di] = 1; false } }
t("delete_if del") { g = {1 => 1, 2 => 2, 3 => 3}; g.delete_if { |k, v| k.odd? } }
t("keep_if") { g = {1 => 1, 2 => 2, 3 => 3}; g.keep_if { |k, v| k.odd? } }
t("select") { h.select { |k, v| h[:z] = 1; k == 1 } }
t("reject") { h.reject { |k, v| h[:r] = 1; k != 1 } }
t("transform_values") { h.transform_values { |v| h[:v] = 1; v }.size }
t("transform_keys") { h.transform_keys { |k| h[:tk] = 1; k }.size }
t("other hash") { g = {a: 1}; h.each { g[:b] = 1 }; g }
t("rehash") { h.each { h.rehash } }
t("rehash after") { a = [1]; g = {a => 1}; a << 2; [g[a], g.rehash[a]] }
t("cbi") { h.each { h.compare_by_identity } }
t("clear") { g = {1 => 1, 2 => 2}; g.each { g.clear }; g }
t("clear then add") { g = {1 => 1, 2 => 2}; g.each { g.clear; g[9] = 9 }; g }
t("dup in each") { g = {1 => 1}; g.each { d = g.dup; d[2] = 2 }; g }
t("final") { h.size }

s = Set[1]
t("set add") { s.each { |x| s << x + 10 } }
t("set add?") { s.each { |x| s.add?(x + 20) } }
t("set existing") { s.each { |x| s << x }; s }
t("set delete") { s.each { |x| s.delete(x) }; s }
s = Set[1, 2]
t("set break") { s.each { break 1 }; s << 3; s }
t("set raise") { (s.each { raise "x" } rescue nil); s << 4; s }
t("set merge") { s.each { s.merge([50]) } }
t("set merge existing") { s.each { s.merge([1]) } }
t("set select!") { s.select! { |x| s << 60; true } }
t("set delete_if") { s.delete_if { |x| x.even? } }
t("set cbi") { s.each { s.compare_by_identity } }
t("set final") { s }
h = {b: 2, a: 1, c: 3}
p h.min_by { |x| p x; x[1] }
p h.max_by { |k, v| v }
p h.sort_by { |k, v| -v }
p h.min_by(2) { |k, v| v }
p h.max_by(2) { |x| x[1] }
p h.sort_by(&:last)
p h.min_by.size
p h.find_all { |k, v| v > 1 }
p [1, 2, 3].find_all(&:odd?)
t("min_by add") { h.min_by { |k, v| h[:mb] = 1; 0 } }
t("sort_by add") { h.sort_by { |k, v| h[:sb] = 1; 0 } }
