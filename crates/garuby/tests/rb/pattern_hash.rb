# hash patterns
def role(h)
  case h
  in {} then :empty
  in {type: :user, name: String => name} then [:user, name]
  in {type: :admin, **rest} then [:admin, rest]
  in {id: Integer => id, **nil} then [:only_id, id]
  in {id:} then [:id_and_more, id]
  else :other
  end
end
p role({})
p role({type: :user, name: "bob"})
p role({type: :user, name: 3})
p role({type: :admin, level: 2, x: 1})
p role({id: 5})
p role({id: 5, x: 1})
p role(1)

case {a: 1, b: 2, c: 3}
in {a:, **rest}
  p [a, rest]
end
case {a: 1, b: {c: [1, 2]}}
in {b: {c: [_, x]}}
  p x
end
case {a: 1, b: 2, c: 3}
in {**all}
  p all
end
p(case {a: 1}; in {a: 1 | 2} then :one_or_two; end)
p(case {status: 200, data: [1, 2]}; in {status: 200 | 201, data: [*, 2, *]} then :ok; end)
p(({name: "x"} in {name: String}))
p(({name: "x"} in {age:}))
{k: 5, j: [1, 2]} => {k:, j: [_, y]}
p [k, y]
h = {a: 1, b: 2}
p(case h; in {a: Integer => av, **r} then [av, r, h]; end)
