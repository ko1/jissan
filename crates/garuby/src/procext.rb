# Proc#>> / #<< / #curry and Method's, loaded at the first call of one of them (the stubs are in proc.rs).
class Proc
  def >>(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    body = proc { |*a, &b| g.call(f.call(*a, &b)) }
    lambda? ? lambda(&body) : body
  end

  def <<(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    body = proc { |*a, &b| f.call(g.call(*a, &b)) }
    lambda? ? lambda(&body) : body
  end

  def curry(n = nil)
    ar = arity
    req = ar < 0 ? -ar - 1 : ar
    if lambda?
      if n
        if ar < 0 ? n < req : n != req
          raise ArgumentError, "wrong number of arguments (given #{n}, expected #{req}#{'+' if ar < 0})"
        end
      else
        n = req
      end
    else
      n ||= req
    end
    __curry_with(n, [])
  end

  def __curry_with(n, got)
    f = self
    body = proc { |*a| args = got + a; args.size >= n ? f.call(*args) : f.__curry_with(n, args) }
    lambda? ? lambda(&body) : body
  end
end

class Method
  def >>(g) = to_proc >> g
  def <<(g) = to_proc << g
  def curry(*n) = to_proc.curry(*n)
end
