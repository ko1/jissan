# TODO

積み残しの課題。上ほど近いうちにやるもの、ではない（分類ごと）。
計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/` にある。

## 表現・命令

- **operand の幅**: 線形コードの `Op` は operand が `u32`、1 命令 16 バイト。`u16` にすると
  8 バイトに収まる。上限 65,536（1 関数の SSA 値の数）を超える関数用の広い形式か、
  レジスタ割り当てによる slot 再利用が要る。`lit` の 64 ビット即値は定数表へ。
  当面 `u32` のまま。コードが大きいベンチで効くかを先に測る。
- **終わらない terminator**: `raise` の後ろに、実行されない `lit nil` と `return` が残る。
  `Term::Unreachable` か「戻らない命令」を bassan に入れる。
- **dead code elimination**: 使われない値（局所変数の初期値の `lit nil` など）が残る。
- **`def` の値**: 本来は Symbol。いまは `nil`。Symbol は即値なのでヒープなしで入れられる。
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
- **1 命令あたりの機械語が多い**: loop は 1 反復 9 命令で約 250 機械語命令（LTO あり、
  線形コード）。レジスタアクセスの境界チェック、`Op` の 16 バイト読み込み、`Result` の
  分岐などが候補。未測定。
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
  ヒープオブジェクトにするまでの仮置き。

## Ruby の機能

- **ブロック**: `yield`、`block_given?`、ブロック引数、`times` / `each` など。捕捉される
  局所変数を env slot に置く（design.md 12 章）。ブロックからの `break` / `next` /
  `return`（非局所脱出）。
- **ユーザ定義クラスのインスタンス**: ヒープが要る。いまインスタンスを持てるのは
  例外クラスだけ。
- **ヒープオブジェクトと GC**: String、Array、Hash、Symbol（動的）、Float、Bignum。
  runtime を saruby（astrust）と共有するかは、astrust 側が precise moving になってから決める。
- **メソッドの引数**: 省略可能引数、`*rest`、キーワード引数、`&block`。
- **`super`、`module`、`include`、特異メソッド（`def self.foo`）、`A::B` 形式のクラス名**。
- **`def` の中の `def`**: いまはコンパイルエラーにしている（定義先のクラスが静的に決まらない）。
- **`raise "msg"`、`e.message`、`e.backtrace`**: String と backtrace が要る。
- **`case` / `when`、`begin ... end while`、多重代入、文字列補間**。
- **`p` に複数引数**: Array を返すので未対応。

## 計測

- **sp4 での計測**: 例外対応・線形コード・命令追加の版を、sp4 で CRuby と並べて測る。
  これまでの時間は sp3（garuby 同士）と開発機の命令数だけ。
- **LTO の時間での裏取り**: 命令数では 6〜14 % 減。時間では未計測
  （`ideas/measuring/garuby-release-lto.md`）。
- **ベンチを増やす**: いまは fib / tak / loop / gcd の 4 本で、全部 Fixnum と呼び出し。
  例外を実際に投げるもの、クラスとメソッド探索が効くものを足す。

## 環境

- **Bash の sandbox が動かない**: `apply-seccomp: ... Permission denied`（nested userns の制限）。
  作業はすべて sandbox を外して実行している。
