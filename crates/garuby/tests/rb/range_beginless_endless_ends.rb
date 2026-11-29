# first / last / min / max / minmax / size / count / step / reverse_each / sum of beginless,
# endless, exclusive and empty Integer ranges (and huge ones that must not be walked)
def t(label)
  r = yield
  p [label, r]
rescue Exception => e
  p [label, e.class, e.message]
end

{ "1..5" => (1..5), "1...5" => (1...5), "..5" => (..5), "...5" => (...5), "1.." => (1..),
  "5..1" => (5..1), "3..3" => (3..3), "3...3" => (3...3), "nil..nil" => (nil..nil) }.each do |k, r|
  t("#{k} min") { r.min }
  t("#{k} max") { r.max }
  t("#{k} minmax") { r.minmax }
  [2, 0, -1].each do |n|
    t("#{k} min(#{n})") { r.min(n) }
    t("#{k} max(#{n})") { r.max(n) }
    t("#{k} first(#{n})") { r.first(n) } unless r.begin.nil?
    t("#{k} last(#{n})") { r.last(n) }
  end
  t("#{k} first") { r.first }
  t("#{k} last") { r.last }
  t("#{k} min{}") { r.min { |a, b| b <=> a } }
  t("#{k} max{}") { r.max { |a, b| b <=> a } }
  t("#{k} max(2){}") { r.max(2) { |a, b| b <=> a } }
  t("#{k} minmax{}") { r.minmax { |a, b| b <=> a } } unless r.end.nil? && !r.begin.nil?
  t("#{k} size") { r.size }
  t("#{k} count") { r.count }
  t("#{k} include?") { r.include?(3) }
  t("#{k} sum") { r.sum } unless r.end.nil? && !r.begin.nil?
end

t("(..5).first(2)") { (..5).first(2) }
t("(1..).first(3)") { (1..).first(3) }
t("(1..).min(2)") { (1..).min(2) }
t("(..2**40).max(3)") { (..2**40).max(3) }
t("(1..2**40).min(2)") { (1..2**40).min(2) }
t("(1..2**40).max(2)") { (1..2**40).max(2) }
t("(1..2**40).last(2)") { (1..2**40).last(2) }
t("(1..2**40).size") { (1..2**40).size }
t("(1..2**40).minmax") { (1..2**40).minmax }
t("(1..2**40).include?") { (1..2**40).include?(5) }
t("(1..2**40).minmax{break}") { (1..2**40).minmax { break 7 } }
t("(..5).reverse_each") { (..5).reverse_each { |x| break x } }
t("(1..).reverse_each") { (1..).reverse_each { |x| break x } }
t("(..5).step{}") { (..5).step(2) { } }
t("(1..).step(3){break}") { (1..).step(3) { |x| break x * 10 if x > 5 } }
t("(1..).step(3).first(3)") { (1..).step(3).first(3) }
t("(1..10).step(3).to_a") { (1..10).step(3).to_a }
t("(1...10).step(3).to_a") { (1...10).step(3).to_a }
t("step(0)") { (1..10).step(0) { } }
t("step(-1)") { (1..10).step(-1) { |x| p x } }
t("(..5).to_a") { (..5).to_a }
t("(..5).each") { (..5).each { } }
t("(..5).max_by") { (..5).max_by { |x| x } }
t("(1..2**40).uniq{}") { (1..2**40).uniq { break 3 } }
t("(1..5).uniq{}") { (1..5).uniq { |x| x % 2 } }
t("[].uniq{}") { [1, 2, 3, 4].uniq { |x| x % 2 } }
