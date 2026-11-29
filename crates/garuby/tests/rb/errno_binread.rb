def t; yield; rescue Exception => e; puts "#{e.class} #{e.class.ancestors.take(3).inspect}: #{e.message}"; end
t { File.binread("/") }
t { File.binread("/etc/passwd/x") }
t { File.binread("/nonexistent-garuby-test") }
t { File.binread("a" * 300) }
t { p Errno::EPERM::Errno, Errno::ENOENT::Errno, Errno::EACCES::Errno, Errno::EEXIST::Errno, Errno::ENOTDIR::Errno, Errno::EISDIR::Errno, Errno::EINVAL::Errno, Errno::ELOOP::Errno, Errno::ENAMETOOLONG::Errno }
t { p Errno::EACCES.superclass, Errno::EACCES.new.message, Errno::EACCES.new("x").message, Errno::EACCES.new("x", "f").message }
t { p Errno::EISDIR.new.errno, Errno::ENOENT.new.errno }
t { p Errno::EEXIST.new.message, Errno::EINVAL.new.message, Errno::EPERM.new.message, Errno::ELOOP.new.message, Errno::ENAMETOOLONG.new.message }
t { raise Errno::ENOENT, "q" }
t { raise Errno::ENOENT }
begin
  File.binread("/")
rescue SystemCallError => e
  p e.class, e.errno
end
