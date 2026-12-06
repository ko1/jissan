p File.directory?("/")
p File.directory?("/nonexistent_zz")
p File.file?("/")
p File.exist?("/")
p File.exist?("/nonexistent_zz")
s = File.stat("/")
p s.directory?, s.file?
p File.stat("/tmp").sticky?
p File.stat("/tmp").world_writable?.class
p File.writable?("/tmp")
p File.writable?("/nonexistent_zz")
begin; File.stat("/nonexistent_zz"); rescue SystemCallError => e; p e.class, e.message; end
begin; File.stat(1); rescue TypeError => e; p e.message; end
