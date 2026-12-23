def check
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

check { 15.round(-1.5) }
check { (2**64 + 1).round(-1.5) }
check { (-25).round(-1, half: :even) }
check { 25.round(-1, half: "DOWN") }
check { 15.round(-2147483648) }
check { 15.round(2147483648) }
check { 15.round(-0.5) }

class Precision
  def to_int
    "allocate".dup
    -1
  end
end
check { (2**64 + 1).round(Precision.new, half: :up) }

check { (-Float::INFINITY).divmod(3) }
check { Float::INFINITY.div(2) }
check { Float::INFINITY.divmod(-3) }
check { Float::INFINITY.divmod(Float::INFINITY) }
check { Float::INFINITY.divmod(Float::NAN) }
check { Float::INFINITY.divmod(0) }
check { -0.0.divmod(-2) }
check { (-11.0).divmod(4) }
check { (-2.0).divmod(Float::INFINITY) }
check { (-2.0).div(Float::INFINITY) }
check { 2.0.divmod(2**100) }
check { (2.0**64).divmod(3) }

check { "" > 9223372036854775807 }
check { "" > 7 }
check { "" > 2.5 }
