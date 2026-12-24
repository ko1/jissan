#!/usr/bin/env ruby
# frozen_string_literal: true
# jitfuzz runner: `ruby run.rb --garuby BIN --out DIR FROM TO` generates the programs of the seeds
# FROM..TO, runs each under CRuby and the modes of garuby (lib.rb) and keeps what differs.
require 'optparse'
require_relative 'lib'

opt = { jobs: 2, timeout: 10, out: nil, garuby: nil, quiet: false, step: 1 }
OptionParser.new do |o|
  o.banner = 'usage: run.rb --garuby BIN --out DIR [--jobs N] [--timeout SEC] [--step N] FROM TO'
  o.on('--garuby BIN') { |v| opt[:garuby] = v }
  o.on('--out DIR') { |v| opt[:out] = v }
  o.on('--jobs N', Integer) { |v| opt[:jobs] = v }
  o.on('--timeout SEC', Integer) { |v| opt[:timeout] = v }
  o.on('--step N', Integer, 'every Nth seed (25: one family)') { |v| opt[:step] = v }
  o.on('--quiet') { opt[:quiet] = true }
end.parse!
from, to = ARGV.map { |x| Integer(x) }
abort 'usage: run.rb --garuby BIN --out DIR FROM TO' unless from && to && opt[:garuby] && opt[:out]
abort 'jitfuzz: at most 2 jobs (a shared machine)' if opt[:jobs] > 2

out = File.expand_path(opt[:out])
FileUtils.mkdir_p(File.join(out, 'found'))
runner = JitFuzz::Runner.new(garuby: opt[:garuby], timeout: opt[:timeout])
queue = Queue.new
(from..to).step(opt[:step]) { |s| queue << s }
lock = Mutex.new
counts = Hash.new(0)
keys = Hash.new { |h, k| h[k] = [] }
done = 0
t0 = Time.now
log = File.open(File.join(out, 'log.txt'), 'a')
log.puts "# run #{from}..#{to} garuby=#{opt[:garuby]} at #{Time.now.utc}"

workers = Array.new(opt[:jobs]) do |w|
  Thread.new do
    dir = File.join(out, "work#{w}")
    FileUtils.mkdir_p(dir)
    while (seed = (queue.pop(true) rescue nil))
      File.write(File.join(dir, 't.rb'), JitFuzz.generate(seed))
      res, found = runner.evaluate(dir)
      if found.any? { |c, m, _| m == 'jit1-gc' && c == :jit }
        # is it the JIT, or GC stress alone?
        res2, f2 = runner.evaluate(dir, only: %w[gc jit1-gc])
        res = res.merge(res2)
        gc_only = f2.none? { |c, m, _| m == 'jit1-gc' && c == :jit }
        found = found.reject { |c, m, _| m == 'jit1-gc' && c == :jit } if gc_only
        found += f2.select { |c, m, _| m == 'gc' }
      end
      lock.synchronize do
        done += 1
        counts[:total] += 1
        counts[:clean] += 1 if found.empty?
        found.map(&:first).uniq.each { |c| counts[c] += 1 }
        found.each do |cls, mode, key|
          log.puts "#{seed} #{cls} #{mode} #{key}"
          keys[[cls, key]] << seed
        end
        log.flush
        worth = found.reject { |c, _, _| c == :invalid || c == :slow }
        unless worth.empty?
          cls = worth.map(&:first).min_by { |c| %i[crash jit timeout gc noopt interp interp_stderr].index(c) }
          keep = cls != :interp && cls != :interp_stderr || worth.all? { |c, _, k| keys[[c, k]].size <= 3 }
          if keep
            d = File.join(out, 'found', cls.to_s)
            FileUtils.mkdir_p(d)
            FileUtils.cp(File.join(dir, 't.rb'), File.join(d, "#{seed}.rb"))
            File.write(File.join(d, "#{seed}.txt"), JitFuzz.report(res, found))
          end
        end
        if !opt[:quiet] && done % 200 == 0
          warn "#{done} programs, #{(Time.now - t0).round}s: #{counts.map { |k, v| "#{k} #{v}" }.join(', ')}"
        end
      end
    end
  end
end
trap('TERM') { queue.clear }
workers.each(&:join)

File.open(File.join(out, 'summary.txt'), 'a') do |f|
  f.puts "# seeds #{from}..#{to}, #{(Time.now - t0).round}s"
  f.puts counts.map { |k, v| "#{k} #{v}" }.join(', ')
  keys.sort_by { |(c, _), v| [c.to_s, -v.size] }.each do |(c, k), seeds|
    f.puts "#{c}\t#{seeds.size}\t#{seeds.first(5).join(',')}\t#{k}"
  end
end
puts counts.map { |k, v| "#{k} #{v}" }.join(', ')
puts 'JITFUZZ_DONE'
