def clean(s) = s.gsub(/\S*exc_full_message\.rb/, "F")
p RuntimeError.new("").detailed_message
p RuntimeError.new("a\nb").detailed_message
p RuntimeError.new("a\nb").detailed_message(highlight: true)
p RuntimeError.new("a").detailed_message(highlight: true)
p RuntimeError.new.detailed_message
class E < StandardError; def detailed_message(highlight: nil, **) = "custom"; end
def a = raise(E, "m")
def b = raise(RuntimeError, "boo\nline2")
begin; a; rescue => e; p clean(e.full_message(highlight: false)); p clean(e.full_message(highlight: false, order: :bottom)); end
begin; b; rescue => e; p clean(e.full_message(highlight: false)); p clean(e.full_message(highlight: true)); end
p [1, 2, 4, 5, 7].chunk { |x| x.odd? }.to_a
p [1, 2, 3, 4].chunk { |x| x == 2 ? nil : x < 3 }.to_a
p [1, 2, 3].chunk { |x| x == 2 ? :_alone : true }.to_a
p [3, 1, 4, 1, 5].chunk { |x| x > 2 ? :_separator : :lo }.to_a
p({ a: 1, b: 2 }.chunk { |k, v| v.odd? }.to_a)
p [1, 2].chunk.class
begin
  [1].chunk { :_x }.to_a
rescue => e
  p [e.class, e.message]
end
