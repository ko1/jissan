class Foo
  def bar; end
end
l = Foo.instance_method(:bar).source_location
p [File.basename(l[0]), l[1]]
l = Foo.new.method(:bar).source_location
p l[1]
p 1.method(:+).source_location
