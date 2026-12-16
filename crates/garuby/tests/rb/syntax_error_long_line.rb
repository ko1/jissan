v = 1
def msg(src)
  eval(src, nil, "x.rb", 1)
rescue SyntaxError => e
  e.message
end

def show(src)
  m = msg(src)
  l = m.lines
  puts "#{m.bytesize} #{l.size}"
  puts l.first(6)
  puts "..."
  puts l.last(4)
end

show("v" + " == v" * 400)
show("if v; " * 300)
show("v" + " == あ" * 60 + " == v" * 60)
show("v == v == v\n" * 3 + "v" + " == v" * 100 + "\nv == v == v\nv\nv\nv\nv == v == v\n")
puts msg("v == v == v\nx = \xff\xfe\n")
puts msg("\n" * 98 + "v == v == v\n")
