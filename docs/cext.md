# C 拡張: CRuby の C API の互換層

C 拡張の gem を、ソースを変えずに garuby の `ruby.h` で build し直して動かす層（user 2026-12-24「B いきましょう　koruby と同じ感じでいいかな」）。
手本は koruby（`~/ruby/astro/sample/koruby/docs/c_ext_api_design.md` 9 章、`builtins/cext.c`）。順番と規模は docs/rails-plan.md の束 4。

| 置き場 | 中身 |
|---|---|
| `crates/garuby/cext/include/` | 拡張に見せる header（`ruby.h` と、それを読むだけの `ruby/*.h`） |
| `crates/garuby/cext/gcext.c` | `rb_*` の C の側: 可変引数、setjmp / longjmp、型の変換と誤りの文言、`st_table` |
| `crates/garuby/src/cext/mod.rs` | Rust の側の本体（safe）: 呼び出し、method の登録、T_DATA、読み込み |
| `crates/garuby/src/cext/ffi.rs` | C との境目。この層の `unsafe` は全部ここ（docs/unsafe.md 7） |
| `crates/garuby/src/heap/handles.rs` | handle の表（safe） |
| `crates/garuby/cext/build.sh`、`cext/test/` | 拡張を build する script、試験 |

## 1. 拡張が見る VALUE

garuby の object は GC で動く。拡張の C は VALUE を C の変数・static・構造体に置いたまま Ruby を呼ぶので、番地は渡せない。

**即値はそのまま渡す。** garuby の Fixnum・flonum・nil（4）・true（0x14）・false（0）は CRuby と同じ bit なので、header のマクロは 1〜2 命令で済む。違うのは 3 つで、header の側で吸収する。

| 値 | garuby | CRuby | header |
|---|---|---|---|
| Symbol | `番号 << 8 \| 0x0c` | 同じ形 | `ID` も同じ語にする。`ID2SYM` / `SYM2ID` はそのまま。0〜255 は 1 文字の演算子（`rb_funcall(x, '+', ..)`） |
| undef | 0x34 | 0x24 | `Qundef` を 0x34 に |
| class・module | 即値（`番号 << 8 \| 0x2c`） | object | `SPECIAL_CONST_P` は偽を返す。`STATIC_SYM_P` は下 8 bit を見る |

**heap の object は handle で渡す。** handle は、表の番号と世代を 1 語にしたもの（`世代 << 35 | (番号 + 1) << 3`）。下 3 bit が 0 で、世代は 1 から始まるので、即値とは重ならない。

| | koruby | garuby | 理由 |
|---|---|---|---|
| handle の値 | cell の番地 | 表の番号 + 世代 | 中身を取るのが配列参照になり、`unsafe` が要らない。使い回した番号の古い handle は世代で見分ける |
| object → handle | hash の表。GC のたびに作り直す | object の header の `identity` の語に番号を置く（最上位 bit が印）。元の identity は表に移す | 引くのは load 2 回で、作り直しが無い |
| C の変数にある handle | frame ごとの列に全部記録し、抜けるまで生かす | GC のときに拡張の C stack と register を保守的に読む | 1 回の長い呼び出しの途中でも回収できる。受け取るたびの記録が要らない |

### 1.1 handle の寿命

**object が生きている間、handle は 1 つで変わらない。** 番号が空くのは、その object が死んだ GC だけ。C の frame を抜けたことや、`dmark` が届いたかどうかでは空かない。だから拡張は VALUE を `==` で比べてよい。

空いた番号は次の object が使う。そのとき世代を 1 つ増やすので、**古い handle が別の object を指すことはない**。使えば「a C extension used the dead VALUE」で止まる。照合は 1 語の比較で、どの build でも行う（検査 build だけにしていない）。世代は 29 bit で、同じ番号を 5 億回使うと 1 周する。

object を生かすもの:

| VALUE がある所 | 生きるか | CRuby では |
|---|---|---|
| C の変数・引数・`argv` の配列（拡張が書き換えたものも）・register・`alloca`（拡張の関数が動いている間） | 生きる（stack を読む） | 同じ |
| 呼び出しをまたぐもの: `rb_ensure`・`rb_rescue2`・`rb_block_call`・`rb_hash_foreach`・`st_foreach` を呼んで待っている関数の変数 | 生きる。間に Ruby や別の C が動いていても、待っている frame は同じ stack の上にある | 同じ |
| 切り替えられて止まっている Fiber の、拡張の変数 | その Fiber が生きていれば生きる（Fiber の stack も読む） | 同じ |
| `ALLOCV` の buffer、`RARRAY_CONST_PTR` の写し | 生きる（garuby が持ち、中を読む）。method が終わると buffer ごと無くなる | 同じ |
| `rb_gc_register_address`・`rb_global_variable` した変数 | 生きる | 同じ |
| `rb_gc_register_mark_object` したもの | ずっと生きる | 同じ |
| T_DATA の struct で、`dmark` が `rb_gc_mark` するもの | T_DATA が生きていれば生きる | 同じ |
| struct や `xmalloc` した領域に置いただけで、`dmark` しないもの | **死ぬ。** 次に使うと上の文言で止まる | 死ぬ。ただし番地の再利用次第で、たまたま動いて見える |

`RB_GC_GUARD` の要否も CRuby と同じ（compiler が変数を消せば見えない）。

### 1.2 1 回の長い呼び出し

最初の設計は「frame が受け取った handle を全部記録し、抜けるまで生かす」だった（koruby と同じ）。json の parse や sqlite の loop のように 1 回の呼び出しが長いと、捨てた object も handle も溜まる。koruby は handle が 2^17 個増えるごとに GC を頼んでいるが、frame が持つ分は減らない。
これを撤回し、stack を読む形にした。世代があるので、stack の 1 語が「いま使われている handle と全部の bit で一致するか」を確かめられ、偶然の一致はほとんど無い。

