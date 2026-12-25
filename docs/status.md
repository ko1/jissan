# 現状（2026-12-26）

garuby の、いまの性能・互換性・大きさと、これからの課題。目標と順番は [current_goals.md](current_goals.md)、細かい課題は [todo.md](todo.md)、
前の数字は [history.md](history.md)。数字の元と script は `~/ruby/src/trials/2026-12-26-garuby-status/`。

- 測った版: master 8772c90（2026-12-26 02:10 JST）。「待っている束」とあるものは入っていない
- 相手: CRuby 4.1.0dev fc64ea34e8（素・`--yjit`・`--zjit`）、monoruby 3ddbd0275d5c
- 平均は書かない。ばらつきは trials の `sp4/table.md`

## ひとことで

- **速い**: 小さいメソッド・ループ・数値・ivar・`each` / `map`。`--jit` は、目標にしてきた 13 本すべてで YJIT と ZJIT より速い。起動は CRuby の約 1/10
- **遅い**: `define_method`・`respond_to?`・`Struct`・組み込みへのブロック・何種類もの class が来る場所・大きいプログラムの `--jit`
- **動く**: 言語のほぼ全部、C 拡張（json・openssl・sqlite3・nokogiri・socket ほか、CRuby の C のソースのまま）、Optcarrot。待っている束を合わせると、手を加えない railsbench も
- **無い**: `Thread`・`Marshal`・rubygems / bundler（待っている束にある）、`Ractor`・`TracePoint`・`fork`・`Encoding::Converter`

## 性能

機械は sp4（AMD Ryzen 9 8945HS、専用、1 core に固定）、2026-12-26 05:47〜06:54 JST。

### 目標にしてきたプログラム（プロセス全体の秒。Optcarrot は fps で、大きいほど速い。5 回の中央値）

| | garuby | garuby --jit | CRuby | YJIT | ZJIT | monoruby |
|---|---:|---:|---:|---:|---:|---:|
| Optcarrot（fps） | 77.5 | 826.0 | 60.0 | 310.7 | 342.8 | 1349.6 |
| 起動（`puts 1`） | 0.002 | 0.002 | 0.021 | 0.021 | 0.021 | 0.032 |
| fib | 0.500 | 0.052 | 0.623 | 0.087 | 0.087 | 0.108 |
| tak | 1.613 | 0.192 | 1.982 | 0.259 | 0.260 | 0.348 |
| loop | 0.315 | 0.022 | 0.534 | 0.489 | 0.492 | 0.052 |
| gcd | 0.444 | 0.111 | 0.753 | 0.256 | 0.263 | 0.151 |
| nbody | 0.580 | 0.062 | 0.891 | 0.215 | 0.201 | 0.092 |
| mandelbrot | 0.355 | 0.024 | 0.825 | 0.234 | 0.260 | 0.047 |
| binary_trees | 0.327 | 0.044 | 0.262 | 0.097 | 0.079 | 0.072 |
| alloc_small | 0.294 | 0.186 | 0.496 | 0.373 | 0.309 | 0.297 |
| blocks | 0.160 | 0.037 | 0.203 | 0.101 | 0.100 | 0.054 |
| yield | 0.237 | 0.012 | 0.409 | 0.064 | 0.056 | 0.047 |
| inline_getter | 0.299 | 0.017 | 0.434 | 0.068 | 0.063 | 0.044 |
| inline_arith | 0.482 | 0.018 | 0.668 | 0.183 | 0.181 | 0.069 |

- `--jit` は YJIT・ZJIT のどちらよりも全部で速い。monoruby に負けるのは Optcarrot だけ
- `--jit` 無しで CRuby のインタプリタより遅いのは binary_trees だけ
- 12-24 の表（ce1fe7c。後に String ごとの encoding・割り込みの検査・正規表現・C 拡張が入った）と比べて、`--jit` は fib・tak・alloc_small が約 2 % 遅く、loop が 31 % 速い。素は tak +3.4 %、fib +2.2 %、yield +3.0 %、alloc_small +2.8 % 遅く、binary_trees は 9.4 % 速い。素の loop（+17 %）と `--jit` の mandelbrot（+20 %）はばらつき（12 %・41 %）と区別できない。原因は調べていない
- garuby には Thread が無く、GVL と切り替えの費用が無い（Thread を入れた版の命令数は、この 13 本で ±0.011 % 以内。binary_trees の `--jit` は −0.20 %）

### ruby-bench（目標にしていないプログラム。gem 無しで動く 42 項目、1 回の ms、3 回の中央値）

