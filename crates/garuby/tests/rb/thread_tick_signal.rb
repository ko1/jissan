# A signal and the end of a time slice that one check sees both: what the handler lets run gives way again.
long = "abcdefgh" * 3_000_000
flag = false
trap(:USR1) { Thread.new { flag = true }; nil until flag; puts "handler" }
other = Thread.new { loop { } }
2.times { Process.kill(:USR1, $$); long.tr("a-y", "b-z").size }
trap(:USR1) { Thread.new { }.join; puts "joined" }
2.times { Process.kill(:USR1, $$); long.tr("a-y", "b-z").size }
other.kill
puts "end"