実測: 1 回の C の呼び出しで `rb_str_new` を捨てながら回すと、10 万回でも 2,000 万回でも最大 16 MB。同じ測り方で 100 万個を持ち続けると 121 MB になる（測り方が増加を見られることの確認）。

### 1.3 identity の語

`object_id`・`compare_by_identity`・object の既定の `hash` は、どれも `Heap::identity` を通る。handle を持つ object では、そこが表の値を返す。

- `object_id` は handle の有無と前後で変わらない。
- `dup` は新しい header を作るので、identity も handle も引き継がない。
- WeakMap を作るときも `Heap::identity` を使えばよい。
- header の `flags` は使わない。String の `flags` の bit 5〜6 は enc-1 の coderange が使う。JIT は割り当てで identity を 0 と書くだけなので、ぶつからない。

## 2. GC とのつなぎ

`Heap` が handle の表を持ち、回収の間は `Collector` に移す（`externals`・`side` と同じ扱い）。

1. root: 動いている拡張の stack と register、到達した Fiber の stack、frame の buffer、登録した番地、ずっと生かすもの。handle ごとに 1 回だけ `forward` し、印を付ける。拡張が動いていない文脈の stack は読まない。
2. T_DATA（`Kind::Data`）に届いたら `dmark` を呼ぶ。中の `rb_gc_mark(h)` は 1 と同じ処理。
3. 最後に表を 1 回歩く: 印があるか object が写されていれば新しい番地に、なければ空きに戻す。

- `dcompact` は呼ばない（拡張が持つのは handle なので変わらない）。`rb_gc_location` は引数を返す。write barrier は何もしない（世代別ではない）。
- `dfree` は object が死んだ回収の終わりに呼ぶ（`RUBY_TYPED_FREE_IMMEDIATELY` の有無によらない）。終了時に残ったものも呼ぶ。CRuby と同じく、中で Ruby の API を呼んではいけない。
- handle を 1 つ作るたびに heap に費用を付ける（`Heap::charge`）。handle だけが増えても回収が来る。
- `ruby_xmalloc` と仲間が取った大きさも、64 KiB たまるごとに費用に付ける（CRuby の `malloc_increase` と同じ役目）。nokogiri の文書や zlib の stream は handle 1 つで数百 KB を持つ。これが無いと、捨てた文書 320 個で 425 MB、開いたままの `Deflate` 1,200 個で 73 MB 増えた（付けると増えない。`cext/test/stage3/memory.rb`）。付ける前に解放した分は引く。
- `GARUBY_GC_STRESS`・fresh-ranges・`GARUBY_GC_STRESS_CALLS` はそのまま効く。
- `GC.start` は、拡張が読まれていればその場で回収する（ふつうは次の割り当てまで待つ）。
- `RUBY_TYPED_EMBEDDABLE` の struct は `dfree` の後に garuby が解放する（CRuby が埋め込まなかったときと同じ）。
- `dmark` の中では `RB_TYPE_P` と T_DATA の struct を見られる。`RARRAY_LEN` は 0 を返す（要素は Array が自分で印を付ける）。`dfree` の中の `rb_gc_unregister_address` は次の GC で効く。ほかの API を呼んだら、文言を出して止める。

## 3. 文字列と配列の中身の番地

`RSTRING_PTR` は、GC をまたいで動かない `char *` を返す約束。

| 案 | 良い点 | 悪い点 |
|---|---|---|
| **中身を動かない block に移す**（採用、koruby と同じ） | 拡張は CRuby と同じ書き方で読み書きできる。1 度移せば次からは load だけ | 初回に malloc 1 回と全体の写し |
| 写しを渡し、抜けるときに書き戻す | heap に触らない | 呼び出しのたびに写す。途中で Ruby が書き換えると食い違う |
| 拡張が動く間 GC を止める | 写しが要らない | 長い呼び出しで memory が伸びる。C の構造体に番地を残す拡張は動かない |

garuby の heap には、4 KiB 以上の中身を置く動かない block（`LARGE`）がすでにある。小さい String も、番地を取られたときにこの block へ移すだけで、collector は変えない。

- 移すときに 1 byte 余分に取り、末尾に NUL を置く（garuby の String は NUL で終わらない）。`rb_str_set_len` も置く。2 度目からは、長さが変わったときだけ置く: 拡張は長さを変える前にその先へ書いていることがある（`rb_str_buf_new` → `RSTRING_PTR(s)[i] = c` → `rb_str_set_len`）。`StringValueCStr` はいつも置く。
- 文字列が伸びて block が変わると番地も変わる（CRuby と同じ）。`rb_str_locktmp` は何もしない。
- `RARRAY_CONST_PTR` は要素の VALUE の写しで、その C の呼び出しが終わるまで有効。同じ Array には同じ場所を返し、中身を今の要素にする（loop の中で毎回呼ぶ拡張のため）。**`RARRAY_PTR` に書いても Array には届かない**（koruby と同じ制限）。書き戻しは `RARRAY_ASET` / `rb_ary_store` で行う。socket と io/console が使う `rb_ary_ptr_use_start` / `_end` は、end で書き戻せるので段 3 で足す。
- `rb_ary_new_from_values` は渡された VALUE を 1 回写す。`RARRAY_LEN`・`RARRAY_AREF`・`RSTRUCT_GET` は関数呼び出し（費用は 8 章）。header に object の配置を書けば速くなるが、`unsafe` を拡張の側へ増やすことになるので今はしない。

**小さい String を移す費用**: 作ったばかりの String の番地を 1 回取ると約 560 命令（malloc と解放を含む、8 章の `ptr_new` と `ptr` の差から組み込みの literal の分を引いた見積もり）。railsbench の記録（`tables/needs.tsv`）では、拡張の呼び出しは 1 リクエストに約 44 回（openssl 22・sqlite3 15・digest 5・json 2）。1 回に 2 つ移すとしても 5 万命令ほどなので、「GC が起きない間だけ番地を貸す」速い形は作らない。`erb/escape`・`cgi/escape` は記録に回数が出ていないので、段 2 で build したときに数え直す。

