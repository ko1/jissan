# File.basename, File.extname and File.binread (the only File methods there are).
paths = ["", "/", "//", "a", "a/", "a//", "/a", "/a/b", "a/b/", "a.rb", "a.rb/", ".bashrc", ".bashrc.rb",
         "a.b.c", "a.", "a..", "a.b.", "..", "...", ".a.", "..a", "..a.b", "a/.b", "a/b.rb//", "/.", "a b.rb",
         "a.rb ", "foo.rb/bar", ".", "a/.", "a. ", "a/b.c.d", "a.rb.rb", "/a.rb", "x/y.tar.gz"]
sufs = [nil, ".rb", ".*", "b", "a.rb", "rb", ".c", ".d", "", "a", "c", ".", "*", ".b.c", "a.b.c", ".gz", ".rb.rb"]
paths.each do |p|
  puts "ext #{p.inspect} #{File.extname(p).inspect}"
  sufs.each do |s|
    puts "base #{p.inspect} #{s.inspect} #{(s ? File.basename(p, s) : File.basename(p)).inspect}"
  end
end

p File.basename("a/b.rb").class
p File.superclass

[[:basename, 1], [:extname, nil], [:basename, "a", 1]].each do |m, *args|
  begin
    File.send(m, *args)
  rescue => e
    puts "#{e.class}: #{e.message}"
  end
end

src = File.binread($0)
p src.class, src.size > 400, src.bytesize == src.size, src[0] == "#"

begin
  File.binread("/nonexistent/dir/x.bin")
rescue Errno::ENOENT => e
  puts "#{e.class}: #{e.message}"
  p e.is_a?(SystemCallError), e.is_a?(StandardError), Errno::ENOENT::Errno
end
begin
  File.binread("/nonexistent/dir/x.bin")
rescue SystemCallError => e
  p e.class
end
begin
  File.binread(nil)
rescue TypeError => e
  puts e.message
end
p Errno::ENOENT.new.message
p Errno::ENOENT.new("x").message
p Errno::ENOENT.new("x", "y").message
p Errno::ENOENT.superclass, SystemCallError.superclass
