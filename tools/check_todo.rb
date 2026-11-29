#!/usr/bin/env ruby
# Reports bookkeeping slips in docs/todo.md; exits 1 if there are any. Writes nothing.
#  - an item whose text says **済み** but is not moved to docs/done.md (it should be `- [x]` there)
#  - a `- [x]` item still in todo.md (move it to done.md)
#  - `要確認（stale?）` marks (the lead checks the fact, then moves the item or drops the mark)
root = File.expand_path("..", __dir__)
lines = File.readlines("#{root}/docs/todo.md", chomp: true)
problems = []
lines.each_with_index do |l, i|
  n = i + 1
  next unless l =~ /\A\s*- /
  if l.include?("**済み**")
    problems << "#{n}: says **済み** but is still in todo.md: #{l.strip[0, 80]}"
  elsif l =~ /\A\s*- \[x\]/
    problems << "#{n}: [x] item still in todo.md: #{l.strip[0, 80]}"
  end
end
stale = lines.each_with_index.select { |l, _| l.include?("要確認（stale?）") }
stale.each { |l, i| problems << "#{i + 1}: 要確認（stale?） not resolved: #{l.strip[0, 80]}" }
puts problems
puts "todo bookkeeping: #{problems.size} problem(s) (#{stale.size} stale marks)"
exit(problems.empty? ? 0 : 1)