同じ String を返す API:

- `rb_sym2str` は Symbol ごとに 1 つの String で、Symbol と同じく死なない（`CextVm::symbols`）。`RSTRING_PTR(rb_sym2str(sym))` は GC の後も使える。
- `rb_interned_str` と仲間は、同じ byte の String が生きているあいだ同じものを返す（`CextVm::interned`）。表は handle の語だけを持ち、root ではない: object が死ぬと語が無効になり、次の登録で入れ直す。json の key のような使い捨ての文字列で表が増え続けない。

## 4. 例外と、C のフレームを飛び越える動き

**決まり: longjmp は Rust のフレームを 1 つもまたがない。**

```
Rust: cext::call  →  C: gcx_enter（setjmp）→ 拡張の関数 → C: rb_funcall → Rust: api の関数 → Vm::send
                        ↑                                      │  Err を Vm に置き、印の値を返して戻る
                        └──────── longjmp ─────────────────────┘
```

- `rb_*` は C の関数。Rust の側の関数は `Result` を C に出さず、失敗なら `Vm` に置いて `GCX_RAISED` を返す。C はそれを見て、いちばん内側の `setjmp` へ飛ぶ。
- 拡張の method へ入るたびに `setjmp` するので、C → Ruby → C → raise でも、飛ぶのは内側の C の範囲だけ。間の Rust は普通に戻る。
- `break`・`throw`・`return`（ブロックから）も garuby では `Err` なので同じ道を通る。
- `rb_protect`: 捕まえたものを `$!`（`rb_errinfo`）に object として置く。jump も garuby の `ensure` と同じ object の形にする。`rb_jump_tag` はそれを投げ直す。`rb_ensure`・`rb_rescue2` も同じ部品。
- signal の handler は、C が Ruby を呼んでいる間（その Ruby が検査する所）、`rb_thread_check_ints`、`rb_thread_call_without_gvl` から戻った所、`rb_protect` と `rb_rescue2` が例外を止めた所で動く。handler が投げた例外は、C のその関数から投げられたものと同じ（`rb_ensure` は動く。`rb_protect` の中なら state になる）。C だけの loop は、CRuby と同じで `rb_thread_check_ints` を呼ばない限り止まらない。`ubf` は呼ばない: `rb_thread_call_without_gvl` の中で待つ関数は、自分で戻るまで待つ。
- `rb_errinfo` は C が今扱っている例外だけ（`CFrame::errinfo`）。CRuby と同じで、呼び出しを囲む Ruby の `rescue` の例外は見せない（見せると sqlite3 の `step` がそれを投げ直す）。C の `rb_rescue2` の handler から Ruby を通って呼ばれた C の関数には、間に `rescue` が無ければ同じものが見える。
  `$!` と `cause` は逆に、囲む `rescue` の例外が先（`CFrame::outer`）、無ければ C のもの。`break`・`throw` の途中の後始末では nil（中の jump の object は見せない）。
- `rb_iter_break` は `rb_block_call` が置いた `catch` への `throw`（koruby と同じ）。
- **Fiber**: 拡張の frame の記録は `Ctx` にあるので一緒に入れ替わる。`setjmp` の列の先頭（C の thread-local）は、切り替えの前後で退避して戻す。

可変引数の関数（`rb_raise`・`rb_funcall`・`rb_sprintf`・`rb_scan_args`・`rb_struct_define`）は stable の Rust で定義できない。どれも `gcext.c` に書き、prism と同じ `cc` で binary に入れる。

## 5. method の登録と呼び出し

`rb_define_method` の関数は、普通の組み込み（`Method::Builtin`）として登録する。組み込みの関数には「どの method か」が渡らないので、番号だけが違う小さい関数を 4,096 個用意し、番号で（C の関数、arity）を引く（koruby と同じ。garuby では const generics で書く。番地の表にすると起動のたびに 4,096 個の再配置が走る〔+5 万命令〕ので、`match` で選ぶ）。

- `Method` の種類は増えない。interpreter・JIT・`alias`・`define_method`・`Method#==` は手を入れずに動く。
- arity は −2〜15。同じ（関数、arity）には同じ番号を使う。4,096 を超えたら NotImplementedError。
- `rb_call_super` は、いま動いている組み込みの frame の（class、名前）から先を探す。
- allocator（`rb_define_alloc_func`）は class の表に置き、`Class#new`・`allocate`・`dup`・`clone` が見る。`Class#new` では「作れる種類が無い」という既存の遅い分岐の先にあり、ふつうの class の道は変わらない。JIT は `Kind::Plain` の class しか割り当てを inline しないので、そのままで正しい。

**費用の目標**は、引数 0 の C の method 1 回が、garuby の組み込み + 100 命令以内だった。**届いていない**（+約 210。8 章）。

## 6. 読み込みと build

- **ファイル名は `foo.garuby.so`**。koruby の `foo.kompat.so` とは ABI が違い、gem の置き場は共有されるので、名前を分ける。素の `.so`（CRuby 用）は探さない。
- 名前を付け間違えたものも、header が埋め込む印の symbol `garuby_cext_abi_1` が無ければ LoadError にする。
- `require "x"` は `x.rb` → `x.garuby.so` の順（CRuby と同じ）。`x.so` と書けば `x.garuby.so` だけを探す。`$LOAD_PATH` の後に `GARUBY_EXTDIR` も見る。
- `dlopen` して `Init_x` を拡張の frame の中で呼ぶ。`rb_*` は garuby の binary が公開する。
- build はまず script（`cext/build.sh`、拡張ごとの作り方は `build-ext.sh`）。mkmf と `gem install` はまだ無い。
- nokogiri の libxml2・libxslt・libgumbo は `cext/build-nokogiri-ports.sh` が、`gem install` が `cache/` に残した platform なしの gem（中に source と patch がある）から、gem の `extconf.rb` と同じ選択で静的に作る。network は使わない。
- **header は koruby の `cext/include/ruby.h` を出発点にする。** 作者は同じ。変えるのは即値と `ID` の表し方（1 章）、印の symbol、足りない宣言。

