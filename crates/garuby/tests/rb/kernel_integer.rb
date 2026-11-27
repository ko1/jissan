p(Integer("180"), Integer(" -42 "), Integer("+7"), Integer("0x1f"), Integer("0b101"), Integer("0o17"), Integer("017"), Integer("1_000"), Integer(5), Integer("0"))
["", "abc", "1__0", "_1", "1_", "12x", "0x", "--1"].each do |s|
  begin
    Integer(s)
  rescue ArgumentError => e
    puts e.message
  end
end
begin
  Integer(nil)
rescue TypeError => e
  puts e.message
end
