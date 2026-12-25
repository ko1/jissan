# frozen_string_literal: true

module JitFuzz
  # `hash_mix`: Hashes (docs/hash.md) under random operations, with keys of many kinds: some of one hash, and some whose
  # `hash`, `eql?`, `==` or `inspect` deletes from the Hash that is looked at, adds so many keys that it is laid out anew,
  # clears it, raises, leaves by a throw, or collects.  Every step prints what is there, for CRuby to say what is right.
  class HashMix
    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @r = Random.new(seed ^ 0x2545F491)
      @seed = seed
    end

    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n

    KEYS = { 'sym' => ':"s#{i}"', 'int' => 'i', 'str' => '"k#{i}"', 'flo' => 'i / 4.0', 'arr' => '[i, :a]', 'big' => '2**64 + i', 'col' => 'Col.new(i)', 'evil' => 'Evil.new(i)', 'evil2' => 'Evil.new(i)', 'own' => 'Own.new(i)', 'mix' => '[nil, true, 0.0, -0.0, 0, 1, 1.0, "s", :s, Float::NAN][i % 10]' }.freeze

    # What a key does to the Hash when it is asked.
    ACTS = ['h.delete(:"s1")', '20.times { |j| h.delete(j) }', '40.times { |j| h[:"n#{j}"] = j }', '20.times { |j| h.delete(j); h.delete(:"s#{j}") }; 60.times { |j| h[:"n#{j}"] = j }', '30.times { |j| h[:t] = j; h.delete(:t) }',
            'h.clear', 'h.freeze', 'raise "ask"', 'throw :out, :thrown', 'GC.start', 'h.rehash', 'h[:new] = 1', 'h.shift', 'h.compact!', 'h.replace({a: 1})', '$n += 1'].freeze

    # Steps that ask a key as often as CRuby does (which asks `eql?` when it copies, too): in these it may act.
    ONCE = /\Ah\[(?!:)[^=]*\]( = i)?\z|\Ah\.(delete|key\?|fetch)\(|\Ah\.(inspect|shift|first)|\Ah\.each|\Ah\.keep_if|\Ah\.transform_values!|\Ah\.rehash/

    def step
      k = pk('key.(rand_)', 'key.(rand_)', 'key.(rand_)', 'h.keys[rand_ % (h.size + 1)]')
      pk("h[#{k}] = i", "h[#{k}] = i", "h[#{k}] = i", "h.delete(#{k})", "h.delete(#{k})", "h[#{k}]", "h.key?(#{k})", "h.fetch(#{k}, :none)", 'h.shift', '(h.size / 2).times { h.delete(h.keys.last) }', '(k = key.(rand_); v = h.delete(k); h[k] = v)', '3.times { |j| h[key.(j)] = j }',
         'h.size', 'h.dup == h', 'h == h.dup', 'h.eql?(h.dup)', 'h.hash == h.dup.hash', 'h.inspect', 'h.to_a.size', 'h.first', 'h.update(h)', 'h.update(h.dup)', 'h.merge(h).size', "h.merge({#{pk('1 => 2', ':s1 => 3', '"k1" => 4')}}) { |*a| a.size }.size", '{**h}.size',
         "h.except(#{k}).size", "h.slice(#{k}).size", 'h.select { |_, v| v }.size', 'h.reject { |_, v| v }.size', 'h.transform_values { 1 }.size', 'h.compact.size', 'h.rehash.size', 'h.to_h { |a, b| [b, a] }.size', 'h.invert.size', 'h.values_at(1, :s1).size',
         'h.each { |a, b| h.delete(a) if i.even? }.size', 'h.each { |a, b| h[:"e#{i}"] = 1 }.size', 'h.each { |a, b| h[a] = i }.size', 'h.delete_if { |_, v| v.to_s.sum % 3 == 0 }.size', 'h.keep_if { |a, _| h.delete(a); true }.size', 'h.transform_values! { |v| i }.size',
         'h.select! { |a, _| h[:add] = 1 }.class', 'h.value?(3)', 'h.key(3).class', 'h.min_by { |_, v| v.to_s }.class', 'h.sort_by { |_, v| v.to_s }.size', 'h.group_by { |_, v| v.class }.size', 'h.replace(h.dup).size', 'h.keys.uniq.size', '(h.keys | h.keys).size', 'h.each_key { |k| break k }.class',
         '(h = h.dup).size', 'h.clear.size', 'h.compare_by_identity.size', 'h.count { |_, v| v }', 'h.any? { |_, v| v == 5 }', 'h.sum { |_, v| 1 }', '(h.default = 7)')
    end

    def generate
      ks = Array.new(pk(1, 1, 2)) { pk(*KEYS.keys, 'evil', 'evil2', 'col') }
      o = ["# jitfuzz seed=#{@seed} family=hash_mix", '$VERBOSE = nil; $n = 0; $on = false']
      o << 'class Col; attr_reader :n; def initialize(n) = @n = n; def hash = 7; def eql?(o) = Col === o && o.n == @n; def inspect = "C#{@n}"; end'
      o << 'class Own; attr_reader :n; def initialize(n) = @n = n; def hash = (super; @n.hash); def eql?(o) = super || Own === o && o.n == @n; def inspect = "O#{@n}"; end'
      # (each acts once a step: how often a key is asked is not the same in every implementation)
      acts = %w[hash eql? == inspect].map { |m| [m, pct(m == 'eql?' ? 80 : 30) ? pk(*ACTS) : '0'] }
      o << 'class Evil; attr_reader :n; def initialize(n) = @n = n'
      acts.each do |m, a|
        body = { 'hash' => "#{pk('7', '@n % 3', '@n.hash')}", 'eql?' => 'Evil === o && o.n == @n', '==' => 'Evil === o && o.n == @n', 'inspect' => '"E#{@n}"' }[m]
        o << "def #{m}#{%w[eql? ==].include?(m) ? '(o)' : ''} = (r = #{body}; act(:#{m.delete('?').sub('==', 'eq')}) if $on; r)"
      end
      o << 'def act(w)' << '$on = false' << 'h = $h' << 'case w'
      acts.each { |m, a| o << "when :#{m.delete('?').sub('==', 'eq')} then #{a}" }
      o << 'end' << 'end' << 'end'
      o << "key = ->(i) { #{ks.size == 1 ? KEYS[ks[0]] : "i.even? ? #{KEYS[ks[0]]} : #{KEYS[ks[1]]}"} }"
      o << "def try\ncatch(:out) { yield }\nrescue StandardError => x\n[x.class, x.message.gsub(/0x\\h+/, '0x')[0, 70]]\nend"
      o << 'x = 12345' << "rand_ = 0" << 'h = {}' << "#{pk(0, 3, 7, 8, 9, 20, 40)}.times { |i| h[key.(i)] = i }"
      n = @r.rand(6..12)
      # (what is there is what a lookup finds, at each turn)
      o << 'def sound(h) = h.keys.all? { |k| (Float === k && k.nan?) || h.key?(k) }'
      o << 'i = 0' << "while i < #{pk(20, 40, 60)}"
      n.times do |j|
        o << "x = (x * 1103515245 + 12345) & 0x7fffffff; rand_ = (x >> 8) % #{pk(4, 9, 12, 30)}"
        st = step
        o << "$h = h; $on = #{pct(70) && st.match?(ONCE)}; r = try { #{st} }; $on = false"
        o << "h = $h if h.frozen?; puts \"#{j} \#{i} \#{String === r ? r[0, 300] : r.class == Hash ? r.size : r.inspect[0, 200]} \#{h.size} \#{h.keys.size} \#{h.keys.last.inspect} \#{h.values.last.inspect}\" if i < 6 || i % 7 == 0"
      end
      o << "puts \"lost \#{i}\" unless sound(h)"
      o << "h = {}; #{pk(3, 9, 12)}.times { |q| h[key.(q)] = q } if h.empty? || h.size > 200"
      "#{(o << 'i += 1' << 'end' << 'puts h.size').flatten.join("\n")}\n"
    end
  end
end
