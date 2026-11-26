# TODO

- **user 依頼（2026-11-27）の残り**: Makefile の `JOBS ?= 2`（「混んだ機械なので並列を少なく」）を残すか決める。並行度は資源で決める決まり（~/ruby/src/agent-process/PROCESS.md §5）と合わない。README の「What runs」が古い（heap オブジェクト・GC・Proc はもう入っている）

積み残しの課題。上ほど近いうちにやるもの、ではない（分類ごと）。
計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/` にある。

## 表現・命令

- **operand の幅**: 線形コードの `Op` は operand が `u32`、1 命令 16 バイト。`u16` にすると
  8 バイトに収まる。上限 65,536（1 関数の SSA 値の数）を超える関数用の広い形式か、
  レジスタ割り当てによる slot 再利用が要る。`lit` の 64 ビット即値は定数表へ。
  当面 `u32` のまま。コードが大きいベンチで効くかを先に測る。
- **dead code elimination**: 使われない値（局所変数の初期値の `lit nil` など）が残る。
- **命令名**: 演算子は YARV の `opt_*` に合わせる方針。今後足す `ltlt`、`aref`、`aset`、
  `length`、`size`、`empty_p`、`succ` なども YARV の名前で。
- **命令定義の DSL**（design.md 5.4）: `Insn` と `Op` と `Inst` 実装と disassembler が手書きで
  重複している。命令を足すたびに 4〜5 か所直す。macro か生成にする。
- **`Inst::can_raise` の精度**: いまは大雑把（`lit` / グローバル変数 / 定数代入以外は全部
  raise し得る扱い）。rescue の中の block が必要以上に細かく切れる。

## インタプリタ

- **control frame stack**: Ruby の 1 呼び出しが Rust の 1 再帰。深さ 10,000 で
  `SystemStackError`、1 GB のスタックのスレッドで動かしている。backtrace、非局所脱出、
  Fiber、deopt の土台になるので早めに。
- **1 命令あたりの機械語が多い**: loop は 1 反復 9 命令で約 266 機械語命令（LTO あり、
  線形コード、658ca62）。レジスタアクセスの境界チェック、`Op` の 16 バイト読み込みなどが候補。
  未測定。`run` が大きくなるとホットな変数がスタックに落ちる（6c1d403 で loop +9 %）ので、
  `run` には単純な命令だけを置き、ほかは `slow_op` に出す形を保つ。
- **呼び出しの経路が重くなった**: ブロック・省略可能引数・super を足すたびに、それらを使わない
  呼び出しも遅くなった。fib で 1 呼び出しあたり約 100 命令増（1c3d621 → 658ca62）。
  `Frame`（5 項目）の値渡し、UNDEF の fill、`class_of`、`slow_op` 経由の呼び出しなどが候補で、
  内訳は未特定（`~/ruby/src/trials/2026-11-26-garuby-call-path`）。
- **レジスタの境界チェック**: `regs[base + i]` が毎回 `Vec` の境界チェックをする。
  フレームを確保するときに一度だけ確認し、以後は安全なスライスで持つ形を検討。
  unsafe は増やさない方針。
- **Integer 再定義チェック**: 演算子命令ごとにフラグを読む（命令数で fib +2.9 %、
  loop +6.0 %）。再定義時に Op 列を書き換える、などで通常経路から消せる。
- **inline cache の無効化が粗い**: `define_method` のたびに全キャッシュが無効になる
  （世代 1 個）。クラスごと・メソッド名ごとにする。
- **builtin からの呼び出し**: `Object#!=` が `==` を呼ぶときのフレーム位置を
  `builtin_top` で渡している。control frame stack を入れるときに整理する。
- **例外オブジェクトの表が解放されない**: `Vm::exceptions` は増える一方。
  ヒープオブジェクトにするまでの仮置き。ブロックからの `break` / `return` も、`ensure` を
  通るたびに 1 項目増える（`ensure` の handler が値として受け取るため）。

## Ruby の機能

- **方針（2026-11-26）**: builtin（Array・Hash・String のメソッド、prelude）は増やさない。
  runtime を ASTrust と共有するかは、ASTrust の moving GC ができてから決めるので、それまでは
  テストに要る最小限だけにする。進めるのは言語の中核（コンパイラ・VM）。優先順は
  `docs/coverage.md` の rubyharness の集計（`A::B`、`def obj.x`、`class << x`、`&.`、
  `defined?`、`alias` ...）。
