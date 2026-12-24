# An Interrupt that nothing rescues, out of a loop in a method: printed, unlike the other signals.
def f(n)
  i = 0
  while true
    i += 1
    Process.kill(:INT, $$) if i == n
  end
ensure
  $stderr.puts "ensure"
end
f(100)
