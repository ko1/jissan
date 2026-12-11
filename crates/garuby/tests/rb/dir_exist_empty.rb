p Dir.exist?("/tmp"), Dir.exist?("/nonexistent_x"), Dir.exist?("/etc/passwd")
d = "/tmp/claude_fix30_dir_#{$$}"
Dir.mkdir(d)
p Dir.empty?(d), Dir.empty?("/etc/passwd")
File.write(d + "/f", "x")
p Dir.empty?(d)
File.delete(d + "/f")
Dir.rmdir(d)
p Dir.exist?(d)
