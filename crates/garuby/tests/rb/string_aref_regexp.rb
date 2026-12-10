s = "hello world 42"
p s[/o w/]
p s[/\d+/]
p s[/zzz/]
p s[/(\w+) (\w+)/, 1]
p s[/(\w+) (\w+)/, 2]
p s[/(\w+) (\w+)/, 0]
p s[/(\w+) (\w+)/, 3]
p s[/(?<a>\w+) (?<b>\w+)/, "b"]
p s[/(?<a>\w+) (?<b>\w+)/, :a]
p s.slice(/l+/)
p "日本語 abc"[/b./]
p "abc"[/b/]
p $~
p "abc"[/x/]
p $~
