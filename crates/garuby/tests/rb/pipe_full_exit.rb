# The end of a program that has unwritten data for a pipe that is full and that nobody reads.
r, w = IO.pipe
w.sync = false
begin; loop { w.write_nonblock("x" * 4096) }; rescue IO::WaitWritable; end
w.write "tail"
puts "end"
