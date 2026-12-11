END { puts "end1" }
at_exit { puts "atexit" }
3.times { END { puts "once" } }
class H; def [](*a); (@h ||= {})[a]; end; def []=(*a); v = a.pop; (@h ||= {})[a] = v; end; end
h = H.new
x = [1, 2]
h[*x] ||= 5
p h[*x]
h[*x] += 1
p h[1, 2]
h[0, *x] &&= 3
p h[0, 1, 2]
a = [0, 0, 0, 0]
a[*[1]], a[*[2]] = 7, 8
p a
y = [3]
a[*y] ||= 9
p a
puts "main done"
