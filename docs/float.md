# Float

**はじめの最小限（2026-11-27）の記録。** 値の表現（flonum）は今もこのとおり。メソッドはその後に広がり（`divmod`・`Math`・Integer や Rational との混合など。`crates/garuby/src/float.rs`・`math.rs`）、`--jit` では計算の途中の Float を箱に入れない（docs/jit-opt.md 8〜10）。

user 2026-11-27「最小限を入れる」（`docs/current_goals.md`）。値の表現は garuby が持つ（flonum）。メソッドは Optcarrot の既定の起動が使う分と、それを確かめるのに要る分だけ。

## 値の表現

CRuby の 64 ビットの `FLONUM_P` と同じ。`Value` の下位ビット:

| 下位ビット | 値 |
|---|---|
| `...1` | Fixnum（変更なし） |
| `...10` | **flonum**（新規） |
| `...00` | ほか（false 0x00、nil 0x04、true 0x14、undef 0x34、Symbol 0x0c、ヒープ参照 0x1c、クラス 0x2c）。変更なし |

いまのタグはどれも下位 2 ビットが 00 なので、10 は空いている。Fixnum の判定（`& 1`）と `truthy`（`& !0x04 != 0`）は変わらない（flonum は必ず bit 1 が立つので真）。

- 符号化は CRuby の `rb_float_new_inline` / `rb_float_flonum_value` と同じ: double のビット `b` の指数の上位 3 ビット（`b >> 60 & 7`）が 3 か 4 のとき（指数がおよそ 2^-255〜2^256）、`rotl(b, 3) & !1 | 2`。`+0.0` は特別に `0x8000000000000002`（ビットが `0x3000000000000000` の double はそれと重なるのでヒープ）。
- それ以外（`-0.0`、指数の大きい・小さい値、Infinity、NaN、非正規化数）はヒープの Float オブジェクト: `Body::Float(f64)`、クラス `Float`。中に参照を持たないので、moving GC では他のオブジェクトと同じに動くだけ（`each_value_mut` で何もしない）。
- 同じ double はいつも同じ形になる（flonum に入るかは値だけで決まる）。`==` は値で比べる（ヒープの Float 同士も、`-0.0 == 0.0` も真、NaN は偽）。`equal?` はヒープの Float では同一性（CRuby と同じ）。Hash のキーでは `eql?` を値で、hash は `-0.0` を `0.0` にそろえたビットで取る。
- Integer と同じく特異クラスは作れない（TypeError）。

## リテラル

- flonum に入る値は `lit`（即値。`--dump` では `1.5` のように Float#inspect と同じ表示）。
- 入らない値（`-0.0`、`1e300` など）は、命令を足さずに Kernel の private な `__float_bits(hi, lo)`（double のビットの上下 32 ビット）の `send` にする。BASSAN の命令は変えない。

## 演算

- 演算命令（`opt_plus` など）の速い経路は Fixnum 同士だけのまま（`run` には触らない）。Float が来ると遅い経路（`binary`）から `Float#+` などのメソッドが呼ばれる。速い経路への Float の追加は todo。
- Integer の演算子は、引数が Float なら Float にして計算する（`3 * 0.5`、`1 / 2.0`、`1 < 1.5`）。Integer の `/ 0`・`% 0` は ZeroDivisionError のまま。Float の `/` の 0 割りは IEEE（Infinity・NaN）、`%` の 0 は ZeroDivisionError（CRuby と同じ）。
- `Float#**` と `Integer#** Float` は Float（`x ** -1` も）。底が負で指数が整数でない Float なら Complex になるので NotImplementedError。`Integer#**` の負の Integer の指数は Rational なので、これまでどおり NotImplementedError。
- 結果が Fixnum に入らない `floor` などは Bignum（docs/bignum.md、2026-12-16 まではNotImplementedError）。NaN・Infinity は FloatDomainError。

## そのほか

- `Process.clock_gettime(Process::CLOCK_MONOTONIC)` は prelude の `Process` から Kernel の private な `__clock_monotonic` を呼ぶ。値は garuby の起動からの秒（`std::time::Instant`。CRuby は OS の CLOCK_MONOTONIC の値そのもの。差を取る使い方では同じ）。
- `format` / `sprintf` / `String#%` は `d i u f e E s p x X o b c %`、フラグ `- 0 + space`、幅と精度（数か `*`）だけ。`%g` `%a` `%<name>` `%{name}` は NotImplementedError。

## 範囲外

`Math`、`Complex`、`Rational`、ここに書いていない Float のメソッド、`Float("…")` / `String#to_f`。Bignum は docs/bignum.md（2026-12-16）。
