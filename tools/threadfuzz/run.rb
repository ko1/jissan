# run.rb --garuby BIN --out DIR [--modes a,b] [--jobs N] [--spin] FROM TO: the programs of gen.rb in many modes against CRuby.
# Prints each seed and mode that differs, crashes or does not end (what the Threads wait for is in DIR/<seed>.<mode>.err),
# (exit 99: the watchdog, docs/threads.md 10), and a line of counts.  Exit 1 if there was one.
require "fileutils"
garuby = out = nil
modes = nil
jobs = 2
spin = nil # an endless loop of the core in every program
args = []
until ARGV.empty?
  case a = ARGV.shift
  when "--garuby" then garuby = File.expand_path(ARGV.shift)
  when "--out" then out = File.expand_path(ARGV.shift)
  when "--modes" then modes = ARGV.shift.split(",")
  when "--spin" then spin = "spin"
  when "--jobs" then jobs = ARGV.shift.to_i
  else args << a.to_i
  end
end
abort "usage: run.rb --garuby BIN --out DIR [--modes a,b] FROM TO" unless garuby && out && args.size == 2
RUBY = ENV["RUBY"] || File.expand_path("~/ruby/install/master/bin/ruby")
JIT = { "GARUBY_JIT" => "1", "GARUBY_JIT_CHECK" => "1" }
ALL = {
  "plain" => {},
  "stress" => { "GARUBY_THREAD_STRESS" => "SEED" },
  "gc" => { "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_GC_STRESS" => "7" },
  "int" => { "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_INT_STRESS" => "13" },
  "jit" => JIT,
  "jit1" => JIT.merge("GARUBY_JIT_THRESHOLD" => "1", "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_INT_STRESS" => "7"),
  "jit30" => JIT.merge("GARUBY_THREAD_STRESS" => "SEED", "GARUBY_INT_STRESS" => "31"),
  "jit-exit" => JIT.merge("GARUBY_JIT_THRESHOLD" => "3", "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_JIT_EXIT_STRESS" => "5", "GARUBY_INT_STRESS" => "11"),
  "jit-gc" => JIT.merge("GARUBY_JIT_THRESHOLD" => "1", "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_GC_STRESS" => "11", "GARUBY_INT_STRESS" => "17"),
  # (for a checking build: `--features garuby/gc_check`)
  "calls" => { "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_GC_STRESS" => "3", "GARUBY_GC_STRESS_CALLS" => "1", "GARUBY_GC_BACKING" => "fresh-ranges" },
  "jit-calls" => JIT.merge("GARUBY_JIT_THRESHOLD" => "1", "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_GC_THRESHOLD_MIN" => "4096", "GARUBY_GC_STRESS_CALLS" => "1", "GARUBY_INT_STRESS" => "23"),
  "locals" => { "GARUBY_THREAD_STRESS" => "SEED", "GARUBY_CHECK_LOCALS" => "1", "GARUBY_GC_STRESS" => "19" },
}
modes ||= ALL.keys - %w[calls jit-calls]
FileUtils.mkdir_p(out)
LIMIT = Integer(ENV["LIMIT"] || 60)
# (the C extension of the programs, for both: without it nothing is run)
EXT = ENV["THREADFUZZ_EXT"] = "#{out}/ext"
[{ "RUBY" => RUBY }, { "RUBY" => nil }].each do |e|
  system(e, File.join(__dir__, "../../crates/garuby/cext/build.sh"), EXT, "thrfuzz", File.join(__dir__, "thrfuzz.c"), out: File::NULL) or abort "threadfuzz: thrfuzz.c does not build for #{e["RUBY"] ? "CRuby" : "garuby"}"
end
def cap(env, *cmd, o, e) = system(env, "systemd-run", "--user", "--scope", "-q", "-p", "MemoryMax=4G", "-p", "MemorySwapMax=0", "timeout", "-s", "KILL", LIMIT.to_s, *cmd, in: File::NULL, out: o, err: e)
gen = File.join(__dir__, "gen.rb")
work = Queue.new
(args[0]..args[1]).each { |s| work << s }
work.close
runs = 0
bad = []
slow = []
lock = Mutex.new
jobs.times.map do
  Thread.new do
    while (s = work.pop)
      f = "#{out}/#{s}.rb"
      system(RUBY, gen, s.to_s, *spin, out: f)
      t = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      cap({}, RUBY, f, "#{out}/#{s}.exp", "#{out}/#{s}.experr")
      ruby_ok = $?.success?
      t = Process.clock_gettime(Process::CLOCK_MONOTONIC) - t
      want = File.binread("#{out}/#{s}.exp")
      # (CRuby loses bytes when two Threads read one IO now and then: what must hold is that none is lost)
      want = want.gsub(/^(shared_io \d+) false$/, '\1 true')
      unless ruby_ok && want.include?("\nend ")
        lock.synchronize { puts "seed #{s}: CRuby itself failed" }
        next
      end
      if t > LIMIT / 4
        # (Threads that compute beside many a `Thread.pass`: near the limit a garuby that is as slow would be an error)
        lock.synchronize { slow << s }
        FileUtils.rm_f([f, "#{out}/#{s}.exp", "#{out}/#{s}.experr"])
        next
      end
      fine = true
      modes.each do |m|
        o, e = "#{out}/#{s}.#{m}.out", "#{out}/#{s}.#{m}.err"
        env = ALL.fetch(m).transform_values { |v| v == "SEED" ? s.to_s : v }.merge("GARUBY_GC_QUIET" => "1", "GARUBY_THREAD_WATCH" => "1")
        cap(env, garuby, f, o, e)
        st = $?
        same = File.binread(o) == want && !File.binread(e).include?("panicked at")
        lock.synchronize do
          runs += 1
          unless same
            fine = false
            bad << [s, m]
            puts "seed #{s} #{m}: #{st.success? ? "differs" : "exit #{st.exitstatus || st.termsig}"}"
          end
        end
        FileUtils.rm_f([o, e]) if same
      end
      FileUtils.rm_f([f, "#{out}/#{s}.exp", "#{out}/#{s}.experr"]) if fine
    end
  end
end.each(&:join)
puts "threadfuzz: #{runs} runs, #{bad.size} bad"
puts "left out, CRuby needs more than #{LIMIT / 4} s: #{slow.size}#{" (#{slow.sort.join(" ")})" unless slow.empty?}"
exit bad.empty?
