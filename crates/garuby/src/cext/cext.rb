# The Ruby side of a C function that is a block (gcext.c `cblock_new`), loaded with the first C extension.
module GarubyCext
  # `cb`: the function and its data; `own`: the block of the C method that made it.
  def self.make(cb, own, lambda)
    if lambda
      lambda { |*a, **kw, &b| GarubyCext.call(cb, a, kw, b, &own) }
    else
      proc { |*a, **kw, &b| GarubyCext.call(cb, a, kw, b, &own) }
    end
  end
end
