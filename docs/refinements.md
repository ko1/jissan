# refinement（`refine`・`using`・`import_methods`）

2026-12-24（ref-1）。照合先は CRuby master（97ba7325bc）。意味は CRuby と同じにし、**refinement を使わないコードは 1 命令も変えない**。

## 1. 有効な refinement をどこに持つか

- 字句の scope（`Vm::crefs` の番号、`Frame::cref`・`BlockRef::cref`・`Method::Func` の 4 番目）ごとに持つ。CRuby の cref と同じ。表は `Vm::refine`（`refine.rs`）にだけあり、`refine` も `using` も無いプログラムでは `None`
- 集合は層の列（新しいものが先）: `using` した refinement（`Layer::Used`）と、`refine` の block の中の「そのモジュールの refinement 全部」（`Layer::Of`、後から足した refinement も見える）。同じ列は 1 つの番号（`SetId`、0 は空）
- **`using` は実行時の文**: `using` を書いた関数（トップレベル・クラス本体・block）は、走るたびに自分だけの scope（cell）を持ち、`using` はその集合を書き換える。block と Binding は同じ番号を持つので後からの `using` が見える。`def`・クラス本体・`class_eval` は、その時の集合の写し（snapshot）を持つので見えない（CRuby の「cref を写して差し替える」と同じ結果）
- 許される場所: main はトップレベルだけ、`Module#using` は self の本体だけ。method の中は RuntimeError

## 2. compile

- 名前で印を付ける: self への 1 引数の `using`（か、`send` / `__send__` / `public_send` / `method` の第 1 引数の `:using`・`"using"`。file のどこかにその literal があれば、第 1 引数が literal でないものも）がある scope と、self への 1 引数の `refine` の literal block。その中（入れ子も）の関数だけを、BASSAN を作った後の書き換え（`compile::refine_func`）で変える
  - `opt_*` と全部の send → `send ... refined`（`SendSite::form`）
  - 式展開の `to_s` → `to_s ... refined`（send にはしない: BasicObject の中では動かない）。`&x` は書き換えない。`&:name` の block と `to_proc` の探索が、動いている frame の scope を見る
- 自前の method `using` / `refine`（DSL）でも印は付く。遅くなるだけで、意味は変わらない
- 文字列の `eval` は、Binding の scope が refinement を持つか、文字列に `using` があるときに同じ書き換え
- `import_methods` の method（と、印の付かない書き方の `refine` の block）は、普通に compile された関数の BASSAN の写しに同じ書き換えをして、新しい unit にする
- 印の付かない所で `using` が動いたとき（別名 `alias my_using using` を別の scope から）は NotImplementedError（黙って効かない、にはしない）

## 3. 探し方と cache

- refined の send は inline cache を**埋めない**。だから `send_op`・機械語の速い道は何も変わらず、いつも遅い道の `send_miss` に来て、そこで今の frame の scope の集合で探す。結果は `(serial, 集合, class, 名前)` の直接 map（256）に置く。無効化は今の `Vm::serial`（method の定義・include・prepend）だけで足り、`using` は集合の番号が変わる
- 探す順: 祖先の列の各クラスについて、その refinement（新しい順）→ prepend → クラス → include。include / prepend されたモジュールの refinement は、そのモジュールの直前
- `super`: refined method の中では refine したクラスの先頭（prepend を含む）から、その frame の scope で探す。最初の段だけは CRuby の search_refined_method と同じに、scope を内から外へ 1 つずつ見て「呼び出しなら見つかる refinement」を選び、それがいまの refinement なら次の scope へ行く。普通の method の `super` も、refinement の scope にあれば refined を見る
- 同じモジュールが祖先に 2 回あるとき、method がどちらの出現として動いているかは、番号ではなく**その出現を include / prepend の列に持っている class**（`Holder`: class の番号と、prepend かどうかの 1 bit）で持つ。CRuby の iclass と同じ意味で、前や後ろに何を mix しても変わらない（番号は、前から数えると子孫の prepend で、後ろから数えると superclass への include でずれた。2026-12-24 の review）。`super` が見つけたときに引数（`call_site_flags`）で渡し、`Frame::flags` の上位 24 bit に置く。0 は「今の最初の出現」で、普通の呼び出しは何も書かない: `mix_in` が、その module の method の動いている frame（止まっている Fiber も）に、mix する前の場所を書く（`hold_running`、stack の深さに比例し、class の数には依らない）。Proc と lambda（`ProcData::place`）は、作った frame が 0 なら時刻（`Vm::mixin_time`）を持ち、`super` のときに「その時刻にはもうあった出現のうち最初」（`mixin_times`）を選ぶ。`Method`（`MethodData::at`）も同じ。refinement の無いコードの `super` も同じ道
- block に別の self を渡したとき（`instance_exec`、`yield_under`）は、method の self の class を block に持たせ（`BlockRef::self_class`・`ProcData::self_class`）、`super` はその祖先を辿り、CRuby と同じ条件で TypeError
- `send` / `__send__` は、いまの frame の scope で行き先を探す（`Vm::send_target`、frame は増えない）。`public_send`・`respond_to?`・`method`・`instance_method`・`inject(:name)` は、refined の send から呼ばれたときだけ、呼び出し元の scope で探す版に替わる（`asks_caller`）
- `import_methods` の写しの scope は、`refine` の block のモジュールの refinement（その時点の列）と、元の method の外側の scope

