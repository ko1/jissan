# Loops whose turn may be empty, in look-aheads and atomic groups that are entered from several places: what follows a place
# depends on whether a turn began there, so the memory of failures must know it (it said nil for a match, and the other way).
def t(re, s) = p([re, re.match(s)&.offset(0), re.match?(s), s.scan(re).size, s.rindex(re)])
t(/\A[ab]*(?!(?:[ab]?|c?)*\z)/, "ab" * 15 + "c")
t(/a*(?!(?:d?a?|bc?a?)*\z)bb/, "abbbaabba")
t(/\A[ab]{1,12}(?=(?:a?(?!c)b*?|(?:b|)\ba*){3,12}cb?)aa/, "ababaababcacbbbacaccacaaccccaabb")
t(/a*(?=(?:a?|b*?|ca*d?)*cb?)ab/, "bcbbaaacbaabbccacbaccaabacbacabaccc")
[10, 40, 70].each do |n|
  s = "ab" * n
  t(/[ab]*(?>(?:a?|b?)*)c/, s)
  t(/(?:[ab]*(?>(?:a?|b?c?)*))*d/, s)
  t(/(?:a?(?>(?:b?|a?)*)a?)*c/, s)
  t(/[ab]*(?=(?:(?:a?|b?)*c?)*\z)b/, s)
  t(/[ab]*(?!(?:(?:a?|b?)*c?)*d)b/, s)
  t(/(?:(?>(?:a|)*)b?)*c\z/, s + "d")
  t(/(?:(?=(?:a?b?)*\z)a?b?)*\z/, s)
  t(/(?:(?>a??b*?)*(?:a|b|))*c/, s)
end
