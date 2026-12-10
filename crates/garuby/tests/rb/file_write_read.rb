require "tmpdir"
Dir.mktmpdir do |d|
  f = File.join(d, "a.txt")
  p File.write(f, "hello\n")
  p File.read(f)
  p File.write(f, "ab", mode: "a")
  p File.read(f)
  p File.write(f, 123)
  p File.read(f)
  p File.binwrite(f, "xyz")
  p File.binread(f)
  begin
    File.write(File.join(d, "no", "x"), "a")
  rescue SystemCallError => e
    p e.class, e.message.sub(d, "D")
  end
  begin
    File.read(File.join(d, "nope"))
  rescue SystemCallError => e
    p e.class
  end
end
p Thread.report_on_exception
Thread.report_on_exception = false
p Thread.report_on_exception
p(Thread.report_on_exception = 1)
p Thread.report_on_exception
