# frozen_string_literal: true
# The handler of the interrupt stress modes: what it does cannot be seen in the program's output, but is
# what machine code must not take for granted after it.
$__int_n = 0
$__int_objs = []
trap(63) do
  $__int_n += 1
  case $__int_n % 6
  when 0 then GC.start
  when 1
    # every table of methods changes, for a moment an operator too
    class Integer
      alias __int_xor ^
      def ^(o) = __int_xor(o)
      alias ^ __int_xor
      remove_method :__int_xor
    end
  when 2
    Object.class_eval { def __int_added = 1 }
    Object.__send__(:remove_method, :__int_added)
  when 3
    # shapes: objects of the program's classes that its constants and globals hold
    o = TOPLEVEL_BINDING.receiver
    o.instance_variable_set(:"@__int#{$__int_n % 50}", 1)
  when 4
    Array.new(50) { |i| [i, i.to_s] }
  when 5
    Object.const_set(:INT_STRESS, $__int_n) unless Object.const_defined?(:INT_STRESS)
    Object.__send__(:remove_const, :INT_STRESS)
  end
end