strscan・stringio・monitor は garuby の自前のものを使い、この層に載せない（strscan は Onigmo の構造体を直接触る。docs/rails-plan.md）。

### 5.1 C の API が呼ぶ method

CRuby の `rb_str_append` や `rb_hash_aset` は、利用者が `String#<<` や `Hash#[]=` を上書きしていても、元の処理をする（ActiveSupport の SafeBuffer・HashWithIndifferentAccess がこれに頼る）。`gcext.c` は 2 つを使い分ける。

- `CORE*`: その class の garuby 自身の method を直接呼ぶ。利用者が上書きした分は、上書きされる時に元の記録を取っておく（`CextVm::replaced`）。
- `SEND*`: CRuby も method を呼ぶ所。
- `OWN*`: class や module 自身の method（`Time.at`・`Encoding.find`・`Struct.new` …）で、`CORE*` と同じ。

2026-12-25（sock-1）に、`gcext.c` の `SEND` を全部 CRuby のソースと突き合わせた。socket の review で、`rb_io_close` が利用者の `close` を呼び、`close` の中で `close_write` を呼ぶ class が無限に再帰したため。約 80 か所を `CORE` / `OWN` に直した（Time・Range・Regexp・MatchData・Rational・Complex・Encoding・`String#encode`・Proc・Method・Struct・Thread・GC・例外の生成・IO）。残した `SEND` は、CRuby も method を呼ぶもの: `rb_inspect`・`rb_obj_as_string`・`rb_hash`・`rb_equal`・`rb_eql`・`rb_cmpint`・`rb_io_write`・`Warning.warn`・`rb_range_values`（Range でないもの）・`rb_obj_encoding` の File。例外は次の 3 つ:

- `rb_mutex_*`: CRuby は直に行う。Thread の束（thr1）が書き直すので触っていない。
- `rb_class_new`: `Class.new` を通るので、`inherited` を呼ぶ（CRuby は呼ばない）。
- IO でないものを渡した `rb_io_close` など: CRuby は壊れる。garuby はその method を呼ぶ。

`cext/test/review/own.rb` が、これらの method を全部、呼ばれたことを記録する版に置き換えて CRuby と比べる（95 件）。違いとして残るのは、Ruby で書いた組み込みが別の組み込みを名前で呼ぶ所（docs/todo.md）。まだ読まれていない組み込みの file（docs/lazy-core.md）の method は、`core` が先に読む。

逆に、拡張が組み込みの method を上書きすることもある（`rb_define_method(k, "hash", ..)`）。garuby の中には「組み込みの method なら既定の動き」とみなして近道をする所がある。拡張の method が既にある組み込みを隠すときは、method の記録の名前に印を付け、近道の側は名前を比べる（`Sym::hiding`・`Vm::is_default`）。backtrace や `Method#name` には出ない。

## 7. 守れないこと

- `RBASIC(obj)->flags` のように object の中を直接読む拡張は build で落ちる。
- `RARRAY_PTR` への書き込みは届かない（3 章）。
- `Method` でない所の違いは `cext/test/known-diff.txt`。
- 8 個を超える引数の `rb_funcall` の途中で止めた Fiber を捨てると、その引数の列（1 つ 8 byte）は返らない（Rust の stack の上の `Vec`）。8 個までは漏れない。
- `rb_integer_pack` / `rb_integer_unpack` の `nails` は NotImplementedError（黙って違う値を返さない）。
- `rb_block_proc` は呼ぶたびに別の Proc（`==` は真）。`rb_iter_break` は `rb_block_call` の block の中でだけ使える（C の method が、自分を囲む Ruby の block の loop を抜けることはできない）。
- 拡張が `rb_protect` の後に例外を消さずに戻ると、CRuby は（`rescue` の外で）`$!` にそれを見せる。garuby は消す: 残すと、後で `rb_errinfo` を見る拡張（sqlite3 の `step`）が古い例外を投げ直す。
- `rb_thread_call_without_gvl` と `rb_nogvl` は普通に呼び、戻ってから signal を見る。`ubf` は呼ばない（4 章）。
- `rb_econv_*` は、変換を分けて渡す本物の `Encoding::Converter` ではなく、`String#encode` を部分ごとに呼ぶもの。状態を持つ変換は BOM つきの UTF-16 と UTF-32 だけで、`rb_econv_convert` は 1 文字ずつ（`ECONV_AFTER_OUTPUT`）だけ。garuby に変換が無い組（EUC-JP → UTF-8 など）は、変換せずに通すのでなく NotImplementedError にする。例外の文は `UTF-16` でなく `UTF-16BE` と言い、壊れた surrogate の後の読み直し（CRuby は 1 byte 戻す）はせず、印の無い UTF-16 は `invalid: :replace` でも例外になる。
- `rb_obj_hide` は何もしない（`RBASIC_CLASS` が 0 にならない）。zlib はこれで自分の buffer かどうかを見分けるが、違うときの道（切り出して作り直す）でも結果は同じ。
- `rb_ractor_make_shareable` は配列・Hash の鍵と値・Struct・インスタンス変数を全部たどって凍結するが、共有できないもの（Proc・IO など）を断らない（CRuby は Ractor::IsolationError / Ractor::Error）。
- `rb_io_t` は呼び出しごとの写し。C が書いた `fd`・`mode`・`pathv`・`rbuf.off` は届く（10.1）。ほかの欄（`encs`・`timeout`・`finalize`・`write_lock` など）は無いので、使う拡張は build で落ちる。その呼び出しより長く `rb_io_t *` を持つ拡張は守れない（ext/socket・openssl・io/console・io/nonblock には無い）。
- `rb_str_locktmp` は二重の lock を断るだけで、garuby の method は lock を見ない。
- encoding の API（`rb_enc_*`）は garuby の encoding（docs/encoding.md）をそのまま使う。`rb_encoding *` は encoding ごとに 1 つの、動かない構造体で、読めるのは `name`・`min_enc_len`・`max_enc_len`・番号だけ（onigmo の関数の field は無い）。coderange は「C が書いたかもしれない」所（`rb_str_modify`・`rb_str_set_len`・`rb_str_modify_expand`・`ENC_CODERANGE_CLEAR` / `SET`）で不明に戻し、`ENC_CODERANGE` は分かっているときだけ答える。CRuby と同じで、これらを呼ばずに番地から書く拡張では古いままになる。文字コードの変換は `String#encode` にあるものだけ（EUC-JP・Shift_JIS などへの変換は無い）。

