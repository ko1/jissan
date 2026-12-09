S = Struct.new(:a)
K = Struct.new(:a, keyword_init: true)
p S.new(0 => 1), K.new(0 => 1)
p "ǆ".capitalize, "ǉx".capitalize, "ǳ".capitalize, "éa".capitalize, "ß".capitalize
