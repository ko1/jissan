# C 拡張: CRuby の C API の互換層

C 拡張の gem を、ソースを変えずに garuby の `ruby.h` で build し直して動かす層（user 2026-12-24「B いきましょう　koruby と同じ感じでいいかな」）。
手本は koruby（`~/ruby/astro/sample/koruby/docs/c_ext_api_design.md` 9 章、`builtins/cext.c`）。順番と規模は docs/rails-plan.md の束 4。

| 置き場 | 中身 |
|---|---|
| `crates/garuby/cext/include/` | 拡張に見せる header（`ruby.h` と、それを読むだけの `ruby/*.h`） |
| `crates/garuby/cext/gcext.c` | `rb_*` の C の側: 可変引数、setjmp / longjmp、型の変換と誤りの文言、`st_table` |
| `crates/garuby/src/cext/mod.rs` | Rust の側の本体（safe）: 呼び出し、method の登録、T_DATA、読み込み |
| `crates/garuby/src/cext/ffi.rs` | C との境目。この層の `unsafe` は全部ここ（docs/unsafe.md 5） |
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

**heap の object は handle で渡す。** handle は表の番号（`(番号 + 1) << 3`。下 3 bit が 0 で、0 ではない）。

| | koruby | garuby | 理由 |
|---|---|---|---|
| handle の値 | cell の番地 | 表の番号 | 中身を取るのが範囲検査つきの配列参照になり、`unsafe` が要らない。壊れた VALUE は未定義動作でなく panic になる |
| object → handle | hash の表。GC のたびに作り直す | object の header の `identity` の語に番号を置き、flag を立てる。元の identity は表の側に移す | 同じ object は必ず同じ handle（`==` で比べられる）。引くのは load 2 回で、作り直しが無い |
| frame が持つ handle | frame ごとの列と、cell の参照数 | 文脈（`Ctx`）ごとの 1 本の stack。frame が抜けたら切り詰める | 抜ける処理が 1 回の truncate。Fiber の切り替えで文脈ごと入れ替わる |

### 寿命

- **handle は object が生きている間ずっと同じ。** 死んだ object の handle は、その GC で空きに戻る。
- **LOCAL**: 拡張の method が動いている間にその method が受け取った object は root（引数と self は register が root）。method が抜けると root でなくなる。
- **PERM**: `rb_gc_register_mark_object` したもの。class は即値なので要らない。
- **登録した番地**（`rb_gc_register_address`・`rb_global_variable`）: GC のたびに C の変数を読み、その handle の object を root にする。
- **それ以外**（構造体に置いただけのもの）は `dmark` の `rb_gc_mark` が届いたときだけ生きる。CRuby と同じ決まり。

1 回の C の呼び出しの中で受け取った handle は、その呼び出しが終わるまで全部生きる。1 回の呼び出しで大量の object を捨てながら回る拡張は、CRuby より memory を使う（koruby も同じ）。

## 2. GC とのつなぎ

`Heap` が handle の表を持ち、回収の間は `Collector` に移す（`externals`・`side` と同じ扱い）。

1. root: 動いている文脈の LOCAL、到達した Fiber の LOCAL、PERM、登録した番地。handle ごとに 1 回だけ `forward` し、印を付ける。
2. T_DATA（`Kind::Data`）に届いたら `dmark` を呼ぶ。中の `rb_gc_mark(h)` は 1 と同じ処理。
3. 最後に表を 1 回歩く: 印があるか object が写されていれば新しい番地に、なければ空きに戻す。

- `dcompact` は呼ばない（拡張が持つのは handle なので変わらない）。`rb_gc_location` は引数を返す。write barrier は何もしない（世代別ではない）。
- `dfree` は object が死んだ回収の終わりに呼ぶ（`RUBY_TYPED_FREE_IMMEDIATELY` の有無によらない）。終了時に残ったものも呼ぶ。CRuby と同じく、中で Ruby の API を呼んではいけない。
- handle を 1 つ作るたびに heap に費用を付ける（`Heap::charge`）。handle だけが増えても回収が来る。
- 検査: 検査 build は死んだ handle の番号を使い回さず、使ったら「a dead handle」で止める。`GARUBY_GC_STRESS`・fresh-ranges・`GARUBY_GC_STRESS_CALLS` はそのまま効く。

## 3. 文字列と配列の中身の番地

`RSTRING_PTR` は、GC をまたいで動かない `char *` を返す約束。

