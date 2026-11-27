class A
  define_method(:boom) { |x| raise "boom #{x}" }
end
def call_it = A.new.boom(1)
call_it
