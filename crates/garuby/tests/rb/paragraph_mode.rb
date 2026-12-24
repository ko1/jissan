# gets("") / each_line("") / readlines("") / lines(""): paragraphs.
require 'stringio'
S = ["p1\n\n\np2\nx\n\n", "\n\na\n\n\n\nb", "\n\n\n", "", "a", "a\n", "a\n\n", "a\n\n\n", "a\r\n\r\nb\r\n\r\n\r\nc", "\r\n\r\na\n\r\nb", "a\n\n\n\n\nb\n\n\n", "ab\n\ncd\n\n\n\n", "a\n \n\nb"]
S.each do |s|
  [[""], ["", 1], ["", 2], ["", 3], ["", 4], ["", 0], ["", -1], ["", nil]].each do |a|
    [false, true].each do |c|
      io = StringIO.new(s); r = []
      6.times { r << [io.gets(*a, chomp: c), io.pos, io.lineno] }
      puts "#{s.inspect} #{a} #{c}: #{r.inspect} #{$_.inspect}"
      r = (StringIO.new(s).each_line(*a, chomp: c).first(8) rescue $!.class)
      q = (StringIO.new(s).readlines(*a, chomp: c) rescue $!.class) unless a[1] == 0
      puts "  #{r.inspect} #{q.inspect}"
    end
  end
  io = StringIO.new(s); io.pos = 1; p io.gets(""), io.pos, (io.readline("") rescue $!.class), io.read
end
p "a\n\n\nb\n\n".each_line("").to_a, "a\n\n\nb\n\n".lines("", chomp: true)
["p1\n\n\np2\nx\n\n", "\n\na\n\n\n\nb", "\n\n\n", "", "a", "a\n", "a\n\n", "a\n\n\n", "a\n\n\n\n\nb\n\n\n", "a\r\n\r\nb", "a\n \n\nb\n"].each do |s|
  p [s, s.lines(""), s.lines("", chomp: true), s.each_line("").to_a, s.each_line(nil).to_a, s.lines(nil, chomp: true)]
end
p((nil..nil), (nil...nil), (1..nil), (nil..1), (nil..nil).to_s)
