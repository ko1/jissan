# Module#name of a singleton class is nil (inspect shows #<Class:...>)
class A; class << self; p name; end; end
p A.singleton_class.name, A.singleton_class.inspect, Object.new.singleton_class.name, String.singleton_class.name, Class.new.name
p A.singleton_class.ancestors.first(2).map { |c| c.name }
