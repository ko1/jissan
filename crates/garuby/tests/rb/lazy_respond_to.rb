# respond_to? / method_defined? of a method of a lazily loaded core source is true before its first call.
p "".respond_to?(:ord)
p String.method_defined?(:ord)
p Array.method_defined?(:no_such_thing_xyz)
p [].respond_to?(:no_such_thing_xyz)
