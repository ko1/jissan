# frozen_string_literal: true
# The handler of the interrupt stress modes: what it does cannot be seen in the program's output, but is
# what machine code must not take for granted after it.  It uses no operator and no `===`: the programs
# redefine those, and count the calls.
$__int_ivars = Array.new(40) { |i| :"@__int#{i}" }
$__int_todo = [
  -> { GC.start },
  -> { # every table of methods changes, for a moment an operator too
    # (unless the program took it away)
    next unless Integer.method_defined?(:^, false)
    class Integer
      alias __int_xor ^
      def ^(o) = __int_xor(o)
      alias ^ __int_xor
      remove_method :__int_xor
    end
  },
  -> { Object.class_eval { def __int_added = 1 }; Object.__send__(:remove_method, :__int_added) },
  -> { # the shape of `self` of the top level
    $__int_ivars.push($__int_ivars.shift)
    TOPLEVEL_BINDING.receiver.instance_variable_set($__int_ivars.first, 1)
  },
  -> { # the class and the shape of the program's objects (`$objs`), which may be `self` where this comes
    if $objs
      for o in $objs
        begin
          o.singleton_class
          o.instance_variable_set(:@__int, 1)
          o.remove_instance_variable(:@__int)
        rescue TypeError, FrozenError
        end
      end
    end
  },
  -> { Array.new(50) { [nil, "x".dup] } },
  -> { Object.const_set(:INT_STRESS, nil); Object.__send__(:remove_const, :INT_STRESS) },
]
trap(63) do
  $__int_todo.push($__int_todo.shift)
  $__int_todo.first.call
end
