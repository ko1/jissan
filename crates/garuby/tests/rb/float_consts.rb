p Float::INFINITY, -Float::INFINITY, Float::NAN.nan?, Float::MAX
p Float::INFINITY > 10**18, 1.0 / 0 == Float::INFINITY, Float::MAX * 2 == Float::INFINITY
p [3, 1].min_by { |x| x } < Float::INFINITY
