require "tmpdir"

kept = nil
Dir.mktmpdir("garuby-fx2") do |d|
  kept = d
  puts File.directory?(d)
  puts File.basename(d).start_with?("garuby-fx2")
  puts File.dirname(d) == Dir.tmpdir
  Dir.mkdir(File.join(d, "sub"))
  puts File.directory?(File.join(d, "sub"))
  begin
    Dir.mkdir(File.join(d, "sub"))
  rescue SystemCallError => e
    puts e.class
  end
  Dir.rmdir(File.join(d, "sub"))
  puts File.directory?(File.join(d, "sub"))
end
# garuby's FileUtils.remove_entry does not work yet (File.lstat): remove the directory here if it is left.
Dir.rmdir(kept) if File.exist?(kept)
puts File.exist?(kept)

puts String.try_convert("a").inspect
puts String.try_convert(1).inspect
o = Object.new
def o.to_str = "x"
puts String.try_convert(o).inspect
p "hello world-1.5_x~".delete("^,-.0-9A-Z_a-z~")
p "hello".delete("l")
p "hello".delete("a-k", "^e")
p "\x01\x00\x00\x00".unpack1("L")
p "\x00\x01".unpack1("n")
p "\xff".unpack1("c")
p Random.urandom(4).bytesize

t = Time.at(0)
puts t.strftime("%Y%m%d %H:%M:%S %z")
puts Time.at(1_000_000_000).strftime("%F %T %y %e %%")
puts Time.at(1_000_000_000.5).strftime("%L")
puts (Time.at(10) - Time.at(4)).inspect
puts (Time.at(10) + 5).to_i
puts Time.now.year >= 2026
puts Time.now.strftime("%Y%m%d").size

p File.join("a", "b")
p File.join("a/", "/b")
p File.join("", "b")
p File.join("a", ["b", "c"])
p File.join
p File.dirname("/a/b/c")
p File.dirname("a")
p File.dirname("/a")
p File.dirname("a//b//")
p File.dirname("/")
p File.dirname("/a/b/c", 2)
p File.path("x")

# remove_entry (the block's end) removes the directory with what is in it.
d = nil
Dir.mktmpdir("gb") { |x| d = x; Dir.mkdir(x + "/sub"); Dir.mkdir(x + "/sub/in") }
p File.exist?(d)
p Dir.children("/").include?("tmp")
begin
  Dir.children("/no/such/dir")
rescue SystemCallError => e
  p e.class
end
begin
  File.lstat("/no/such")
rescue SystemCallError => e
  p e.class
end
p File.lstat("/tmp").directory?
p File.lstat("/tmp").symlink?