`*` は 40 回目、ほかは 5 回目。YJIT は 30 回呼ばれてから compile するので、短い項目は 40 回まで回した（`30k_variables` の YJIT は 5 回なので、比べられない）。
42 項目は何も出力しないので、sp4 の回で分かるのは終了コード 0 だけ。別に手元で、ブロックの戻り値を CRuby と比べて、42 項目とも素・`--jit` で一致した（`result_check.txt`）。
ただし、戻り値が計算の答えになるのは 7 項目（blurhash・fib・knucleotide・matmul・rubykon・send_rubyfunc_inline・sudoku）で、ほかは回数や `nil`。

`--jit` が YJIT より遅い 17 項目:

| | garuby | garuby --jit | CRuby | YJIT | 遅い理由（分かっているもの） |
|---|---:|---:|---:|---:|---|
| send_bmethod* | 477 | 458 | 236 | 3.80 | `define_method` の method を機械語から直接呼べない |
| respond_to* | 380 | 354 | 117 | 4.30 | 答えを覚えない |
| struct-new-no-escape* | 599 | 576 | 61 | 20 | Struct が Ruby で書いてある |
| send_cfunc_block* | 713 | 724 | 174 | 49 | 組み込みへ block を渡す呼び出し |
| ruby-xor* | 234 | 112 | 70 | 11 | 組み込みの呼び出し（jitbi で命令数 −59 %） |
| 30k_ifelse* | 220 | 399 | 290 | 50 | 直接の呼び出しの表が 1,024 個で尽きる（boot2 で直る） |
| 30k_methods* | 104 | 153 | 217 | 30 | 同上 |
| block_methods | 1759 | 1018 | 1639 | 314 | block の呼び出し |
| binarytrees* | 323 | 226 | 207 | 79 | block と Array の割り当て（jitbi で −29 %） |
| rubykon | 764 | 656 | 579 | 252 | |
| getivar-module* | 262 | 236 | 112 | 69 | Module の ivar が表の引き |
| throw* | 15 | 17 | 12 | 8.68 | |
| gvl_release_acquire* | 115 | 103 | 67 | 60 | |
| object-new-no-escape* | 180 | 47 | 119 | 28 | |
| matmul* | 312 | 132 | 282 | 107 | |
| blurhash* | 224 | 92 | 188 | 77 | |
| knucleotide* | 101 | 104 | 99 | 99 | String の部分文字列と Hash |

残りの 25 項目のうち、比べられない `30k_variables` を除く 24 は、`--jit` が YJIT より速い（全部の表は trials の `sp4/table.md`）。例: optcarrot 257（YJIT 677）、gcbench 172（277）、
nbody 7.36（18）、sudoku 38（64）、keyword_args 1.56（11）、setivar 0.98（2.54）。
`--jit` を付けると遅くなるのは 30k_ifelse・30k_methods・knucleotide・send_cfunc_block・throw。

### よく使う操作 1 回（120 操作の命令数。`~/ruby/src/trials/2026-12-26-garuby-runtime-ops/`）

- CRuby のインタプリタより 2 倍以上重いのが 29、koruby より 2 倍以上重いのが 52
- 重いものの多くは、garuby の中で Ruby で書いてある組み込み: Struct・`sum`・`inject(:+)`・`uniq`・`zip`・`tally`・`group_by`・`sort_by`・`min` / `max`

### railsbench（待っている束を合わせた試しの木。時間は測っていない）

温まった 1 リクエストの命令数（開発機、各 1 回）: garuby 8,289K・`--jit` 7,419K / CRuby 4.0.10 4,080K・YJIT 2,856K。最初に動いたとき（12-25）は 19,754K。

## メモリ（最大 RSS、MB）

| | garuby | garuby --jit | CRuby | YJIT |
|---|---:|---:|---:|---:|
| `puts 1` | 8 | 8 | 16 | 16 |
| fib・tak・nbody ほか、小さいもの | 8〜18 | 8〜19 | 16 | 16〜17 |
| str_concat | 13 | 14 | 70 | 70 |
| string_malloc_pressure | 32 | 33 | 719 | 677 |
| Optcarrot | 95 | 96 | 53 | 55 |
| gcbench | 101 | 101 | 56 | 57 |
| 30k_ifelse | 107 | 160 | 77 | 88 |
| splay | 550 | 551 | 314 | 314 |
| Rails、1,000 リクエストの後（試しの木、開発機、3 回） | 227 | 254 | 109 | 130 |

- 小さいプログラムは CRuby の約半分
- 生きている object が多いと 1.7〜2 倍。GC が 2 つの同じ大きさの領域の間を写す方式（Cheney）のため
- Rails は約 2 倍。生きている Ruby の object は約 8 MB（load-1 の測定）で、大半は object ではない。**内訳は調べていない**（bytecode・AST の byte 列・inline cache・表のどれが多いか）

## 互換性（照合先は CRuby master）