## 8. 実測

### 8.1 呼び出しの費用

開発機、`perf stat -e instructions:u`、20 万回と空のループの差を 1 回あたりにしたもの、3 回の最小（`cext/test/bench.rb`、2026-12-24）。同じ `bench.c` をそれぞれの header で build した。

| 1 回の中身 | CRuby | garuby | garuby `--jit` | koruby |
|---|---:|---:|---:|---:|
| 組み込み（`s.frozen?`。C を呼ばない） | 111 | 302 | 228 | 196 |
| 引数 0 で nil を返す（`nop0`） | 184 | 511 | 437 | 533 |
| String 1 つを受けて返す | 201 | 574 | 504 | 681 |
| arity −1、引数 2 | 219 | 591 | 520 | 708 |
| `RSTRING_LEN` | 202 | 609 | 539 | 695 |
| `RSTRING_PTR`（同じ String） | 206 | 711 | 641 | 713 |
| `RSTRING_PTR`（毎回新しい String） | 578 | 1600 | 1353 | 1429 |
| `rb_str_new` | 576 | 739 | 665 | 917 |
| `rb_funcallv`（Ruby の空の method） | 709 | 1061 | 996 | 872 |
| `rb_yield` | 722 | 1157 | 1177 | 751 |
| 100 要素を `RARRAY_LEN` + `RARRAY_AREF` で足す | 908 | 10917 | 10847 | 5305 |
| `TypedData_Get_Struct` して足す | 207 | 595 | 521 | 581 |
| `X.new`（allocator が C） | 1410 | 2713 | 2390 | 1987 |

- 呼び出しそのもの（`nop0` − 組み込み）は、CRuby +73、garuby +209、koruby +337。
- garuby の内訳: Rust の側（引数を handle に、frame の記録、`$!`）が約 130、setjmp と関数の振り分けが約 90。
- 配列の要素を 1 つずつ読むのは、`RARRAY_LEN` と `RARRAY_AREF` が 1 回約 54 命令。koruby の約 2 倍。
- 時間は測っていない。

**本物の拡張の、引数なしの method**: `Digest::SHA256#digest_length`（10 万回の差、ループを引いた値、2026-12-25。garuby は段 2 の木、koruby の値は ideas `koruby-cext-call-boundary` から）。

| | CRuby | garuby | garuby `--jit` | koruby |
|---|---:|---:|---:|---:|
| `digest_length` | 483 | 1021 | 948 | 1067 |
| `update("abc")` | 835 | 1704 | 1634 | — |
| `Digest::SHA256.hexdigest("abc")` | 11576 | 20891 | 20394 | — |

koruby が railsbench で見つけた余計な仕事は、この設計には無いか安い:

- Class と Module（koruby では包む回数の約 1/4）は即値なので、包まない。
- 同じ object を包み直すとき（koruby では 68 %。別の呼び出しでの Statement・Digest・Cipher と、同じ呼び出しの中）は、header の語が handle の番号を持つので、表を引かずに 1 語読むだけ。呼び出しごとの「持ち直し」と、抜けるときの「離す」も無い（1.1）。
- Encoding は C の側では番号で、object を包むのは `rb_enc_from_encoding` のときだけ。

残る固定費の減らし方の案（段 2。まだ測っていない）: `digest_length` の中身は `rb_ivar_get` など C の API の呼び出しで、`api.rs` の `ivar_get`（`try_get_ivar` を含む）が大きい。呼び出しの側は、(1) `$!` を nil のときは書かない、(2) 引数 0〜3 の形ごとに `gcx_enter` の振り分けを省く、(3) 例外を投げない関数（ほとんどの読み取り）には要らない `setjmp` を、`rb_*` が最初に投げうる所まで遅らせる。(3) は C の frame を越えて戻る先が要るので、できるかどうかから確かめる。

### 8.2 拡張を使わない program

`tools/bench_counts.sh` の 13 本 × 2（`--jit` 無し・有り）を、merge した木（64416f5）と、その直前の master（171db18）で比べた。増えた中でいちばん大きいのは Optcarrot の +0.058 %（`--jit` で +0.050 %）で、決めていた ±0.05 % を少し超えた。原因は調べていない。減ったのは alloc_small の −1.05 %（−1.74 %）、binary_trees の −0.18 %（`--jit` では +0.002 %）、blocks の −0.09 %（−0.08 %）。ほかは ±0.01 % 以内。減った理由も調べていない。起動（`p 1`）は +18.5 千命令（1,718 万から）。

### 8.3 API の数

`rb_*` / `ruby_*` を 671 個公開している（段 3 の (a)(c) で +23）。railsbench の 24 個の拡張が要る 487 のうち、412 がある。足りない 75 は、socket・strscan・monitor・stringio のものと、CRuby の header の macro が展開する名前（`rb_gc_writebarrier`・`rb_errno_ptr` など。garuby の header では呼ばない）（`cext/test/coverage.sh` が拡張ごとの残りを出す）。
Thread・IO の関数には、名前はあるが中身が仮のものがある（7 章）。「ある」は「CRuby と同じに動く」ではない。試験で CRuby と比べたのは `cext/test/` の範囲。

