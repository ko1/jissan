p "123".to_i, "ff".to_i(16), "FF".to_i(16), "0xff".to_i(16), "101".to_i(2), "0b101".to_i(2)
p "z".to_i(36), "12abc".to_i, "  -42x".to_i, "+7".to_i(8), "789".to_i(8), "".to_i(2), "0o17".to_i(8), "0x1f".to_i
begin; "1".to_i(1); rescue ArgumentError => e; p e.message; end
begin; "1".to_i(37); rescue ArgumentError => e; p e.message; end
begin; "1".to_i(2, 3); rescue ArgumentError => e; p e.message; end
