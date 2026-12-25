h = {a: 1, b: 2}
p((h.transform_values! { |v| h[:n] = 1; v } rescue $!.class), h)
p [-0.0].map { |x| {x => 1}.compare_by_identity[x] }, -0.0.equal?(-0.0), {0.0 => 1}[-0.0]
x = -0.0; h = {}.compare_by_identity; h[x] = 1; p h[x], h[0.0]
