# `ruby2_keywords`（rails 束 1C）と、include の hook・Module のサブクラス（1B）

2026-12-24（rails-1c）。照合先は CRuby master（97ba7325bc）。

## 1. `ruby2_keywords`

- 印を付けた関数（`Vm::r2k_funcs`、CRuby と同じく method でなく関数ごと。別名も同じ block の Proc も一緒に印が付く）がキーワードを受けると、`*args` の最後に入る Hash に印（`RHash::keywords`）を付ける
- `f(*args)` の最後が印つきの Hash なら、**その写し**がキーワードになる（空なら何も渡さない。受け手が印の付いた関数なら、写さずに同じ Hash）。印の無い渡し方（`f(args.last)`）はただの Hash
- 印は Rust の `RHash` の field で、`Clone` が落とす。`dup`・`clone`・`merge`・`**h`・`select` の結果には付かず、GC の移動では残る。header の flag は使わなかった（写しごとに落とす場所を数え上げなくてよい）
- 費用: 印のある Hash が 1 つも無い間（`Vm::marked_hashes`）は、splat の呼び出しに load と分岐が 1 つ。splat の無い呼び出しは変わらない。機械語の `send(*a)`（`jit_send_sym`）も同じ検査をして、印があればインタプリタに任せる
- `f(x, *a)` は `a` が空のとき `x` が最後の引数になるが、`x` は splat の要素ではないので、印があってもただの Hash。だから splat の send は、引数全部の Array の後ろに `a` も持つ（`Insn::Send` の 2 つ目の引数）。読むのは印のある Hash があるときだけ
- `parameters` には `[:keyrest, :**]` が増える（`inspect` には出ない）。警告 `Skipping set of ruby2_keywords flag for ...` の条件と文面は CRuby と同じ

残っている違い: `public_send(:m, h, *[])`・`method(:m).call(h, *[])`・`Struct.new(:a).new(h, *[])`（C の関数への呼び出し）では、CRuby は splat が空でも印つきの `h` をキーワードにする。garuby は Ruby の method と同じく Hash のまま。
ほかに:
- 空の印つき Hash を渡して引数の数が合わないとき、ArgumentError の「given」の数が 1 少ない（CRuby は落とす前を数える）
- `**o` に入る Hash は、印つきの Hash の default・default proc・class・`compare_by_identity` を引き継がない（CRuby は写しなので引き継ぐ）
- `to_enum(:m, k: 1)` の Enumerator は、印つきの method に同じ Hash を毎回渡す（CRuby は毎回写す）

## 2. `append_features`・`extend_object`・`prepend_features`

- `include`・`extend`・`prepend` は、混ぜる module ごとにこの method を通ってから `included` などを呼ぶ。上書きが `super` しなければ混ざらない（ActiveSupport::Concern）
- 誰かがその名前の method を定義するまで（`Vm::hooks` の bit）は探しもせず、直接 `mix_in` する。定義があっても、その module で見つかるのが組み込みなら直接
- `extend` は、特異クラスを `extend_object` の中で作る（上書きが混ぜなければ作らない）
- `method_removed`・`method_undefined`・`singleton_method_removed`・`singleton_method_undefined` も同じ bit。`Class` では `append_features` ほかは無い（undef）

## 3. Module のサブクラス

`K.new`（`class K < Module`）は、特異クラスの superclass が K の module（`Refinement` と同じ作り）を作って `initialize` を呼ぶ。`Module#initialize` は block を `module_exec` する。`Module.allocate` は CRuby と同じく無い。

## 4. ほか

- `Class#attached_object`: 特異クラスは object を引き留めないので、object がもう無ければ NotImplementedError（CRuby は引き留める）
- `Module#public_instance_method`

（キーワードの受け渡しの全体は docs/keywords.md。印のある Hash は `Hash` の形の道だけを通る）

試験: tests/rb `ruby2_keywords_1225`・`mix_hooks_1225`、fuzzer の `args_mix`。
