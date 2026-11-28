p defined?($1), defined?($&), defined?($~), defined?($`), defined?($+), defined?($2)
"ab" =~ /(a)/
p defined?($1), defined?($&), defined?($~), defined?($`), defined?($+), defined?($2), defined?($0), defined?($zz)
"ab" =~ /x/
p defined?($1), defined?($&), defined?($~)
"ab" =~ /(a)|(b)/
p defined?($1), defined?($2), defined?($+), defined?($3)
"ab" =~ /a/
p defined?($+), defined?($1)
