# 凍結（freeze / frozen? / FrozenError）

2026-12-16（freeze-1）。調べは todo の fix-37（done.md へ移した）。

## 置き場と検査

- **ヒープのオブジェクト**: `Object::shape`（u32）の最上位 bit（`shape::FROZEN`）。`Shapes` の関数は入口でこの bit を落とすので、凍結しても ivar の slot の位置は変わらない。GC はオブジェクトごと写すので bit もそのまま。shape の数は `FROZEN - 1` 未満（凍結した shape が `NO_SHAPE` と等しくならない）。
- **クラス・モジュール**: `Class::frozen`。特異クラスへの定義は、付いている先のクラスが凍結していれば拒む（`Vm::check_class_frozen`、CRuby の rb_class_modify_check）。def・`define_method`・alias・undef・`remove_method`・定数・クラス変数。
- **オブジェクトの特異クラス**（freeze-2）: `freeze` が特異クラスの `Class::frozen` も立て、凍結済みのオブジェクトに作る特異クラスは凍結で作る。`check_class_frozen` は付いている先のオブジェクトを heap から探して FrozenError の receiver にする（エラーの経路だけ）。
- **即値・Symbol**: いつも凍結。Range（`Range.new` とリテラル）と heap の Float は作るときに凍結（`Object::new_frozen`）。
- **ivar の書き込み**: `set_ivar` の入口で `check_frozen`。inline cache の当たる道（`run` の `SetInstanceVariable`、slot を足す cache）は**検査を足していない**: cache を埋めるのは `set_ivar_miss` が `set_ivar` に成功した後だけで、凍結したオブジェクトの shape は bit が立って cache の shape と一致しないので、必ず `set_ivar` に落ちる。
- **Array / Hash / String の変更**: 各 builtin の入口で `Vm::recv_mut`（= `check_frozen`）。CRuby と同じく、引数の変換や block より前に出す（`sort!` は block を呼ばずに FrozenError）。Ruby で書いた変更系（ext.rb・prelude.rb・set.rb）は private の `Kernel#__check_frozen` を先頭で呼ぶ。`opt_aset` / `opt_ltlt` の速い道は凍結していない Array だけ。
- **FrozenError**: `"can't modify frozen #{class}: #{inspect}"`（class は `class_display`、無名なら定数の名前）と `#receiver`（NameError と同じ隠し ivar）。inspect を呼ぶので `frozen_error` は GC し得る（`ec.sp` を top にする）。例外の backtrace・cause の隠し ivar は `set_ivar_unchecked`（凍結した例外にも付ける、GC しない）。

## 意味

- `dup` は凍結を落とす（`dup_with` が bit を消す。Array / Hash の dup は新しいオブジェクト）、`clone` は保つ（late.rb の `clone(freeze:)`）。
- `# frozen_string_literal: true`: prism が `StringNode` に付ける `STRING_FLAGS_FROZEN` を見て、`new_string` の文字列の番号に `insn::FROZEN_STRING`（bit 31）を立てる。命令は増やしていない（`--dump` は `new_string stringN frozen`）。CRuby は同じオブジェクトを返すが、ここでは実行のたびに新しい凍結した String。
- Hash の String のキーは、凍結していなければ凍結した写しを入れる（compare_by_identity でないとき）。
- `String#+@` / `-@` / `dedup`、`Symbol#name`（凍結。CRuby と違い毎回別のオブジェクト）、Data は `initialize` の最後に凍結、Set は `freeze` で中の Hash も凍結。

## 選ばなかった案

- (a) `Object::id` の最上位 bit（fix-37 の案）: `object_id`・identity hash・inspect の読み手で mask が要る。ivar の cache の道に検査が 1 つ要る（id を読むので）。shape の bit なら mask は `shape.rs` の中だけで、ivar の cache は何もしなくてよい。
- (b) shape の「凍結した双子」（別の shape 番号）: shape 表に親子とは別の対応が要る。bit なら表は触らない。
- (c) 外付けの `HashSet<u64>`: 書き込みのたびに表を引く。却下（fix-37）。
- 共通の低い所（`with_array` / `with_string` / `hash_set`）での検査: 内部で作ったばかりの値にも通り、戻り値を `Result` にする書き換えが広い。また CRuby は block や比較の前に検査するので（`sort!`・`map!`・`select!`）、低い所では順序が合わない。入口で 1 行にした。

## 費用（命令数、`perf stat -e instructions:u`、開発機）

| 段 | Optcarrot（checksum 59662） | `p 1` の起動 |
|---|---|---|
| 前（b1a24a0） | 47,768,990,303 | 25,720,170 |
| 1+2 凍結の bit・ivar（6dd67c7） | 47,763,722,388 | 25,720,316 |
| 3 Array / Hash / String（0608e49） | 47,890,154,534（+0.27 %） | 25,738,094（+17.8K、prelude の `__check_frozen`） |
| 4 リテラル・キー・Module ほか（a9b9653） | 47,890,568,421 | 25,739,856 |

fib / tak / loop / gcd（`~/ruby/src/trials/2026-12-01-garuby-sp4-perf/bench/`、各 1 回）は前 → 後で fib 10,103,878,339 → 10,103,912,088、tak 33,161,917,660 → 33,161,936,033、loop 5,775,801,848 → 5,775,861,329、gcd 7,091,739,545 → 7,091,755,814（どれも +60K 以下、起動の差）。

rubyharness（`make test`、b1a24a0 → d6f93c5）: PASS cov 1165 → 1173、hand 252484 → 256214、syntax 45 → 45（TOTAL 253694 → 257432）、WCRASH 1（`fiber_deep_nest_1206`）は前から。`STRESS=1`（d6f93c5）: TOTAL PASS 253967、TIMEOUT 3（`range_sum_block_huge_1125`・`cov_branch38_1128` は前から、`cov/gen/string_scanner` は命令数が前と同じで 120 秒の境目）、WCRASH 1 は前から。

段 3 の +0.27 % の中身（`opt_aset` / `opt_ltlt` の bit の検査か、builtin の入口か、配置か）は分けて測っていない。

## Ruby で書いた所の注意

ivar に後から cache を作る書き方（`@x ||= ...`）は、凍結したオブジェクトで FrozenError になり、その文面の `inspect` がまた同じ ivar を読みに行くと stack overflow になる（Time の `@civil`、d6f93c5 で `Time#freeze` が先に埋める形に直した）。Set は `freeze` で `@hash` を先に作り、`inspect` の再帰の印を Set の外に置いた。

## まだのもの

todo の「freeze-1 の残り」。freeze-2 で済み: `FrozenError.new(receiver:)`、オブジェクトの特異クラス、`nil.to_s` / `true.to_s` / `Symbol#to_s` の凍結、凍結した String の StringIO、凍結した identity Hash の `compare_by_identity`、ENV の String の凍結。