### 8.4 動く拡張（段 2）

どれもソースは変えていない（`cext/build-ext.sh`）。`cext/test/stage2/` を CRuby と比べる。

| 拡張 | 確かめたこと |
|---|---|
| digest（md5・sha1・sha2・rmd160・bubblebabble）、erb/escape、cgi/escape、bigdecimal、psych（libyaml）、sqlite3 | CRuby と全部一致 |
| openssl | CRuby と全部一致。`openssl.rb` が `require` する socket も本物（8.6）。TLS の接続は `stage3b/apps.rb` |
| date | CRuby と全部一致（後読みの正規表現が入ってから） |

素・`--jit`（閾値 1）・小さいヒープ + poison・GC stress（17 回に 1 回）+ fresh-ranges の 4 通り。8 種類の使い方（digest・json・psych・bigdecimal・date・cipher・sqlite3 の select とエラー）をそれぞれ 3 万回くり返しても RSS は増えない（32〜55 MB）。
railsbench は、これらを使い、正規表現・Thread・IO などを当て木で補った形（trials 2026-12-24-garuby-rails-gap の `shimgate`）で、102 route の応答が CRuby 4.0.10 と一致した。

### 8.5 動く拡張（段 3 の (a) と (c)、cext-3、2026-12-25）

ソースは変えていない。`cext/test/stage3/` を CRuby master と比べる（6 種類、567 行 + 端末の入力）。

| 拡張 | 確かめたこと |
|---|---|
| etc・io/nonblock | CRuby と全部一致 |
| zlib（deflate / inflate・crc・gzip・自作の object を IO に・File） | 一致。違いは EUC-JP の変換（garuby に無い）と、壊れた UTF-16 / 32 を変換しながら読むときの文と読み直し（7 章）だけ |
| io/console（端末なし・`script` の端末・端末からの入力） | 一致。違いは `StringIO#getch` / `getpass`（garuby の StringIO に `generic_readable` が無い）だけ |
| nokogiri 1.19.7（libxml2 2.13.9・libxslt 1.1.43。XML・HTML4・HTML5・CSS・XPath と Ruby の関数・書き換え・Builder・SAX・push・Reader・DTD・Schema・RelaxNG・XSLT・encoding） | CRuby と 192 行全部一致。試験の側で補うのは `Gem::Version` だけ（`stub/gem.rb`） |

gumbo（HTML5）の library は 1.19.4 の gem の source から作った（1.19.7 は platform つきの gem しか手元に無く、source が入っていない）。CRuby の側も同じ library で build して比べている。
railsbench の `shimgate` は、骨組み 5 つ（etc・zlib・io/console・io/nonblock・nokogiri）を 1 つずつ外しても、全部外しても（`explore/shim-1abcd-cext3.rb`）、素と `GARUBY_JIT=1` で 5,663 行が一致（IO・File・Dir・正規表現の当て木も外してある）。拡張の骨組みで残ったのは socket だけだった。

### 8.6 socket（段 3 の (b)、sock-1、2026-12-25）

`ext/socket`（CRuby master fc64ea34e8）と `socket.rb` を変えずに build し、`cext/test/stage3b/` を CRuby と比べる（port・fd・pid は伏せる。相手は 127.0.0.1・::1・UNIX と、子 process の CRuby だけ）。

| 試験 | 中身 |
|---|---|
| `addr.rb`（75 行） | 定数・sockaddr・Addrinfo・getaddrinfo / getnameinfo・Option・AncillaryData・getifaddrs と、それぞれの誤り |
| `conn.rb`（86 行） | TCP（IPv6 も）・UNIX・UDP・Socket。close_read / close_write / shutdown、`*_nonblock`、`IO.select`、timeout、fd と credential の受け渡し、abstract、`accept_loop`、`udp_server_recv` |
| `apps.rb`（35 行） | net/http（keep-alive・chunked・gzip・timeout）・open-uri・`IO.select` の server・Fiber の server・TLS（自己署名、両方の側）・https・子 process と共有する socket・signal |
| `fuzz.rb`（45 seed、手で多く） | 乱数で選んだ操作の列（review の生成器から）。半分は読み書きを 1〜4 byte に偏らせ、拡張の写しが長く生きる形にする: 先読みの長さが同じで中身が違う列は、そうしないとほとんど出ない |
| `block.rb`（31 行） | blocking の fd・待つ間の signal・fd と memory が残らないこと |
| `review/first.c`（41 件） | C から初めて呼ばれる Ruby の method（本体はそのとき作られる。docs/lazy-compile.md） |
| `review/iofptr.c`（53 件）・`rv2.c`（65 件、review のもの） | `rb_io_t` の写し（10.1）: 書いた後の例外・`throw`・`break`、Ruby の側の close / reopen、2 つの Fiber、`rb_wait_for_single_fd`・`rb_thread_fd_select` ほか |

違いは 2 種類だけ（`known-diff.txt`）: `Marshal` が無い、Thread が無い（名前を渡した `Socket.tcp` は address の種類ごとに Thread を作る）。
CRuby の `test/socket`（243 件）は、Thread・`Marshal`・`objspace` の要らないものが全部通る。thr1（f69c1e7）と仮に合わせた木では、`Marshal`（4 件）と `objspace`（1 件）のほかは全部通り、上の Thread の違いも消える（相手の子 process を garuby にしても一致）。
わざと壊した 9 通り（差分を届けない・取り直さない・Fiber で入れ替えない・`MSG_DONTWAIT` を付けない・聞かずに `accept` する、ほか）は、どれも `iofptr`（2 つは GC stress のときだけ）か `block`（2 つは Thread の行だけ）で落ちる。
railsbench の `shimgate` は、拡張の骨組みを全部外しても（trials の `explore/shim-1abcd-cext3-sock.rb`）、素と `GARUBY_JIT=1` で 5,663 行が一致。本物が読まれたことは `$LOADED_FEATURES` と、`socket.garuby.so` を抜くと落ちることで見た。Thread・`Marshal`・prism などの当て木はまだ要る。

