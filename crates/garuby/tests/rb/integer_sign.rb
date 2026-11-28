p [-3, 0, 5].map(&:positive?), [-3, 0, 5].map(&:negative?), [-3, 0, 5].map(&:zero?)
p 1.5.positive?, -1.5.negative?, 0.0.positive?