- **Float**: flonum の値表現は garuby が持つ（runtime を共有しても値の表現は要る）。
  算術以外のメソッドは最小限に。
- **Regexp**: runtime の側。ASTrust を待つ。

- **環境は常にヒープ**: ブロックに捕捉される局所変数を持つスコープは、入口で必ず Env
  オブジェクトを割り当てる（逃げないブロックでも）。逃げ解析をしてスタックに置く最適化は後で。
  局所変数の読み書きは `get_local` / `set_local` で hops 回 parent をたどる。
- **外に出た Proc の中の `yield`**: Proc に作られたメソッドの block を持たせていないので、
  `proc { yield }` を呼ぶと LocalJumpError になる（CRuby はそのメソッドの block を呼ぶ）。
- **Proc の残り**: `define_method`、`instance_exec` / `instance_eval`、`curry`、`>>` / `<<`、
  `Method` オブジェクト（`method(:f)`）、`Proc#parameters`、`Proc#==`、ブロックの `&b` 引数と
  キーワード引数、匿名の `&`（`def f(&) = g(&)`）、`proc` に渡したブロックの `return` の
  orphan 判定以外の細部（`break` は常に LocalJumpError）。
- **Proc#inspect が場所を出さない**: CRuby は `#<Proc:0x... file:line (lambda)>`。
- **`return` の orphan 判定が線形**: `Vm::homes`（走っているメソッド・lambda の serial）を
  後ろから探す。深い再帰の中で外れた Proc の `return` は遅い。
- **ブロックの残り**: `redo`、引数の分解（`|a, (b, c)|`）、省略可能引数・`*rest` を持つ
  ブロック、配列 1 個の自動展開（Array が要る）、`while` の `break` / `next` に値を付けること。
- **`block_given?` を命令にしている**: 受け手なし・引数なしの `block_given?` は
  `block_given` 命令にコンパイルする（再定義されると違う）。`Kernel#block_given?` を
  呼ぶ側のフレームの block を見られるようにすれば send に戻せる。
- **ブロック呼び出しのたびに outer env slot を書く**: ブロックのフレームは registers の後ろに
  1 slot（作られた環境）を持つ。捕捉する変数が無いブロックでも 1 store かかる。
- **`Vm::blocks` の `break` 判定**: block を付けた send のたびに `BlockRef` を push / truncate
  し、戻り値が `break` かを見る。block なしの send には影響しない。
- **ユーザ定義クラスのインスタンス**: ヒープが要る。いまインスタンスを持てるのは
  例外クラスだけ。
- **ヒープオブジェクトと GC**: String、Array、Hash、Symbol（動的）、Float、Bignum。
  runtime を saruby（astrust）と共有するかは、astrust 側が precise moving になってから決める。
- **メソッドの引数**: 後置必須引数（`def f(*a, b)`）、ブロックのキーワード引数。
- **キーワード引数は Ruby 2 に近い形**: 呼び出し側の `k: v` は末尾の Hash 引数（Args.kw の印つき）
  で、受ける側は隠れた最後の引数で受けて先頭で分配する。`super` と `yield` からの
  キーワード引数、`f(*a, k: 1)`（splat と併用）は印が付かず、位置引数の Hash になる。
- **Hash の default proc**: `Hash.new { }` と `[]` は対応。`fetch`・`default_proc=`・
  `to_proc` などは未対応。
- **Hash のキーに使う String は複製するが freeze しない**（CRuby は freeze する）。
- **`extend`、`prepend`、`alias`、`undef`、`private` などの可視性**。
- **特異クラスの残り**: 特異クラスの特異クラス（`class << self; class << self`）は
  NotImplementedError。`singleton_class` / `define_singleton_method` /
  `singleton_methods` は未実装。オブジェクトの特異クラスの名前が `#<Class:#<Object>>`
  （CRuby はアドレス付き）。特異クラスを持ったオブジェクトは `class` が変わるので、
  そのオブジェクトへの send の inline cache は外れる（cache は class で引く）。
- **特異メソッドを Integer や Symbol に定義すると TypeError**（CRuby と同じ）。Float も
  flonum にしたら同じ扱いにする。
