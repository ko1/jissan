# Hash の索引と短い道（2026-12-25）

entry は入れた順の列（`RHash::entries`: 鍵・値・鍵の hash）。消した entry は鍵を `UNDEF` にして場所を残す（位置で回っている `each` のため）。全部消えたら列を空にする。

消した entry を捨てるのは 3 つの時:

- **末尾のもの**: 消したその場で（ほかの entry の位置は変わらない）
- **入れるとき**: 列の余りが無く、半分以上が消えていれば詰める（`close_up`）
- **消すとき**: 64 個より長い列の 3/4 より多くが消えていれば詰める

後の 2 つは位置がずれるので、誰かが回っている間（`iter_lev` が 0 でない）はしない。`head` は生きている最初の位置で、`shift` と `each` はここから始める。消した跡がどこに溜まっても、1 回の費用は大きさによらない（下の表）。

## 索引

前は `HashMap<u64, Vec<u32>>`（SipHash、鍵ごとに割り当て）を大きさによらず作っていた。

- **8 個まで（`SMALL`）は索引なし。** 列を頭から見て hash を比べる（CRuby の ar_table と同じ大きさ）
- **それより多ければ、位置 + 1 の表**（2 の冪、開番地・線形）。混ぜ終わった hash（`mix`）の下の bit で始める。半分を超える前に 4 倍で作り直す
- **消すと、表のその場所に「消した印」（`GONE`）を置く。** 次に同じ道を通って入れるものが使う。次の場所が空なら、印でなく空に戻す（通り抜ける探索が無い）。同じ鍵の `delete` と入れ直しをくり返しても、表も探す距離も増えない
- 同じ hash の候補が出る順は、消した場所を使い回すので、入れた順とは限らない

候補が 1 つなら割り当てなし。2 つ以上あって最初が同じ object でないときだけ、位置の列を作ってから `eql?` を呼ぶ（呼んだ先で Hash が変わりうる）。

`hash_set` は探すときに求めた hash で入れる（前は 2 度求めていた。鍵の `hash` が Ruby の method なら、呼ぶのも 1 度になる）。

`eql?` を聞かれるのは引く側の鍵（`引く鍵.eql?(入っている鍵)`。CRuby と同じ。前は逆だった）。

String の鍵は凍結した写しにする。凍結済みのものと、String のサブクラスのものは、写さずにその object（CRuby と同じ）。

`compare_by_identity` は `select`・`filter`・`reject`・`slice`・`except`・`transform_values` の結果にも残り、default は残らない（`__empty`）。`dup`・`merge`・`compact`・`to_h` は両方残る。

### 出入りの多い Hash の費用

1 回あたりの命令数（trials/2026-12-25-garuby-callkinds の `call4-churn.tsv`、抜粋）。どの形も要素の数によらない。

| 形 | 要素 100 | 要素 20,000 | CRuby（20,000） |
|---|---|---|---|
| 同じ鍵の `delete` と入れ直し | 1,622 | 1,623 | 1,433 |
| 乱数の鍵の `delete` と入れ直し | 1,957 | 1,942 | 1,933 |
| queue（入れて `shift`） | 1,584 | 1,603 | 1,893 |
| stack（入れて末尾を消す） | 1,738 | 1,743 | 1,485 |
| LRU | 2,473 | 2,489 | 2,282 |
| 後ろを全部消した Hash の `each` | 469 | 470 | 378 |

索引の空きは半分以上を保つ（`filled` が消した印も数え、超えたら作り直す）。末尾の entry を出し入れするだけだと列は伸びないので、これが無いと印が索引を埋めて探索が終わらない。

## 途中で Ruby のコードが走る所

鍵の `hash`・`eql?`、値の `==`、`inspect`、block は利用者のコードで、その Hash を変えうる。戻った後に前の位置・索引・番地を使い続けないように、守り方を 2 つに決めている。

- **`walking`（位置で進むもの）**: `iter_lev` を上げて進み、例外・`break`・`throw` で抜けるときも下げる。その間、新しい鍵は RuntimeError（CRuby と同じ）、詰め直しは起きない。消すのはよい（位置は変わらない）
- **`RHash::moves`（1 つを探すもの）**: 入れる・消す・詰め直し・`clear`・中身の入れ替えのたびに進む番号。`eql?` から戻ったら見て、変わっていれば候補を取り直す（`hash_ask`）。一度尋ねた鍵には 2 度尋ねないので、`eql?` が毎回 Hash を変えても終わる
- **凍結**: 変える直前に見る（`hash_set_as` は探し終えた後、`__sweep` は block から戻って 1 つ変えるごと）。それまでに変えた分は残る（CRuby と同じ）。`delete` と Set は始めだけ見る（これも CRuby と同じ）

