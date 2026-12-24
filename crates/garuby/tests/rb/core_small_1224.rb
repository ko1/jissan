def t(n)
  r = yield
  puts "#{n}: #{r.inspect}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip[0, 140]}"
end
t("LoadError#path") { begin; require "zzz_nope"; rescue LoadError => e; [e.path, e.message]; end }
t("LoadError.new path") { e = LoadError.new("x"); [e.path, (e.instance_variable_set(:@path, "p"); e.path)] }
t("Kernel.require") { [Kernel.respond_to?(:require), Kernel.singleton_class.private_method_defined?(:require), Kernel.private_instance_methods.include?(:require), Kernel.method(:require).class] }
t("ThreadError") { [ThreadError.superclass, (Mutex.new.unlock rescue $!.class)] }
t("ThreadError first") { ThreadError.ancestors.first(2) }
t("each_caller_location") { r = []; Thread.each_caller_location { |l| r << l.class; break }; r }
t("strftime N") { tm = Time.at(0, 123456789, :nsec).utc; [tm.strftime("%3N"), tm.strftime("%L"), tm.strftime("%6N"), tm.strftime("%9N"), tm.strftime("%N"), tm.strftime("%-3N"), tm.strftime("%12N")] }
t("Fiber[]") { Fiber[:a] = 1; [Fiber[:a], Fiber.new { Fiber[:a] }.resume, Fiber.new(storage: {b: 2}) { Fiber[:b] }.resume] }
t("WeakKeyMap") { m = ObjectSpace::WeakKeyMap.new; k = "a"; m[k] = 1; [m[k], m["a"], m.key?("a"), m.getkey("a").equal?(k), m.delete("a"), m["a"], m.inspect =~ /WeakKeyMap/ ? 1 : 0] }
t("Symbol#slice") { [:abc.slice(1), :abc.slice(0, 2), :abc[1..], :abc.slice(5), :"".empty?, :a.empty?] }
t("Array#to_ary") { a = [1]; [a.to_ary.equal?(a), Class.new(Array).new([1]).to_ary.class.superclass] }
t("Hash#compact!") { h = {a: nil, b: 1}; [h.compact!, h, {a: 1}.compact!, h.to_hash.equal?(h), Class.new(Hash).new.to_hash.class.superclass] }
t("String#tr!") { s = +"hello"; [s.tr!("el", "ip"), s, s.tr!("z", "y"), +"hello".tr!("a-y", "b-z"), (+"hello").tr!("^l", "*"), (+"hello").tr!("a-y", "")] }
t("String#delete!") { s = +"hello"; [s.delete!("l"), s, s.delete!("z"), (+"hello").delete!("a-k", "^e"), (+"hello").delete!("")] }
t("String#count") { ["hello".count("l"), "hello".count("a-z", "^l"), "hello".count("lo", "o"), "hello".count(""), "hel^lo".count("^"), "he-llo".count("a\\-z"), "hello".count("^a-k")] }
t("String#dump") { ["a\nb\"\\".dump, "é".dump, "あ".dump, "\x01\e".dump, "#{1}\#{x}".dump, "\#$x \#@y #z".dump, "abc".dump.encoding.to_s, "é".dump.undump] }
t("clock_gettime") { [Process.clock_gettime(Process::CLOCK_MONOTONIC, :millisecond).class, Process.clock_gettime(Process::CLOCK_REALTIME, :second).class, Process.clock_gettime(Process::CLOCK_MONOTONIC, :float_millisecond).class, Process.clock_gettime(Process::CLOCK_MONOTONIC, :nanosecond).class, Process.clock_gettime(Process::CLOCK_PROCESS_CPUTIME_ID).class, Process.clock_gettime(Process::CLOCK_THREAD_CPUTIME_ID, :microsecond).class, Process.clock_gettime(Process::CLOCK_REALTIME, :float_microsecond).class, Process.clock_gettime(Process::CLOCK_MONOTONIC, :float_second).class] }
t("clock bad unit") { Process.clock_gettime(Process::CLOCK_MONOTONIC, :foo) }
t("Regexp.union") { [Regexp.union.inspect, Regexp.union("a.b").inspect, Regexp.union(/a/i, "b").inspect, Regexp.union(["x", "y"]).inspect, Regexp.union(/a/, /b/m).source] }
t("Regexp.timeout") { [Regexp.timeout, (Regexp.timeout = 1.5), Regexp.timeout] }
t("Process consts") { [Process::CLOCK_REALTIME, Process::CLOCK_MONOTONIC, Process::CLOCK_PROCESS_CPUTIME_ID, Process::CLOCK_THREAD_CPUTIME_ID] }
t("Float::DIG") { [Float::DIG, Float::MANT_DIG, Float::EPSILON.class] }
Kernel.puts 1
p Kernel.format("%d", 3), (Kernel.raise("x") rescue $!.message), (3.puts(1) rescue $!.class), (Object.puts rescue $!.class)
