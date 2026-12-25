# Children: the redirections and options of spawn, system, popen and backquotes, and their ends.
require "tmpdir"
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    def st = p([$?.exitstatus, $?.success?, $?.termsig])
    pid = spawn("exit 3")
    p Process.wait(pid) == pid
    st
    p Process.wait2(spawn("kill -9 $$"))[1].inspect.sub(/\d+/, "N")
    pid = spawn("sleep 0.05; exit 4")
    p Process.wait(pid, Process::WNOHANG), Process.wait2(pid)[1].exitstatus
    begin
      Process.wait
    rescue SystemCallError => e
      p e.class
    end
    system("echo out; echo err >&2", out: "o", err: "e")
    p File.read("o"), File.read("e")
    system("echo out; echo err >&2", [:out, :err] => ["b", "w"])
    p File.read("b")
    system("echo out; echo err >&2", err: [:child, :out], out: "c")
    p File.read("c")
    system("echo more", out: ["c", "a"])
    p File.read("c")
    system("cat", in: "o")
    r, w = IO.pipe
    system("echo seven >&7", 7 => w)
    system("echo a >&2; echo b", 1 => 2, 2 => w)
    w.close
    p r.read
    p system("pwd", chdir: "/"), system("umask", umask: 0o77), system({"A" => "x"}, "echo $A"), system("echo $HOME.", unsetenv_others: true)
    ENV["OF_ENV"] = "seen"
    p `echo $OF_ENV`, IO.popen({"OF_ENV" => nil}, "echo $OF_ENV.", &:read)
    p system(["sh", "my name"], "-c", "echo $0"), system("echo", "a b", "*"), system("no_such_program"), $?.exitstatus
    p system("[ -t 0 ]", in: :close, err: File::NULL)
    [["true", {foo: 1}], ["true", {out: :foo}], ["true", {-1 => 1}], ["true", {out: 99}], ["true", {out: "/no/x"}], ["true", {chdir: "/no"}], [{"A=" => "1"}, "true"], ["a\0b"], [""]].each do |a|
      kw = a[-1].is_a?(Hash) && a.size > 1 ? a.pop : {}
      spawn(*a, **kw)
      p :started
    rescue SystemCallError, ArgumentError => e
      p [e.class, e.message]
    end
    c = IO.popen("cat", "r+")
    c.puts "x"
    c.close_write
    p c.read, c.close
    st
    p IO.popen(["cat", "o"], err: [:child, :out], &:read), IO.popen("cat; exit 2", "w") { |x| x.write "to cat\n"; 8 }
    st
    p IO.popen("yes | head -c 300000").read.size
    begin
      system("exit 2", exception: true)
    rescue => e
      p e.message
    end
    print "before "
    system("echo child")
    p `true && echo #{"y" * 5}`, $?.class, Process.detach(spawn("exit 5")).value.exitstatus
    p Process.clock_gettime(Process::CLOCK_MONOTONIC).class, Process.ppid.class, Process.getpgrp == Process.getpgid(0)
    100.times { IO.popen("true") }
    p :no_zombie_is_waited_for
  end
end
