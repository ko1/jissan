#!/usr/bin/env ruby
# frozen_string_literal: true
# The per-file baseline of CRuby's own tests (tools/upstream/run.rb's spec.tsv / btest.tsv).
#   baseline.rb make OUT RUN.tsv RUN.tsv..   a baseline from runs of one binary on one revision (two or more:
#                                            a file whose runs differ gets a range, pass_min .. pass_max)
#   baseline.rb check BASE RUN.tsv [AGAIN.tsv]  exit 1 if a file is worse than BASE; lists the better ones.
#                                            Exit 2 if the revisions differ (nothing is compared silently).
#   baseline.rb raise BASE RUN.tsv           BASE with the better files raised (and new files added)
# "pass" of a file is examples - failures - errors (at least 0: a hook error counts too); a run with no count is -1.  A file is worse if its pass is
# below pass_min, better if above pass_max (run.rb reports failures and errors as one number).
BASE_COLS = %w[file tests failed pass_min pass_max].freeze

def read_tsv(path)
  head = []
  rows = {}
  File.foreach(path, chomp: true) do |l|
    if l.start_with?('#')
      head << l
      next
    end
    c = l.split("\t", -1)
    rows[c[0]] = c
  end
  [head, rows]
end

def rev_of(head) = head.first.to_s[/CRuby (\h{40})/, 1]
def pass_of(c) = c[1] == "-" ? -1 : [c[1].to_i - c[2].to_i, 0].max

def make(out, runs)
  heads = runs.map { |r| read_tsv(r) }
  revs = heads.map { |h, _| rev_of(h) }.uniq
  abort "the runs are of different revisions: #{revs}" if revs.size != 1 || revs[0].nil?
  files = heads.flat_map { |_, rows| rows.keys }.uniq.sort
  File.open(out, 'w') do |io|
    garuby = `git -C #{__dir__} rev-parse --short HEAD`.strip
    io.puts heads[0][0][0].sub(/, \/.*\z/, ", garuby #{garuby} (the binary of the tree), #{Time.now.strftime('%F')}"), "# runs: #{runs.size}; pass = examples - failures - errors, -1 = no count"
    io.puts "# #{BASE_COLS.join("\t")}"
    files.each do |f|
      cs = heads.map { |_, rows| rows[f] }
      abort "#{f} is not in every run" if cs.any?(&:nil?)
      ps = cs.map { pass_of(_1) }
      io.puts [f, cs[0][1], cs[0][2], ps.min, ps.max].join("\t")
    end
  end
end

def compare(base, run, again = nil)
  bh, br = read_tsv(base)
  rh, rr = read_tsv(run)
  rr = rr.merge(read_tsv(again)[1]) if again   # the files run again alone replace the first run's
  rb = rev_of(bh)
  rn = rev_of(rh)
  if rb != rn
    puts "REVISION DIFFERS: baseline of CRuby #{rb}, this run of #{rn}: not compared (run.rb --rev #{rb})"
    return :rev
  end
  worse = []
  better = []
  br.each do |f, b|
    r = rr[f]
    if r.nil?
      worse << [f, "missing from the run (baseline pass #{b[3]})"]
      next
    end
    p = pass_of(r)
    lo = b[3].to_i
    hi = b[4].to_i
    worse << [f, "pass #{p} < baseline #{lo}#{"..#{hi}" if hi != lo}  (#{r[1]} examples, #{r[2]} failed; baseline #{b[1]}, #{b[2]})#{" #{r[3]}" if p < 0}"] if p < lo
    better << [f, "pass #{p} > baseline #{hi}"] if p > hi
  end
  added = (rr.keys - br.keys).sort
  [worse, better, added, br.size, rr, bh]
end

mode, base, run, again = ARGV
case mode
when 'make'
  make(ARGV[1], ARGV[2..])
when 'check', 'raise'
  abort File.foreach(__FILE__).drop(2).take(9).join unless base && run
  res = compare(base, run, again)
  exit 2 if res == :rev
  worse, better, added, n, rr, bh = res
  if mode == 'raise'
    _, br = read_tsv(base)
    rr.each do |f, r|
      p = pass_of(r)
      b = br[f]
      br[f] = [f, r[1], r[2], p.to_s, p.to_s] if b.nil? || p > b[4].to_i
    end
    File.open(base, 'w') do |io|
      io.puts bh
      br.keys.sort.each { |f| io.puts br[f].join("\t") }
    end
    puts "raised #{better.size} files, added #{added.size}"
    exit 0
  end
  puts "#{n} files in the baseline: #{worse.size} worse, #{better.size} better, #{added.size} not in the baseline"
  worse.each { |f, m| puts "WORSE  #{f}: #{m}" }
  better.each { |f, m| puts "better #{f}: #{m}" }
  added.each { |f| puts "new    #{f}" }
  puts "to raise the baseline: ruby #{$0} raise #{base} #{run}" unless better.empty? && added.empty?
  exit(worse.empty? ? 0 : 1)
else
  abort File.foreach(__FILE__).drop(2).take(9).join
end
