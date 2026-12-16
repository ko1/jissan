# Bignum（Fixnum を超える Integer）

2026-12-16（bignum-1）。rubyharness の止まりの上位（`ruby tools/why.rb` の `Integer#**` の Bignum・整数リテラル・Rational・`(1..2**64)`）を消すための最小限で正しい実装。照合先は CRuby master。11-29 の決まり（止まるファイルが要る分だけ builtin を足してよい）の範囲で、Bignum は ASTrust を待たずに garuby が持つ（12-09「runtime は自前で持つ」）。

## 値の表現

- **ヒープの凍ったオブジェクト、クラスは `Integer`**、本体は `Body::Bignum(BigInt)`（heap.rs）。`BigInt`（bigint.rs）は符号と絶対値で、絶対値は 32 ビットの limb の little-endian の `Vec<u32>`（上の 0 の limb なし、0 は空で負でない）。中にヒープの参照を持たないので、moving GC では Float のヒープオブジェクトと同じに動くだけ（`each_value_mut` で何もしない）。`object_bytes` は limb の容量を数える。
- **正規化**: Fixnum に入る値はいつも Fixnum（`Vm::new_integer`）。Bignum の値は Fixnum の範囲の外だけ。よって Fixnum と Bignum が等しくなることはなく、`==` / `eql?` / `hash` は Bignum 同士だけ値で比べればよい。
- `class` は `Integer`（`Integer === x`・`is_a?`・`instance_of?` も）。`frozen?` は真、特異クラスは TypeError（Float と同じ）、`dup` / `clone` は自身。
- `hash`: `key_hash` が limb の FNV（Hash のキー、`Kernel#hash` も同じ道）。`eql?`: Integer に builtin の `eql?` を足した（Bignum 同士は値、ほかは同一性のまま）。`Hash#[]` の `key_eql` も Bignum 同士は値。

### 別案

| 案 | 長所 | 短所 |
|---|---|---|
| **A. ヒープの `Body::Bignum`、クラス Integer（採用）** | Float のヒープと同じ形。`class_of` も `run` も変わらない | Integer の builtin が受け手を Fixnum と決めつけている所を全部見直す（下） |
| B. 隠しクラス `<Bignum> < Integer` に別の builtin | Integer の Fixnum の builtin に触らない | `class` / `instance_of?` / メソッド探索で隠しクラスを消す細工がいる。user が Integer に足した・再定義したメソッドの優先が CRuby と変わる。定義しなかったメソッドは Fixnum 用の builtin に落ちてごみを返す |
| C. crate（`num-bigint` など） | 速い（Karatsuba など） | Cargo.toml の依存は `bassan` と `cc` だけ（依存を足す方針が無い）。GC の重さの計算などに型を合わせる手間。`unsafe` の監査対象が外に増える |

Rust で自前に書いた（`unsafe` なし）。掛け算は 48 limb を超えると Karatsuba、割り算は Knuth の algorithm D（O(n²)）、基数変換は基数のべき（p^(2^i)）で割って半分ずつにする（1 limb で割る遅い除算を小さい断片だけにする。`7 << 2**20` の `to_s` は 1 limb ずつの割り算で約 10 秒、分けて 0.7 秒、CRuby（GMP）は 0.04 秒）。テストと rubyharness に出る大きさでは足りる。

## どこで Bignum になるか

- **`run` の Fixnum の速い経路は変えない。** `opt_plus` などは両方 Fixnum で溢れないときだけ `run` で済み、溢れたら（`fix_add` が `None`）今までどおり `opt_send` で `Integer#+` の builtin を呼ぶ。Bignum への昇格はその builtin（`int_arith` → `bignum::binop`）で行う。Bignum が来ても `both_fixnum` で落ちて同じ builtin に来る。
- builtin の側: 両方 Fixnum なら今までの i64 の計算（溢れたら Bignum へ）、どちらかが Bignum なら `bignum.rs` の `int_op`（`BigInt` に写して計算し、最後に一度だけ割り当てる）。Float との組は `num_of`（Bignum も double に）、比較は `cmp_big_float` で正確に（double の整数部を `BigInt` にして比べ、等しければ小数部）。
- Integer の Rust の builtin で受け手が Bignum でありうるものは全部見直した: `+ - * / %`、`** & | ^ ~ << >> []`、`<=> == < <= > >=`、`-@ abs succ pred`、`even? odd? zero? positive? negative?`、`to_s inspect to_f fdiv`、`times upto downto step`、`eql?`。Ruby で書いたもの（ext.rb の `divmod`・`pow(b, mod)`・`digits`・`gcd` など）は演算子を通るのでそのまま動く。`size` は Bignum なら絶対値のバイト数（CRuby の `rb_absint_numwords`）、`bit_length` は 32 ビットずつ進める。
- Float → Integer（`floor` / `ceil` / `round` / `to_i`、`format` の `%d`）、`Integer()` / `String#to_i`（`BigInt::parse`）、Range の端（`(1..2**64)` の `each` / `size` / `count` / `sum` / `to_a` / `first(n)`）も Bignum を作る。
- **リテラル**: Fixnum に入らない整数リテラル（と Rational リテラルの分子・分母）は、命令を足さずに Kernel の private な `__bignum(neg, w0, w1, ...)`（32 ビットの語、下位から）の `send` にする（`__float_bits` と同じ形）。BASSAN の命令は変えていない。

## Rooting

`BigInt` は Rust の値で、ヒープの値ではない。builtin は受け手と引数を `BigInt` に写してから計算し、結果を最後に一度だけ割り当てるので、割り当てをまたいでヒープの値を Rust の変数に持たない（docs/gc.md）。2 つ割り当てる `divmod` は 1 つ目を `push_root` する。`upto` / Range#each は数え上げを `BigInt` で持ち、毎回 `new_integer` してすぐ `yield` に渡す。

## CRuby との違い（残り）

- 大きすぎる値: `**` は CRuby と同じ上限（結果が 2^31 ビットを超えると ArgumentError "exponent is too large"）。`<<` も 2^31 ビットを超えると RangeError "shift width too big"（CRuby は割り当てに失敗するまで作り、`1 << 2**32` は成功、`1 << 2**40` は NoMemoryError。garuby には NoMemoryError が無い）。
- `long` の範囲: CRuby は 2^62〜2^63−1 を `long` として受ける（添字・個数）が、garuby の `int_at` / `__conv` は Fixnum だけを受け、それより大きい値は RangeError "bignum too big to convert into 'long'"。受けると呼び出し側の i64 の添字計算が溢れうるので、見直してから広げる（todo）。
- 作れない大きさ（CRuby は NoMemoryError）: `pack` の個数が 2^32 を超えると RangeError "pack length too big"、`ArithmeticSequence#last(n)` で n が 2^32 以上は ArgumentError "array size too big"（`Array.new` と同じ garuby の上限）。
- `Integer.sqrt` は無い（Bignum 以前から）。`Random` の Bignum の seed はまだ（todo）。
- 速さ: 割り算は O(n²)。外部メモリ（limb）は `object_bytes` で数えるが、計算の途中の一時的な `BigInt` は数えない。
