# Set, loaded at the first use (the stubs are in structs.rs).  The members are the keys of a Hash in `@hash`.
class Set
  include Enumerable

  class << self
    # The stub only loaded this file; the real one is Class#new.
    remove_method :new
    def [](*ary) = new(ary)
  end

  def initialize(enum = nil, &block)
    @hash ||= {}
    return if enum.nil?
    if block
      __each_of(enum) { |o| add(block.call(o)) }
    else
      merge(enum)
    end
  end

  def initialize_copy(orig)
    super
    @hash = @hash.dup
    @__frozen = nil
  end

  def clone(freeze: nil)
    f = frozen?
    c = super()
    c.freeze if freeze.nil? ? f : freeze
    c
  end

  def __h = (@hash ||= {})
  private :__h

  def __each_of(enum, &blk)
    if enum.is_a?(Set)
      enum.each(&blk)
    elsif enum.respond_to?(:each_entry)
      enum.each_entry(&blk)
    elsif enum.respond_to?(:each)
      enum.each(&blk)
    else
      raise ArgumentError, "value must be enumerable"
    end
    self
  end
  private :__each_of

  def __modify
    raise FrozenError, "can't modify frozen #{self.class}: #{inspect}" if frozen?
  end
  private :__modify

  def __new_like
    n = self.class.new
    n.compare_by_identity if compare_by_identity?
    n
  end
  private :__new_like

  def __check_set(o)
    raise ArgumentError, "value must be a set" unless o.is_a?(Set)
  end
  private :__check_set

  # Objects have no frozen state yet (Kernel#freeze does nothing, no #frozen?): a Set keeps its own.
  def freeze
    @__frozen = true
    self
  end

  def frozen? = @__frozen == true

  def compare_by_identity
    __modify
    __h.compare_by_identity
    self
  end

  def compare_by_identity? = __h.compare_by_identity?

  def size = __h.size
  alias length size

  def empty? = __h.empty?

  def clear
    __modify
    __h.clear
    self
  end

  def replace(enum)
    __modify
    raise RuntimeError, "cannot replace set during iteration" if __h.__iterating?
    if enum.is_a?(Set)
      @hash = enum.instance_variable_get(:@hash).dup
    else
      ary = []   # read first: a non-enumerable raises before anything is lost
      __each_of(enum) { |o| ary << o }
      __h.clear
      ary.each { |o| @hash[o] = true }
    end
    self
  end

  def to_a = __h.keys

  def to_set(klass = Set, *args, &block)
    return self if instance_of?(Set) && klass == Set && block.nil? && args.empty?
    klass.new(self, *args, &block)
  end

  def flatten
    n = __new_like
    n.__send__(:__flatten_from, self, {})
    n
  end

  def __flatten_from(src, seen)
    raise ArgumentError, "tried to flatten recursive Set" if seen.key?(src.object_id)
    seen[src.object_id] = true
    src.each { |o| o.is_a?(Set) ? __flatten_from(o, seen) : add(o) }
    seen.delete(src.object_id)
  end
  private :__flatten_from

  def flatten!
    return nil unless any? { |o| o.is_a?(Set) }
    replace(flatten)
  end

  def include?(o) = __h.key?(o)
  alias member? include?
  alias === include?

  def superset?(set)
    __check_set(set)
    size >= set.size && set.all? { |o| include?(o) }
  end
  alias >= superset?

  def proper_superset?(set)
    __check_set(set)
    size > set.size && set.all? { |o| include?(o) }
  end
  alias > proper_superset?

  def subset?(set)
    __check_set(set)
    size <= set.size && all? { |o| set.include?(o) }
  end
  alias <= subset?

  def proper_subset?(set)
    __check_set(set)
    size < set.size && all? { |o| set.include?(o) }
  end
  alias < proper_subset?

  def <=>(set)
    return nil unless set.is_a?(Set)
    return 0 if self == set
    return -1 if proper_subset?(set)
    return 1 if proper_superset?(set)
    nil
  end

  def intersect?(set)
    case set
    when Set then size < set.size ? any? { |o| set.include?(o) } : set.any? { |o| include?(o) }
    else
      raise ArgumentError, "value must be enumerable" unless set.respond_to?(:each)
      set.any? { |o| include?(o) }
    end
  end

  def disjoint?(set) = !intersect?(set)

  def each(&block)
    return enum_for(:each) { size } unless block
    __h.each_key(&block)
    self
  end

  def add(o)
    __modify
    __h.__set_add(o)
    self
  end
  alias << add

  def add?(o) = include?(o) ? nil : add(o)

  def delete(o)
    __modify
    __h.delete(o)
    self
  end

  def delete?(o) = include?(o) ? delete(o) : nil

  def delete_if(&block)
    return enum_for(:delete_if) { size } unless block
    __modify
    __h.each_key { |o| __h.delete(o) if block.call(o) }
    self
  end

  def keep_if(&block)
    return enum_for(:keep_if) { size } unless block
    __modify
    __h.each_key { |o| __h.delete(o) unless block.call(o) }
    self
  end

  def reject!(&block)
    return enum_for(:reject!) { size } unless block
    n = size
    delete_if(&block)
    n == size ? nil : self
  end

  def select!(&block)
    return enum_for(:select!) { size } unless block
    n = size
    keep_if(&block)
    n == size ? nil : self
  end
  alias filter! select!

  def collect!(&block)
    return enum_for(:collect!) { size } unless block
    __modify
    ary = __h.__iter { to_a.map(&block) }
    __modify
    raise RuntimeError, "cannot replace set during iteration" if __h.__iterating?
    __h.clear
    ary.each { |o| @hash[o] = true }
    self
  end
  alias map! collect!

  def merge(*enums)
    __modify
    raise RuntimeError, "cannot add to set during iteration" if __h.__iterating?
    enums.each do |e|
      if e.is_a?(Set)
        e.each { |o| __h.__set_add(o) }
      else
        __each_of(e) { |o| add(o) }
      end
    end
    self
  end

  def subtract(enum)
    __modify
    __each_of(enum) { |o| delete(o) }
    self
  end

  def |(enum)
    raise ArgumentError, "value must be enumerable" unless enum.respond_to?(:each)
    dup.merge(enum)
  end
  alias + |
  alias union |

  def -(enum)
    raise ArgumentError, "value must be enumerable" unless enum.respond_to?(:each)
    dup.subtract(enum)
  end
  alias difference -

  def &(enum)
    raise ArgumentError, "value must be enumerable" unless enum.respond_to?(:each)
    n = __new_like
    __each_of(enum) { |o| n.add(o) if include?(o) }
    n
  end
  alias intersection &

  def ^(enum)
    raise ArgumentError, "value must be enumerable" unless enum.respond_to?(:each)
    if instance_of?(Set)   # CRuby orders the result differently for a subclass (it builds from `enum`)
      n = dup
      __each_of(enum) { |o| n.add(o) unless n.delete?(o) }
    else
      n = __new_like.merge(enum)
      each { |o| n.add(o) unless n.delete?(o) }
    end
    n
  end

  def ==(other)
    return true if equal?(other)
    other.is_a?(Set) && size == other.size && other.all? { |o| include?(o) }
  end

  # Order-independent (the Hash's own #hash here is not).
  def hash
    return 0 if @__hashing   # a cycle counts as 0, as CRuby's rb_hash does
    @__hashing = true
    begin
      to_a.inject(size) { |a, o| a ^ o.hash }
    ensure
      @__hashing = false
    end
  end

  def eql?(other) = self == other

  def reset
    __modify
    raise RuntimeError, "reset during iteration" if __h.__iterating?
    h = {}
    h.compare_by_identity if compare_by_identity?
    to_a.each { |o| h[o] = true }
    @hash = h
    self
  end

  def classify(&block)
    return enum_for(:classify) { size } unless block
    h = {}
    each { |o| (h[block.call(o)] ||= __new_like).add(o) }
    h
  end

  def divide(&func)
    return enum_for(:divide) { size } unless func
    if func.arity == 2
      items = to_a
      adj = items.map { |u| items.each_index.select { |j| func.call(u, items[j]) } }
      seen = {}
      comps = []
      items.each_index do |i|
        next if seen[i]
        reach = __reach(adj, i)
        comp = __new_like
        items.each_index do |j|
          next unless reach[j] && __reach(adj, j)[i]
          seen[j] = true
          comp.add(items[j])
        end
        comps << comp
      end
      __new_like.merge(comps)
    else
      Set.new(classify(&func).values)
    end
  end

  def __reach(adj, from)
    seen = { from => true }
    stack = [from]
    until stack.empty?
      adj[stack.pop].each { |v| (seen[v] = true; stack << v) unless seen[v] }
    end
    seen
  end
  private :__reach

  def join(sep = nil) = to_a.join(sep)

  def inspect
    kind = instance_of?(Set)
    return(kind ? "Set[...]" : "#<#{self.class}: {...}>") if @__inspecting
    @__inspecting = true
    begin
      s = to_a.map(&:inspect).join(", ")
      kind ? "Set[#{s}]" : "#<#{self.class}: {#{s}}>"
    ensure
      @__inspecting = false
    end
  end
  alias to_s inspect
end

module Enumerable
  def to_set(klass = Set, *args, &block) = klass.new(self, *args, &block)
end

class Range
  def to_set(klass = Set, *args, &block)
    raise RangeError, "cannot convert endless range to a set" if self.end.nil? && block.nil? && args.empty?
    klass.new(self, *args, &block)
  end
end