| 所 | 走るもの | 守り方 |
|---|---|---|
| `hash_find_rooted`（`[]`・`key?`・`fetch`・`delete`・`[]=` の探索） | `hash`・`eql?` | `hash` は候補を取る前に 1 度。`eql?` の後に `moves` を見る。`compare_by_identity` に変わっていれば、その見方で探し直す |
| `hash_set_as` で入れるとき | なし（String の写しは割り当てだけ） | 探した直後に入れる |
| `each`・`each_key`・`each_value`・`to_h { }`・`__iter` | block | `iter_lev` |
| `__sweep`（`select`・`reject`・`transform_values` と `!`、`delete_if`・`keep_if`・`compact`・`value?`・block つきの `merge`） | block | `walking`。写しか自分を位置で進み、位置で消す。鍵の `hash` は呼ばない |
| `put_all`（`update`・`merge`・`{**h}`・`rehash`） | 入れる先での `hash`・`eql?` | 渡した側が `walking`。`h.update(h)` は、中身の変わった鍵が新しい鍵になれば RuntimeError |
| `rehash` | `hash`・`eql?` | 別の Hash に入れ終えてから中身を入れ替える。途中の例外で元の中身は失わない |
| `Hash#hash`・`eql?`・`==`・`inspect` | 鍵と値の `hash`・`eql?`・`==`・`inspect` | 自分が `walking`。相手（`==` の右）は 1 つずつ探すだけ |
| `**opts` から名前のある鍵を除く（`bind_keyword_hash`） | `eql?`（同じ hash の object があるとき） | 呼び出しのための Hash で、ほかから見えない。register から毎回読む |
| C 拡張の `rb_hash_foreach` | C の関数 | `iter_lev`（gcext.c） |
| `transform_keys!` | block、渡した Hash と自分での `hash`・`eql?` | 組の写しを回り、1 組ごとに `delete` と `[]=` の探索（CRuby と同じ手順。途中の Hash は block から見える） |
| `slice`（`__pick`） | 引数の鍵の `hash`・`eql?`（自分と、作っている Hash で） | 鍵 1 つごとに探す。値は探した直後に読み、register の鍵と一緒に入れる |
| `format` の `%{x}`・`%<x>d` | default proc | 鍵は Symbol で、短い道。見つからなければ `default` を呼び、位置は残さない |
| Array の `uniq`・`\|`・`&`・`-`、`group_by`・`tally` | 要素の `hash`・`eql?` | 途中の Hash はほかから見えない。1 つごとに探す |
| `tally(h)` | 要素の `hash`・`eql?` | 渡した Hash はほかから見える。1 つごとに `h` を探して入れ、位置は残さない |

## 短い道（`RHash::quick`）

鍵が Symbol か Fixnum なら、Ruby のコードも割り当ても GC も無く場所が決まる。同じ hash の object が先にあれば（利用者の `hash` が作れる）普通の道に戻る。`hash_get`・`hash_set` の入口と、`opt_aref` の send（`[]` が組み込みのままで、見つかったとき）が使う。見つからないときは default があるので `Hash#[]` へ。

`update` は block が無ければ Rust の 1 つの loop（`__put_all`）。どちらの形も、サブクラスの `[]=` は呼ばない（CRuby と同じ。前は呼んでいた）。

## 命令数

trials/2026-12-25-garuby-callkinds の `call4-hash.tsv`（前 → 後、CRuby。1 回ずつ）: `{a: i, b: 1, c: 2}` 5,667 → 2,127（1,479）、`h[:c]` 1,089 → 399（321）、`h[:c] = i` 1,083 → 607（475）、`Thread.current[:x]` 2,118 → 1,257（686）、`h.merge(j)` 9,823 → 6,016（1,844）。

残り: `merge` は prelude の Ruby（`dup.update(*others)`）と `others.each` の block、`h["s"]` は byte ごとの hash。`each` が block を呼ぶ費用は前のまま。

## 試験

tests/rb `hash_rev_*_1225`（review の再現 10 本: 上の表の所で Hash を変える）、tests/once `hash_churn_1225`（消した跡が溜まる形 15 通りを 4 万個・12 万回。時間内に終わることを見るので、GC stress では流さない）、fuzzer の `hash_mix`（鍵の `hash`・`eql?`・`==`・`inspect` が、その Hash を消す・詰め直させる・空にする・例外や throw で抜ける）。

tests/rb `hash_frozen_midway_1225`（block・`hash`・`eql?` の中での凍結、`transform_keys!` の途中）、`hash_rev_dup_1225`、`hash_eql_always_1225`（`eql?` が毎回 Hash を変えても終わる。CRuby は終わらないので期待値は手で書いた）。

tests/rb `hash_index_1225`: 鍵の種類 7 × 大きさ 7（8 と 9 の間を含む）で、同じことをする組の列と、入れる・消す・引く・`shift`・`dup`・`rehash`・`update` を 160 手ずつ比べる。`hash_edges_1225`: 8 個の前後での消去、Float・Bignum・String の鍵、回っている途中の変更、Hash を変える・例外を投げる・GC を起こす `hash` と `eql?`、default proc、GC が動かす object。

### CRuby と違うまま残す所

鍵の `hash` が、その鍵を入れている途中の Hash を変える形（`h[k] = v` の `hash` の中で `h.clear` や `h[k2] = ..`。`hash_mix` の 9423・10873・16523）。CRuby は小さい Hash で、`hash` を呼ぶ前に決めた表の形で続け、同じ鍵が 2 つ並ぶか、途中の変更が失われる。garuby は `hash` が戻った後の Hash に入れる（どの鍵も 1 つで、引ける）。`eql?` の中で `compare_by_identity` にする形も、CRuby では引けない鍵が残り、garuby では残らない。

反復の中で、`delete` の鍵の `hash` が `shift` などでその鍵を先に消す形: CRuby では消えた鍵が戻って残り、garuby では残らない。また CRuby は Hash の鍵の String を 1 つの object にまとめるので、`compare_by_identity` にした Hash を同じ中身の literal で引ける。garuby は写しで、引けない。

空の Hash を引くとき、鍵の `hash` は呼ばない（CRuby も同じ。ただし CRuby は、9 個以上入れたことのある Hash では空でも呼ぶ）。
