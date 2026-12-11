p 1.0.respond_to?(:next_float), "".respond_to?(:setbyte), {}.respond_to?(:default_proc), respond_to?(:sleep, true)
begin
  Object.new.include(Comparable)
rescue NoMethodError => e
  p e.class
end