| | 結果 | 版 |
|---|---|---|
| ruby/spec の language | 80 file のうち 49 が全部通る。2,955 例を流して失敗とエラー 118 | 16ddf2d |
| ruby/spec の core | 2,159 file のうち 1,274 が全部通る。失敗とエラー 4,275（21,463 例） | 16ddf2d |
| CRuby の bootstraptest | 35 file のうち 18 が全部通る。2,281 例のうち失敗 572（Ractor 257、insns 196、yjit 48、thread 39） | 16ddf2d |
| rubyharness（1 行ずつ CRuby と比べる） | 一致 700,776 行・不一致 262,242 行、panic 0 | 16ddf2d |
| 自前の tests/rb | 614 本、merge の関門の mode で違い 0 | 8772c90 |
| 正規表現の乱数 | 10,000 本で違い 0 | 16ddf2d |

rubyharness の不一致は、無い機能で止まると、その file の残りの行を全部数える。core で失敗の多い所: Kernel 508・Thread 508・String 498・IO 460・Encoding 184・Process 169・Time 165・Range 161。
`Thread` を入れた版（thr1）は、rubyharness で PASS → FAIL 0 行・FAIL → PASS 5,851 行。

### gem（待っている束を合わせた試しの木。CRuby 4.0.10 でこの機械で動く 13 本）

- 同じ結果（10）: chunky-png・erubi・etanni・graphql・hexapdf・lee・psych-load・rack・ruby-json・tinygql
- 止まる（3）: mail（組み込みの `initialize` が public）・rubocop（凍結した Set の `hash`、`Range#bsearch`）— 直しは file1（関門中）。activerecord は試した環境の側（railsbench では動く）
- railsbench: 手を加えない `benchmark.rb` が最後まで動き、102 route の応答が素・`--jit` とも一致。残る当て木は stackprof の骨組みだけ

### 無いもの・違うもの（主なもの）

- 待っている束にある: Thread・Queue・ConditionVariable・Marshal・rubygems / bundler・時刻の TZ
- 無い: Ractor（main だけ）・TracePoint・`fork`・`Encoding::Converter` と EUC-JP / Shift_JIS の変換・`DATA`・`__callee__`・`require` なしの `pp`・`-W0`〜`-W2`・program を標準入力から読む形・`ObjectSpace.each_object`（Class / Module 以外）
- 違う: 名前解決の間は、ほかの Thread も止まる（thr1 と socket）。`#{}` の中の細かい警告、backtrace の内部の行

## 大きさと安全性

- Rust: bassan 1,587 行・jissan 3,288 行・garuby 72,195 行。Ruby で書いた組み込み 12,948 行。C 拡張の層 3,899 行（C）
- `unsafe`: 194 行（5 つの module と C 拡張の層の中。[unsafe.md](unsafe.md) に全部の理由）。依存する crate は無い（build の `cc` だけ）
- 2026-11-26 に始めて 30 日、1,633 commit

## いま待っている束

| branch | 中身 | 状態 |
|---|---|---|
| thr1 | Thread・Queue・Mutex・ConditionVariable・Timeout（docs/threads.md） | sp3 の関門の途中（全体テスト 3 mode で退行 0 行） |
| boot2 | Marshal・rubygems / bundler・Time と TZ・unpack・Struct の名前・伸びる JIT の表・require の索引 | 関門の順番待ち |
| file1 | `File.read`・`stat` などを Rust に、gem の誤り 2 つ、`Range#bsearch` ほか | sp2 の関門の途中 |
| jitbi | 組み込みを機械語から安く呼ぶ | review ずみ。boot2 の後 |
| jitpic → jit3 | 何種類もの class が来る場所、`define_method`、`respond_to?` | jitpic は review ずみ、jit3 は作業中 |

## これからの課題

大きいものから。どちらの team が持つかは current_goals.md。

1. **railsbench を master で**: 上の束を入れて、master そのもので流し、sp4 で時間を測る
2. **ランタイムの操作**: Ruby で書いた組み込みを Rust に。Struct → 配列の集計 → block を渡すもの → String（todo の先頭）
3. **JIT**: `define_method`・`respond_to?` → block を渡す呼び出し → `super`・`*rest`
4. **メモリ**: Rails の 227 MB の内訳を調べる。GC の 2 倍の領域（世代別・mark-compact のどれにするかは、測ってから）
5. **互換性の穴**: `DATA`・`pp`・`__callee__`・コマンドの option・`fork`・TracePoint・encoding の変換
6. **ruby-bench の残り**: gem の要る項目を sp4 で測る（gem を入れて、CRuby で動くようにしてから）
7. **関門を軽くする**: いま full で sp3 の 1.5〜3 時間。時間切れの重いテストを分ける
