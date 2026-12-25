# A signal and the end of a time slice that one check sees both: what the handler lets run gives way again.
big = Array.new(1_500_000) { |i| (i * 7919) % 1_000_003 }
flag = false
trap(:USR1) { Thread.new { flag = true }; nil until flag; puts "handler" }
other = Thread.new { loop { } }
2.times { Process.kill(:USR1, $$); big.sort.sort.sort.sort.size }
trap(:USR1) { Thread.new { }.join; puts "joined" }
2.times { Process.kill(:USR1, $$); big.sort.sort.sort.sort.size }
other.kill
puts "end"
