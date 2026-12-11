begin; Dir.chdir("/nonexist"); rescue => e; p e; end
home = Dir.pwd
p Dir.chdir("/tmp") { |d| [d, Dir.pwd] }
p Dir.pwd == home
Dir.chdir("/tmp") { Dir.chdir("/usr") { p Dir.pwd }; p Dir.pwd }
p((Dir.chdir("/tmp") { break 5 }))
p Dir.getwd == home
p Dir.chdir("/tmp")
p Dir.pwd