| 案 | 良い点 | 悪い点 |
|---|---|---|
| **中身を動かない block に移す**（採用、koruby と同じ） | 拡張は CRuby と同じ書き方で読み書きできる。1 度移せば次からは load だけ | 初回に malloc 1 回と全体の写し |
| 写しを渡し、抜けるときに書き戻す | heap に触らない | 呼び出しのたびに写す。途中で Ruby が書き換えると食い違う |
| 拡張が動く間 GC を止める | 写しが要らない | 長い呼び出しで memory が伸びる。C の構造体に番地を残す拡張は動かない |

garuby の heap には、4 KiB 以上の中身を置く動かない block（`LARGE`）がすでにある。小さい String も、番地を取られたときにこの block へ移すだけで、collector は変えない。

- 移すときに 1 byte 余分に取り、末尾に NUL を置く（garuby の String は NUL で終わらない）。`rb_str_set_len` も NUL を置く。
- 文字列が伸びて block が変わると番地も変わる（CRuby と同じ）。`rb_str_locktmp` は何もしない。
- `RARRAY_CONST_PTR` は要素の handle の写しで、その C の呼び出しが終わるまで有効。**書いても Array には届かない**（koruby と同じ制限）。`RARRAY_LEN`・`RARRAY_AREF`・`RSTRUCT_GET` は関数。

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
- `rb_iter_break` は `rb_block_call` が置いた `catch` への `throw`（koruby と同じ）。
- **Fiber**: 拡張の frame と LOCAL は `Ctx` にあるので一緒に入れ替わる。`setjmp` の列の先頭（C の thread-local）は、切り替えの前後で退避して戻す。

可変引数の関数（`rb_raise`・`rb_funcall`・`rb_sprintf`・`rb_scan_args`・`rb_struct_define`）は stable の Rust で定義できない。どれも `gcext.c` に書き、prism と同じ `cc` で binary に入れる。

## 5. method の登録と呼び出し

`rb_define_method` の関数は、普通の組み込み（`Method::Builtin`）として登録する。組み込みの関数には「どの method か」が渡らないので、番号だけが違う小さい関数を 4,096 個用意し、番号で（C の関数、arity）を引く（koruby と同じ。garuby では const generics で書く）。

- `Method` の種類は増えない。interpreter・JIT・`alias`・`define_method`・`Method#==` は手を入れずに動く。
- arity は −2〜15。同じ（関数、arity）には同じ番号を使う。4,096 を超えたら NotImplementedError。
- `rb_call_super` は、いま動いている組み込みの frame の（class、名前）から先を探す。
- allocator（`rb_define_alloc_func`）は class の表に置き、`Class#new`・`allocate`・`dup`・`clone` が見る。JIT は `Kind::Plain` の class しか割り当てを inline しないので、そのままで正しい。

**費用の目標**: 引数 0 の C の method 1 回が、同じことをする garuby の組み込み + 100 命令以内。koruby は未計測と書いている。実測は 8 章。

## 6. 読み込みと build

- **ファイル名は `foo.garuby.so`**。koruby の `foo.kompat.so` とは ABI が違い、gem の置き場は共有されるので、名前を分ける。素の `.so`（CRuby 用）は探さない。
- 名前を付け間違えたものも、header が埋め込む印の symbol `garuby_cext_abi_1` が無ければ LoadError にする。
- `require "x"` は `x.rb` → `x.garuby.so` の順（CRuby と同じ）。`x.so` と書けば `x.garuby.so` だけを探す。`$LOAD_PATH` の後に `GARUBY_EXTDIR` も見る。
- `dlopen` して `Init_x` を拡張の frame の中で呼ぶ。`rb_*` は garuby の binary が公開する。
- build はまず script（`cext/build.sh`）。mkmf と `gem install` は段 3。
- **header は koruby の `cext/include/ruby.h` を出発点にする。** 作者は同じ。変えるのは即値と `ID` の表し方（1 章）、印の symbol、足りない宣言。

strscan・stringio・monitor は garuby の自前のものを使い、この層に載せない（strscan は Onigmo の構造体を直接触る。docs/rails-plan.md）。

## 7. 守れないこと

- `RBASIC(obj)->flags` のように object の中を直接読む拡張は build で落ちる。
- `RARRAY_PTR` への書き込みは届かない（3 章）。
- `rb_thread_call_without_gvl` は、いまは普通に呼ぶだけ（int-1 と束 6 の後に作る）。
- encoding の API は、String ごとの encoding（enc-1）が入るまで UTF-8 として答える。

## 8. 実測

（段 1 の終わりに書く）
