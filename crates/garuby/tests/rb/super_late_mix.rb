# `super` in a method of a module while that module is mixed in at other places of the ancestors too: before,
# after, above, below; in a method that runs, a lambda or a Proc made before, a suspended Fiber, a Method object.
# A line for each way of running, with a word for each way of mixing.
def world(how)
  m = Module.new do
    def r = (yield; [:M, super() { }])
    def bl = [1].map { yield; [:M, super() { }] }[0]
    def en = (begin; yield; ensure; $e = [:M, super() { }]; end; $e)
    def l = -> { [:M, super()] }
    def ll = -> { -> { [:M, super()] } }
    def pr(&b) = proc { [:M, super() { }] }
    def fb = Fiber.new { Fiber.yield; [:M, super()] }
    def fr = (Fiber.yield; [:M, super()])
    def mo = [:M, super()]
    def ie(o) = o.instance_exec { yield; [:M, super(self) { }] }
    define_method(:dm) { |&b| b.call; [:M, super() { }] }
    define_method(:dl) { -> { [:M, super()] } }
  end
  names = %i[r bl en l ll pr fb fr mo dm dl]
  top = Class.new { names.each { |n| define_method(n) { |&b| [:T] } }; define_method(:ie) { |o, &b| [:T] } }
  mk = ->(sup, tag) { Class.new(sup) { names.each { |n| define_method(n) { |&b| [tag, super(&b)] }  if tag == :A }; define_method(:ie) { |o, &b| [tag, super(o, &b)] } if tag == :A } }
  a = mk.(top, :A); b = mk.(a, :B); d = mk.(b, :D)
  b.__send__(how, m)
  [m, top, a, b, d]
end
MIXES = {
  sup_inc: ->(m, t, a, b, d) { a.include m }, sup_pre: ->(m, t, a, b, d) { a.prepend m }, top_inc: ->(m, t, a, b, d) { t.include m }, top_pre: ->(m, t, a, b, d) { t.prepend m },
  sub_inc: ->(m, t, a, b, d) { d.include m }, sub_pre: ->(m, t, a, b, d) { d.prepend m }, own_inc: ->(m, t, a, b, d) { b.include m }, own_pre: ->(m, t, a, b, d) { b.prepend m },
  all: ->(m, t, a, b, d) { [t, a, b, d].each { |k| k.prepend m } }, via: ->(m, t, a, b, d) { n = Module.new { include m }; a.include n; d.prepend n },
  other: ->(m, t, a, b, d) { b.prepend Module.new; a.include Module.new }, inner: ->(m, t, a, b, d) { m.include Module.new { def r = [:I, super]; def l = [:I, super]; def dm = [:I, super] } },
  none: ->(m, t, a, b, d) { },
}
RUNS = {
  r: ->(o, x) { o.r(&x) }, bl: ->(o, x) { o.bl(&x) }, en: ->(o, x) { o.en(&x) }, dm: ->(o, x) { o.dm(&x) },
  l: ->(o, x) { l = o.l; x.call; l.call }, l_twice: ->(o, x) { l = o.l; l.call; x.call; l.call }, ll: ->(o, x) { l = o.ll; x.call; l.call.call }, ll2: ->(o, x) { l = o.ll.call; x.call; l.call },
  pr: ->(o, x) { l = o.pr; x.call; l.call }, pr_block: ->(o, x) { l = o.pr; x.call; [1].map(&l)[0] }, dl: ->(o, x) { l = o.dl; x.call; l.call },
  fb: ->(o, x) { f = o.fb; f.resume; x.call; f.resume }, fr: ->(o, x) { f = Fiber.new { o.fr }; f.resume; x.call; f.resume },
  mo: ->(o, x) { m = o.method(:mo); x.call; m.call }, mo_super: ->(o, x) { m = o.method(:mo); x.call; m.super_method&.call },
  um: ->(o, x) { m = o.class.instance_method(:mo); x.call; m.bind(o).call }, after: ->(o, x) { x.call; o.mo },
  ie: ->(o, x) { o.ie(o.class.new, &x) }, ie_sub: ->(o, x) { o.ie(o.class.superclass.new, &x) },
}
%i[include prepend].each do |how|
  RUNS.each do |rn, run|
    [3, 4].each do |at|
      row = MIXES.map do |mn, mix|
        w = world(how)
        v = begin; run.(w[at].new, -> { mix.(*w) }); rescue NoMethodError, TypeError => e; e.class; end
        "#{mn}=#{v.inspect.delete(' ').gsub(/#<[^>]*>/, 'P')}"
      end
      puts "#{how} #{at == 3 ? 'B' : 'D'} #{rn}: #{row.join(' ')}"
    end
  end
end
