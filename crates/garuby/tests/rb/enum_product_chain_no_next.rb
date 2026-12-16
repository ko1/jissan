[Enumerator.product([1, 2], [3, 4]), Enumerator::Chain.new([1], [2])].each do |e|
  %i[next peek next_values peek_values].each do |m|
    p [e.class, m, e.respond_to?(m)]
  end
  p((e.next rescue [$!.class, $!.message.sub(/0x\h+/, "XX")]))
end
