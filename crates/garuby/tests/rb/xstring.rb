p $?
p `echo hi`
p $?.class, $?.exitstatus, $?.success?, $?.to_i, $?.pid.class
x = "yo"
p `echo #{x} there`
p %x{echo a   b}
`sh -c 'exit 3'`
p $?.exitstatus, $?.success?, $?.to_i
p $?.to_s.sub(/\d+/, "N"), $?.inspect.sub(/\d+/, "N")
`kill -9 $$`
p $?.exitstatus, $?.signaled?, $?.termsig
p $?.to_s.sub(/\d+/, "N")
p $?.pid == $$
p Process.pid == $$
begin
  `nonexistent_zz_cmd`
rescue Errno::ENOENT => e
  p e.message
end
class Foo
  def `(s) = "custom:#{s}"
  def run = `ls #{1 + 2}`
end
p Foo.new.run
p Foo.new.instance_eval { %x(abc) }