- **定数の探索に cache が無い**: `get_constant` のたびに cref（字句的なスコープ）の鎖を
  たどり、各クラスの HashMap を引き、見つからなければ ancestors を組み立てて探す。
  CRuby のように定数の serial と inline cache を入れる。
- **定数の残り**: `Module#const_get` / `const_set` / `constants` / `const_defined?`、
  `Module.nesting`、`const_missing`、`autoload`、`A::B ||= v` などの演算代入
  （ConstantPath*WriteNode）、多重代入の `A::B` 先（ConstantPathTargetNode）、
  `private_constant`、定数の再代入の警告、メソッドの中の定数代入を SyntaxError にすること、
  `X = Class.new` で名前が付くこと。
- **cref は表に積むだけ**: `Vm::crefs` は (クラス, 外の cref) を重複なしで積み、消さない。
  `class_eval` などで動的に cref を作るようになったら増え続ける。
- **`super` の探索が遅い**: 呼ぶたびに ancestors を組み立てて探す（inline cache なし）。
- **引数なしの `super` はメソッド本体の中だけ**（ブロックの中では未対応）。
- **`def` の中の `def`**: いまはコンパイルエラーにしている（定義先のクラスが静的に決まらない）。
- **`raise "msg"`、`e.message`、`e.backtrace`**: String と backtrace が要る。
- **多重代入、文字列補間、`when *list`、`case ... in`（パターンマッチ）**。
- **`p` に複数引数**: Array を返すので未対応。

## GC（docs/gc.md）

- **フレームのレジスタを毎回 nil で埋める**（design.md 7.2 の案 1）: 呼び出しのたびに
  `nregs + nenv - nparams` 個の store。性能が問題になったら liveness による root map
  （7.3、案 2）に替える。
- **外部メモリ（external bytes）を数えていない**: ASTro は GMP などの外部割り当ても閾値に
  足す。Bignum を入れるときに要る。
- **safepoint 方式との比較**: 既定は ASTro / ASTrust と同じ割り当て時 GC。`gc_at_safepoint`
  feature で safepoint 方式にできる（builtin は両方で正しい規約で書く）。どれだけ速くなるかを
  将来測る（`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md`）。
- **builtin の rooting は目で確かめている**: 割り当て・呼び出しをまたいでヒープ値を Rust の
  変数に持たない。`GARUBY_GC_STRESS=1` と GC 回数の照合で、テストが通る経路だけは検査される。
  通らない経路の漏れは残りうる。

## 例外の表示

- **backtrace の段を例外ごとに String で作る**: 例外が handler の無いフレームを抜けるたび、
  ラベル（`Object#foo` など）を `format!` する。例外を制御に使うループでは重い。
  ラベルは（関数, 所有クラス, 名前）のまま持ち、表示するときに作る形にする。
- **SystemStackError の深さ**: garuby は 10,000 段で打ち切る（CRuby は約 10,900 段、
  ネイティブスタックの大きさで決まる）。control frame stack を入れるときに見直す。
- **`Did you mean?`**（did_you_mean）と error_highlight は出さない。テストの期待値は
  `ruby --disable-error_highlight` で作っている。
- **backtrace は例外が抜けてきたフレームだけ**: CRuby は raise の時点のスタック全体。
  rescue して変数に入れておき、別のフレームで raise し直すと違いが出る。`e.backtrace` は
  Array / String が要るので未対応。

## 計測

- **sp4 での計測**: 例外対応・線形コード・命令追加の版を、sp4 で CRuby と並べて測る。
  これまでの時間は sp3（garuby 同士）と開発機の命令数だけ。
- **LTO の時間での裏取り**: 命令数では 6〜14 % 減。時間では未計測
  （`ideas/measuring/garuby-release-lto.md`）。
- **ベンチを増やす**: いまは fib / tak / loop / gcd の 4 本で、全部 Fixnum と呼び出し。
  例外を実際に投げるもの、クラスとメソッド探索が効くもの、ブロック（`times` の中で捕捉変数を
  更新する）を足す。

## 環境

- **Bash の sandbox が動かない**: `apply-seccomp: ... Permission denied`（nested userns の制限）。
  作業はすべて sandbox を外して実行している。
