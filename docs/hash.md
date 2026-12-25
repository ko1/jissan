# Hash の索引と短い道（2026-12-25）

entry は入れた順の列（`RHash::entries`: 鍵・値・鍵の hash）。消した entry は鍵を `UNDEF` にして場所を残す（位置で回っている `each` のため）。全部消えたら列を空にする。

消した entry を捨てるのは、入れるときに列の余りが無く、半分以上が消えていて、誰も回っていないとき（`close_up`。`iter_lev` が 0）。block を呼ぶ回り方はどれも `iter_lev` を上げているので、位置はずれない。`head` は生きている最初の位置で、`shift` と `each` はここから始める。queue として使う形（入れて `shift`、80,000 回）は 19,368 M → 175 M 命令（CRuby 278 M）。前は回数の 2 乗だった。

## 索引

前は `HashMap<u64, Vec<u32>>`（SipHash、鍵ごとに割り当て）を大きさによらず作っていた。

- **8 個まで（`SMALL`）は索引なし。** 列を頭から見て hash を比べる（CRuby の ar_table と同じ大きさ）
- **それより多ければ、位置 + 1 の表**（2 の冪、開番地・線形）。混ぜ終わった hash（`mix`）の下の bit で始める。半分を超える前に 4 倍で作り直す
- **消しても表は触らない。** 表の指す entry の鍵が `UNDEF` なら読み飛ばす。同じ位置は 2 度使わないので、別の鍵と取り違えない。表は作り直すときに生きているものだけになる
- **同じ hash の候補は入れた順に出る**（`candidates`）。`eql?` を呼ぶ順がこれで決まる。線形なので、表でも順は変わらない

候補が 1 つなら割り当てなし。2 つ以上あって最初が同じ object でないときだけ、位置の列を作ってから `eql?` を呼ぶ（呼んだ先で Hash が変わりうる）。

`hash_set` は探すときに求めた hash で入れる（前は 2 度求めていた。鍵の `hash` が Ruby の method なら、呼ぶのも 1 度になる）。

`eql?` を聞かれるのは引く側の鍵（`引く鍵.eql?(入っている鍵)`。CRuby と同じ。前は逆だった）。

String の鍵は凍結した写しにする。凍結済みのものと、String のサブクラスのものは、写さずにその object（CRuby と同じ）。

`compare_by_identity` は `select`・`filter`・`reject`・`slice`・`except`・`transform_values` の結果にも残り、default は残らない（`__empty`）。`dup`・`merge`・`compact`・`to_h` は両方残る。

## 短い道（`RHash::quick`）

鍵が Symbol か Fixnum なら、Ruby のコードも割り当ても GC も無く場所が決まる。同じ hash の object が先にあれば（利用者の `hash` が作れる）普通の道に戻る。`hash_get`・`hash_set` の入口と、`opt_aref` の send（`[]` が組み込みのままで、見つかったとき）が使う。見つからないときは default があるので `Hash#[]` へ。

`update` は block が無ければ Rust の 1 つの loop（`__put_all`）。どちらの形も、サブクラスの `[]=` は呼ばない（CRuby と同じ。前は呼んでいた）。

## 命令数

trials/2026-12-25-garuby-callkinds の `call4-hash.tsv`（前 → 後、CRuby。1 回ずつ）: `{a: i, b: 1, c: 2}` 5,667 → 2,127（1,479）、`h[:c]` 1,089 → 399（321）、`h[:c] = i` 1,083 → 607（475）、`Thread.current[:x]` 2,118 → 1,257（686）、`h.merge(j)` 9,823 → 6,016（1,844）。

残り: `merge` は prelude の Ruby（`dup.update(*others)`）と `others.each` の block、`h["s"]` は byte ごとの hash。`each` が block を呼ぶ費用は前のまま。

## 試験

tests/rb `hash_index_1225`: 鍵の種類 7 × 大きさ 7（8 と 9 の間を含む）で、同じことをする組の列と、入れる・消す・引く・`shift`・`dup`・`rehash`・`update` を 160 手ずつ比べる。`hash_edges_1225`: 8 個の前後での消去、Float・Bignum・String の鍵、回っている途中の変更、Hash を変える・例外を投げる・GC を起こす `hash` と `eql?`、default proc、GC が動かす object。
