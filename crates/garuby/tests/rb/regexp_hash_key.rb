p(/x/.hash == /x/.hash, /x/.hash == /x/i.hash)
h = {}
3.times { h[/ab+/] = 1 }
h[/ab+/i] = 2
p h.size, h[/ab+/], h[/ab+/i], h[/ab/]
p [/a/, /a/, /b/].uniq.size