## 4. 効く所・効かない所（CRuby master の出力から。tests/rb/refine_table.rb が 1 行ずつ）

| 効く | 効かない |
|---|---|
| 普通の call・`&.`・演算子・`+=`・`[]`・`[]=`・`!`・`!=`・`-@`・`=~`・`.()` | `Array()`・`String()`・splat の `to_a`・`**` の `to_hash`・多重代入の `to_ary` |
| 式展開の `to_s`（String 自身には呼ばない） | `p` / `inspect` の中の `inspect`、`sort` の `<=>`、`coerce`、Hash の `hash` / `eql?` |
| `&:sym`・`&obj` の `to_proc` | `Class#new` の `initialize`、`method_missing`・`respond_to_missing?` |
| `for` の `each`、`case/when`（`*list` も）と `rescue` の `===`、pattern の `===`・`deconstruct`・`deconstruct_keys` | `method_defined?`・`instance_methods`・`methods` |
| `send`・`__send__`・`public_send`・`respond_to?`・`method`・`instance_method`・`defined?(x.foo)` | `Array#each` など組み込みの中からの呼び出し全般 |
| refine の中の `alias`・`attr_*`・`private`・`define_method`・`undef`、特異クラス・モジュール・`BasicObject` の refine | |

## 5. 速くする案（この束ではしない）

1. refined の send を inline cache に載せる: method の本体の scope は snapshot で変わらないので、「関数 → scope」が 1 つの間は `send_miss` が普通に cache を埋めてよい。同じ関数に 2 つ目の scope が来たら、その関数を埋めない側に落として `serial` を進める。機械語の直接呼び出しも、その cache から今のまま効く
2. `opt_*` を残す: 集合に Integer・Float・String・Array の refinement が無いことを前提にする。前提は `redefined` と同じ形の「scope ごとの redefined」になり、`run` の速い道に検査が要るので、1 の後に費用を測ってから

## 6. 残っている違い（2026-12-24）

- `using` を別名で、または `using` の literal の無い file で名前を組み立てて（`send("us" + "ing", M)`）、`using` の無い scope から呼ぶ: NotImplementedError（CRuby は動く。黙って効かない形は、review の 11 通りでは無かった）
- pattern（`case x in [a, b]`）の要素の取り出しに Array の refined `[]`・`length` を使わない（CRuby は `opt_aref` なので使う）
- `Kernel.format` など Kernel の module_function の特異メソッドの写しが無いので、`refine(Kernel)` の method が `Kernel.format` でも呼ばれる
- refinement に限らない garuby の違いのうち、refinement のテストで見えるもの: モジュールの method の別名の中の `super`（最初の出現から辿る）、`public_method`・`Module#append_features` などが無い、`Refinement` の `dup` / `allocate` / `new` の見え方、`Class.new(Proc).new { }` が Proc、`inject` の backtrace に prelude の行が出る
- メモリ: `using` を自分で持つ本体は走るたびに scope を 1 つ作り、解放しない。`import_methods` と `Proc#refined` の写しの code も解放しない（`eval` の code と同じ）
- CRuby 側の誤り（照合に使わない形）: trials `2026-11-24-cruby-oddities` の 58〜61・63・64（refined method の `super` が後からの定義を見ない、同じ本体を別の `using` で 2 回走らせると 1 つ目の refinement を使う、モジュールに無い method の refine が `send`・`method`・`respond_to?` を壊す、継承した method を refine した class の `private` が前の call site に効かない）
- `Holder` は class の番号 22 bit まで（約 419 万 class）。それより後に作った class の列にある module は、場所が分からないもの（最初の出現）として扱う

## 7. 費用と試験

- 使わないコード: 13 本の命令数は前後で +0.05 % 以内（関門の数字は trials `2026-12-22-garuby-jit-teams/gates/ref-1-*.txt`）。`p 1` は +0.02M（組み込みの定義）
- 使うコード: refined の send 1 回は、`GARUBY_NO_OPT=1` の send より約 200 命令多い（scope と cache の表を引く分）。空の method を refine して呼ぶ loop は 1 回 728 命令（`GARUBY_NO_OPT=1` の普通の send は 238。22dfa29 で計測）。`opt_*` も機械語の直接呼び出しも出ないので、`using` のある file の算術は `--jit` でもインタプリタの send の速さになる
- refinement と関係ない所（review 12-24、命令数、int1 4a1230c と比べて）: 素の `super` 1 回 1,952 → 1,263、block の中の `super` 2,955 → 2,293、Proc の生成 +4.5 %、module の method の `Method#call` +7 %、`extend` +6.5 %、`include` 6,000 回 45.2M → 47.7M
- tests/rb: `refine_*.rb` と `jit_refine.rb`。fuzzer は `tools/jitfuzz/refine_mix.rb`（seed % 25 == 7）