## 9. 段 3 の引き継ぎ

### 9.1 IO とのつなぎ

`gcext.c` は IO の状態を `io::for_c`（fd・`FMODE_*`・先読みの残り）で読み、読み書きと待ちは IO の method を呼ぶ。`rb_io_wait` は `IO#wait` なので、待つのは blop の 1 か所（docs/io.md 2）。残る違い:

- `rb_io_get_write_io` は自分を返す。popen の書く側（`wfd`）は別の IO object でないので、`rb_io_descriptor` は読む側の fd を返す。
- `rb_file_open_str` は `File.new`、`rb_io_open_descriptor` は `for_fd` を呼ぶ（CRuby は method を呼ばない）。
- 端末の `VMIN` 0・`VTIME`（`IO#getch(min: 0, time: 0.2)`）は、`io.rs` の `io_fill` が termios を見て、その時間で「何も来なかった」にする。

### 9.2 socket

済み（8.6、設計は 10 章）。

### 9.3 落とし穴

**要る関数の一覧の出し方**: `cext/test/coverage.sh GARUBY tables/capi-symbols.tsv`（表は trials 2026-12-24-garuby-rails-gap）が、拡張ごとに「n of m」と足りない名前を出す。表は CRuby で build した `.so` の `nm` なので、garuby の header では要らない名前（`rb_gc_writebarrier`・`rb_errno_ptr`・`ruby_strtod` など、CRuby の header の macro が展開するもの）が混じる。最後は `build-ext.sh` に recipe を足して build し、compile と link の失敗を見る（link は通っても、読み込みの `RTLD_NOW` で未定義が分かる）。`gcx_*` の表を増やすときは、`gcext.c` の `GCX_API` と `api.rs` の `api!` に同じ順・同じ名前で足す（読み込み時に比べる。型は比べない）。

**拡張ごとの落とし穴**:

- `-DHAVE_...` は、その gem の `extconf.rb` と、CRuby で install したときの `mkmf.log` / `Makefile` から取る。足りないと別の道の C になる（json 2.17 は `HAVE_CPUID_H` が無いと build できない）。gem の Ruby の側と C の側の版を揃える（json は `JSON_GEM`）。
- socket: `openssl.rb` が `require "socket"` するので、openssl を使う所では socket も build する。
- zlib・io/console・io/nonblock・etc・nokogiri は済み（8.5）。nokogiri の Ruby の側は `Gem::Version` を使う（rubygems が無い間は `stage3/stub/gem.rb`）。
- 試験の `t` は例外も 1 行として比べるので、試験の側の書き間違いも「両方で同じ NoMethodError」で一致する。新しい試験は CRuby の出力の `raised` の行を 1 回読む（nokogiri の最初の版で、大半の行がこれだった）。
- monitor・stringio・strscan は garuby 自身のものを使う。strscan は Onigmo の構造体を直接触るので作らない。

**試験の足し方**: 関数ごとの試験は `cext/test/review/NAME.c` と `NAME.rb`（1 行 1 件の `label: 値`。CRuby でも build して出力を比べ、6 通り中の 4 通りで流れる）。拡張は `build-ext.sh` の recipe と `cext/test/stage2/NAME.rb`、`run.sh` の `two` に名前。garuby 本体の不足による違いだけ、理由を付けて `known-diff.txt` に書く。直した所は、わざと壊した版で試験が落ちることを 1 回確かめる。最後に `CHECKING=1`（検査 build、呼び出しごとの GC）と `shimgate`。メモリは同じ操作を数万回くり返して RSS を見る。

## 10. socket（段 3 の (b)、sock-1）

CRuby の `ext/socket` を、ソースを変えずに build する。`socket.rb` も CRuby の lib のまま。

### 10.1 `rb_io_t`: C が書いたものを IO に届ける

socket は `MakeOpenFile` した構造体に fd と mode を書き、後から `mode` の bit を立てたり消したりし（`close_read`、`FMODE_NOREVLOOKUP`、family の覚え）、`pathv` を置き、先読みの残り（`rbuf`）を自分で取っていく。garuby の IO の本体は `IoData`（docs/io.md 1）で、C に番地を渡せない。

| 案 | 良い点 | 悪い点 |
|---|---|---|
| **写しを持ち、C と Rust の境目で差分を合わせる**（採用） | `io.rs` はほとんど変えない。拡張を使わない IO に費用が無い | 合わせる所を漏らすと食い違う。だから境目を 1 か所（関数の表）にまとめる |
| `IoData` の fd と mode を、C と共有する構造体に移す | 食い違いが起きない | IO の全部の道が 1 段の間接になる。構造体を読むたびに `unsafe` か `Cell` が要る |
| 読み書きを関数にする | 単純 | `fp->fd = fd` は代入なので、ソースを変えないとできない |

決まり: **Rust が動くときは `IoData` が、C が続きを走るときは写しが、いつも今の値。**

- 写しは IO ごとに 1 つで、最初に `GetOpenFile` した拡張の frame が終わるまで生きる（`buffer_new`）。同じ IO を 2 回 `GetOpenFile` しても同じ番地が返る（CRuby と同じ）。
- C から Rust へ行く関数のうち Ruby を動かしうるもの（`send`・`core`・`yield_values`・`check_ints` ほか）は、表の入口を包んである: 呼ぶ前に C が書いた**差分**（変わった bit だけ）を `IoData` に届け、戻ったら写しを取り直す。写しが 1 つも無ければ、比較 1 回だけ。
  - 一覧（`HOOKED`）の漏れは `tools/check_cext_hooked.rb` が見る（関門の `static` の段）。Ruby を動かすには空いている register の番号（`top`）が要るので、表の関数が `a.top()`・`a.blk` を使うか、`top` を自分で見つける関数（`ec.sp`・0）を呼ぶかで分かる。後の形は、凍結した object に書いたときの FrozenError の文面が利用者の `inspect` を呼ぶ道（`str_cat`・`ary_push`・`ivar_set`）で、最初の版では漏れていた。signal の handler は `check_ints` と、待つ関数だけで動く。回収（`Drop`・`dfree`）は Ruby を動かさない。除外は `block_proc` と `frame`（理由は道具の中）。
