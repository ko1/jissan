# String#to_i takes one `_` between digits.
#   "1_2".to_i  actual (garuby 8554ab9): 1   expected: 12
p "1_2".to_i, "1_2".to_i(10), "12_345abc".to_i, "1__2".to_i, "_1".to_i, "1_".to_i, "-1_0".to_i, "+1_0".to_i
p "f_f".to_i(16), "0xf_f".to_i(16), "0x_f".to_i(16), "1_01".to_i(2), "1_02".to_i(2), "z_z".to_i(36)
p "123_456_789_012_345_678_901_234".to_i, "1_é".to_i, "é1".to_i, " 1_2 ".to_i
