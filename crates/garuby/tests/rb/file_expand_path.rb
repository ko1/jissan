p File.expand_path("/a/b/../c//d/./e")
p File.expand_path("/")
p File.expand_path("/..")
p File.expand_path("b/c", "/a")
p File.expand_path("../b", "/a/x")
p File.expand_path("b", "/a/../c/")
p File.expand_path("x", "/a") == "/a/x"
p File.expand_path("a").start_with?("/")
p File.expand_path("a") == File.expand_path("./a")
p File.expand_path("/a/b/")
p File.absolute_path("/a/./b")
p File.absolute_path("b", "/a")
p File.absolute_path("~x", "/a")
begin; File.expand_path(1); rescue TypeError => e; p e.message; end
begin; File.expand_path(nil); rescue TypeError => e; p e.message; end
o = Object.new
def o.to_path = "/z/../y"
p File.expand_path(o)
begin; File.expand_path("~nosuchuser_zz"); rescue ArgumentError => e; p e.message; end
p File.expand_path("~") == ENV["HOME"]
p File.expand_path("~/q") == ENV["HOME"] + "/q"