- `gcx_enter` を抜けるとき（普通に戻る・例外の両方）にも届ける。`fp->fd = fd` の後に例外で抜けても、fd は IO の持ち物になり、GC が閉じる。
- 写しの列は Fiber ごと（`gcx_swap`）。2 つの Fiber が同じ IO を持っていても、届けるのは差分なので上書きし合わない。
- `rbuf` は、残りがあるときだけ String に写して `ptr` / `len` を見せ、`off` が進んだ分を `IoData` から捨てる。`wbuf` は `len` だけ。残りがあるうちは毎回写し直す: 長さが同じでも中身は違いうる（最初の版は長さだけを見て、前の byte を渡した）。

### 10.2 BasicSocket

`IO` の子で、`IoData` を 1 つ持つ普通の IO（`Kind::Io`）。双方向で fd は 1 本、`wfd` は -1。先読み（`rbuf`）と書き残し（`wbuf`）は別の buffer で、socket では `lseek` が失敗するので、読み書きを切り替えても先読みは残る。`sync` なので `write` は溜めない。

- `close` は `IO#close`（書き残しを書き、待っている blop を終わらせ、fd を閉じる）。`close_read` / `close_write` / `shutdown` は拡張のもの: `shutdown(2)` を呼び、mode の bit を消す。両方消えれば `rb_io_close`。
- `FMODE_NOREVLOOKUP`・`FMODE_UNIX`・`FMODE_INET`・`FMODE_INET6` は `IoData::mode` の空いている bit に置く（`dup` で写る）。
- `RFILE(io)->fptr` は、初期化していない IO で NULL。

### 10.3 待つ所

| C の関数 | garuby |
|---|---|
| `rb_io_wait`・`rb_io_maybe_wait*` | `blop_wait(Poll)`（popen の書く側だけ `IO#wait`）。先読みの残りは見ない。hang up は「読める」、error は「読めて書ける」で、頼んでいない分も返す。期限は引数か `IO#timeout`。`EINTR` なら signal を見て、待たずにもう一度 |
| `rb_wait_for_single_fd`・`rb_thread_fd_select`・`rb_thread_wait_fd`・`rb_io_wait_readable(fd)` | fd の番号の列で `blop_wait(Poll)`（表に `poll` を 1 つ足す） |
| `rb_io_blocking_region`・`rb_thread_call_without_gvl` | その場で呼ぶ。socket は拡張が `SOCK_NONBLOCK` で作るので、`accept`・`recvfrom`・`send`・`connect` は `EAGAIN` / `EINPROGRESS` で戻り、上の関数で待つ |
| `getaddrinfo`・`getnameinfo` | 拡張が自分の thread で呼び、条件変数で待つ（`rb_native_cond_*` は pthread の薄い包み）。**garuby はその場で待つので、名前解決の間は signal の handler も Thread も止まる**（`ubf` を呼ばない）。`resolv_timeout:` は拡張が条件変数の期限で行うので効く |

**blocking の fd**（`for_fd`・`recv_io` でよそから来たもの、利用者が戻したもの）: そのまま system call に入ると、signal の handler も Thread も止まる。`O_NONBLOCK` は open file description の印で、同じ fd を持つほかの process にも見えるので、変えない。代わりに、拡張が呼ぶ system call をその 1 回だけ待たせない（`include/ruby/garuby_socket.h`。`build-ext.sh` が `-include` で読ませるので、ソースは変わらない）:

| 呼び出し | blocking の fd で |
|---|---|
| `recvfrom`・`recvmsg`・`sendto`・`sendmsg` | `MSG_DONTWAIT` を足す。`EAGAIN` なら拡張がいつもの所で待つ。stream の `MSG_WAITALL` は、残りを待って読む |
| `send` | 同じ。blocking の socket の `send` は全部送るまで戻らないので、残りを待って送る（signal の handler が例外を投げれば、そこまで） |
| `accept` | `poll(0)` で聞き、無ければ `EAGAIN`。聞いてから呼ぶまでの間にほかの process が取ると、次の接続まで中で待つ（signal は `EINTR` で効く） |
| `connect` | 手段が無いので、つながるか失敗するまで中で待つ（signal は効く）。`connect_timeout:` は、CRuby と同じで blocking の fd には効かない |
| `sendmsg`（stream、大きい data） | 送れた分だけの数を返す（CRuby は全部送る） |

拡張が作る thread（名前解決）は signal を全部止めて始まる（同じ header が `pthread_create` を包む）。signal の handler は interpreter の thread だけで動く決まりのため（docs/unsafe.md 5）。その thread から `rb_*` は呼べない（呼ぶのは `rb_native_*`・`rb_thread_prevent_fork`・`rb_thread_register_exiting` だけで、どれも VM に触らない）。

EMFILE は拡張が `rb_gc_for_fd` で GC してからもう一度試す。

### 10.4 `rb_io_t *` を持ち続ける所

ext/socket の `fptr` は全部、1 つの関数の変数か、その関数の stack の上の構造体（`recvfrom_arg`・`udp_send_arg`）にある。static や T_DATA の中に置く所は無い（`ext/socket/*.c` の `rb_io_t` を全部見た、2026-12-25）。ブロックを呼ぶ前後で持ち続ける所も無い。待つ関数（`rb_io_maybe_wait*`）をまたいで使うのは `rsock_s_recvfrom`・`rsock_bsock_sendmsg` / `recvmsg`・`udp_send_internal`・`rsock_s_accept` で、写しはそこで取り直される。
