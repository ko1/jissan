# 1 回の yield の複数の値（Enumerator・Enumerable）

2026-12-16（enum-2）。todo の enum-1 の残り（`cov_enum114_1130.rb` の差、`y.yield(4, 5)` の後の `map { |x| }`）。

## CRuby の決まり（enum.c・enumerator.c を実験で確かめた）

`each` が 1 回に `yield 1, 2` と複数の値を渡したとき、Enumerable の各メソッドは次のどちらか。

- **まとめる**（`rb_enum_values_pack`: 値なし → nil、1 つ → その値、2 つ以上 → Array）: `to_a`・`select`・`reject`・`find`・`first`・`take`・`drop`・`include?`・`count(v)`・`inject`・`min` / `max`・`min_by` / `max_by` / `minmax_by`・`sort_by`・`group_by`・`partition`・`tally`・`each_with_index`・`each_with_object`・`each_slice`・`each_cons`・`each_entry`・`zip`・`chunk*` / `slice_*`・`to_set`・`uniq` の要素・`sum`・`compact`・`drop_while`、Enumerator の `with_index` / `with_object` / `next`（`next_values` は Array のまま）。
- **そのまま渡す**（`rb_yield_values2`）: `map`・`flat_map`・`filter_map`・`count { }`・`any?` / `all?` / `none?` / `one?` に block・`find_index { }`・`take_while`・`uniq { }` の block・`to_h { }`、Lazy の `map`・`flat_map`・`filter_map`・`take_while`・`drop_while`。
- `Enumerator#each` は何もしない（block に値がそのまま届く）。

`|x|` で受けると、まとめるほうは `[1, 2]`、そのまま渡すほうは `1`（`[5, 6].each_with_index.map { _1 }` は `[5, 6]`、`to_a` は `[[5, 0], [6, 1]]`）。`y.yield [1, 2]`（1 つの Array）とは `|*a|`・lambda・`&:sym` で区別がつく。

## garuby の作り

それまでは prelude.rb の `Enumerator#__each0` が `|*xs|` で受けて Array 1 つにまとめていた（Enumerator だけで、そのまま渡すほうも、自前の `each` のクラスも誤り）。

- `Enumerator#each`（`__each0`）は block をそのまま渡す。
- Enumerable の Ruby の実装（prelude.rb・ext.rb・late.rb）は、`each` に渡す block の引数の名前で受け方を決める。名前で印を付けるのは prelude と `<internal:...>` のソースだけ（`Compiler::internal`）。
  - `|__pv|`（`FuncInfo::pack`）: VM が 1 回の値を rb_enum_values_pack でまとめて渡す。
  - `|__mv|`（`FuncInfo::values`）: 同じくまとめて受けるうえ、その中の `yield(__mv)` はメソッドの block に値を来たとおりに渡す。
- VM（vm.rs `enter_block`）: 引数 1 つの呼び出しは普通の block と同じ（`enter_block_fast` を通る。速い道の条件は `Code::fast_lo` / `fast_span` の 1 回の比較にまとめた）。1 つでないときだけ遅い道で Array を作る。`|__mv|` はさらにそのフレームの `blk` を `VALUES_BLOCK` にし（`enter_values_block`）、そこからの `yield` が `yield_values` で値を広げて本当の block（自分の block の outer、`real_blk`）に渡す。`|__mv|` の中に block を書かない（`real_blk` は 1 段しか見ない。compile が assert する）。
- Lazy は `|*v|` のまま（遅いのは前から）で、そのまま渡す段は `__vcall`（値なしは nil 1 つ）。Lazy の上の Enumerable のメソッドを block 無しで呼ぶと Lazy（`Lazy#__enum`。`(1..Float::INFINITY).lazy.each_slice(2)` は Enumerator だったので、足した `Enumerable#compact` が無限に回った）。

なぜこの形か: Ruby の分岐（`m ? yield(*v) : yield(v)`）で書くと、条件 1 つが起動時のコンパイルで約 44K 命令かかり、prelude の 9 か所で起動が +0.42M 命令になった（`p 1` の予算は +0.1M）。`|*xs|` で受けると要素ごとに Array を作る（Array#any? などもこの Enumerable を使う）。VM の印なら、要素 1 つの普通の道は変わらず、Ruby の分岐も要らない。

## 計測（enum-2、開発機、`perf stat -e instructions:u`、empty は -r 5、ほかは -r 3、ばらつき 0.00 %）

| | 前（24b5ae5） | 後 |
|---|---|---|
| empty | 17,656,730 | 17,678,772 |
| fib | 10,095,749,575 | 10,095,787,197 |
| tak | 33,153,779,031 | 33,153,830,321 |
| loop | 5,717,706,778 | 5,717,801,757 |
| gcd | 7,041,489,949 | 7,041,540,300 |
| Optcarrot（180 frames、checksum 59662） | 47,803,526,202 | 47,769,562,999 |

empty は +22K（+0.12 %）、fib / tak / loop / gcd は +38K〜+95K（起動の差の大きさ、+0.002 % 未満）、Optcarrot は −34.0M（−0.07 %）。

## 残り（todo）

- 値なしの yield（`y.yield`）を、まとめるうえ block に `enum_yield` で渡すメソッド（`select`・`min_by`・`sort_by` など）で `|*a|` に受けると、CRuby は `[]`、garuby は `[nil]`。
- Enumerable の C の関数は block に nil を返す（`y.yield` の値・取っておいた block を後で呼んだ値）。garuby は Ruby の block の最後の値。
- `([1].each + [2, 3]).each_slice(2).size` が CRuby は nil、garuby は 2。
