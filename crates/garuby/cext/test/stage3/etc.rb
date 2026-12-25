def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "etc"
t(:login) { Etc.getlogin == Etc.getlogin }
t(:pw) { [Etc.getpwnam("root"), Etc.getpwuid(0), Etc.getpwuid == Etc.getpwuid(Etc.getpwuid.uid)] }
t(:pw_enc) { r = Etc.getpwnam("root"); [r.name.encoding, r.dir.encoding, r.passwd.encoding, r.name.frozen?] }
t(:pw_struct) { [Etc::Passwd, Etc::Passwd.ancestors.include?(Struct), Etc::Passwd.members, Struct.const_defined?(:Passwd)] }
t(:gr) { [Etc.getgrnam("root"), Etc.getgrgid(0), Etc.getgrgid(0).mem, Etc::Group.members] }
t(:no_user) { Etc.getpwnam("no such user") }
t(:no_uid) { Etc.getpwuid(4_000_000_000) }
t(:neg_uid) { Etc.getpwuid(-1) }
t(:big_uid) { Etc.getpwuid(2**40) }
t(:uid_type) { Etc.getpwuid("0") }
t(:no_group) { Etc.getgrnam("no such group") }
t(:no_gid) { Etc.getgrgid(4_000_000_000) }
t(:name_type) { Etc.getpwnam(nil) }
t(:name_nul) { Etc.getpwnam("a\0b") }
t(:argc) { Etc.getpwnam }
t(:argc2) { Etc.getpwuid(1, 2) }
t(:passwd_each) { a = []; r = Etc.passwd { |x| a << x.uid }; [r, a.include?(0), a.size > 3] }
t(:passwd_next) { Etc.setpwent; a = Etc.getpwent; b = Etc.passwd; Etc.endpwent; c = Etc.getpwent; Etc.endpwent; [a == c, a == b, a.class] }
t(:passwd_break) { Etc.passwd { |x| break x.class } }
t(:passwd_raise) { Etc.passwd { |x| raise KeyError, x.name } }
t(:passwd_after_raise) { Etc.passwd { |x| break x.uid } }
t(:passwd_nested) { Etc.passwd { Etc.passwd { } } }
t(:group_each) { a = []; Etc.group { |x| a << x.gid }; a.include?(0) }
t(:group_next) { Etc.setgrent; a = Etc.getgrent; Etc.endgrent; [a.class, Etc.group { |x| break x == a }] }
t(:enum) { [Etc::Passwd.each { |x| break x.uid }, Etc::Passwd.map(&:uid).include?(0), Etc::Group.each.class, Etc::Passwd.first.class, Etc::Group.count > 3] }
t(:enum_size) { Etc::Passwd.each.size }
t(:kind) { [Etc::Passwd.is_a?(Enumerable), Etc::Group.singleton_class.include?(Enumerable)] }
t(:dirs) { [Etc.systmpdir, Etc.systmpdir.encoding, Etc.sysconfdir.class, Etc.systmpdir.equal?(Etc.systmpdir)] }
t(:uname) { u = Etc.uname; [u.keys, u[:sysname], u[:machine], u.values.map(&:encoding).uniq] }
t(:nproc) { Etc.nprocessors.class }
t(:sysconf) { [Etc.sysconf(Etc::SC_PAGESIZE), Etc.sysconf(Etc::SC_ARG_MAX).class, Etc.sysconf(Etc::SC_NPROCESSORS_ONLN).class] }
t(:sysconf_bad) { Etc.sysconf(99999) }
t(:sysconf_type) { Etc.sysconf("x") }
t(:sysconf_big) { Etc.sysconf(2**40) }
t(:confstr) { [Etc.confstr(Etc::CS_PATH), Etc.confstr(Etc::CS_PATH).encoding, Etc.confstr(Etc::CS_GNU_LIBC_VERSION).class] }
t(:confstr_bad) { Etc.confstr(99999) }
t(:consts) { c = Etc.constants.sort; [c.size, c.first(5), c.last(3), Etc::VERSION] }
t(:pathconf) { [$stdout.respond_to?(:pathconf), IO.instance_method(:pathconf).arity, IO.instance_method(:pathconf).owner] }
t(:pathconf_v) { $stderr.pathconf(Etc::PC_PIPE_BUF) }
t(:pathconf_bad) { $stderr.pathconf(99999) }
t(:pathconf_type) { $stderr.pathconf(nil) }
t(:many) { 3000.times.sum { |i| Etc.getpwnam("root").uid + Etc.getgrgid(0).mem.size + Etc.uname.size } }
puts "done"
