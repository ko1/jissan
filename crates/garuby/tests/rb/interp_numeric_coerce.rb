def check
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

check { 7.fdiv(nil) }
check { 1 + :sym }
check { 1.5 * :"with space" }

o = Object.new
def o.method_missing(n, *r) = [n, r.size]
check { 10 - o }
check { 1.5 * o }

class IndirectCoercion
  private

  def method_missing(name, *args)
    return super unless name == :coerce
    [args[0], 2**64]
  end
end

p [(2**65) - IndirectCoercion.new, 1.5 * IndirectCoercion.new]
o = Object.new
def o.method_missing(*) = super
check { (2**64) + o }

def o.coerce(_)
  raise NoMethodError, "inside coerce"
end
check { 1 + o }

class ReportedCoercion < IndirectCoercion
  def respond_to?(name)
    "allocate".dup
    name == :coerce
  end

  private

  def respond_to_missing?(name, include_private)
    name == :coerce && include_private
  end
end
p((2**65) - ReportedCoercion.new)

def o.coerce(_) = nil
check { 1 <=> o }
check { (2**64) < o }
check { 1 + o }
