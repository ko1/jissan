# method の本体を、初めて呼ばれるときに compile する

2026-12-25（load-1）。大きな gem を読む program では、読んだ method のほとんどが呼ばれない。読むときには「どんな引数の、どこに書かれた method か」だけを作り、本体の BASSAN / OBASSAN は初めて呼ばれるときに作る。

## 1. 測ったこと（7df177e、開発機、命令数 M、1 回ずつ）

`examples/load_stages.rs`（段を 1 つずつ足して流す）で、library の全 file を読むだけ（`if $nope` で包んで走らせない）。

| | 読む行数 | prism の parse + serialize | Rust の AST | compile（BASSAN・検証・lower・割り当て） | 計 | CRuby master（起動の分を引く） |
|---|---|---|---|---|---|---|
| load_big.rb | 9,801 | 49 | 35 | 364 | 448 | 99 |
| activerecord | 69,646 | 204 | 124 | 1,514 | 1,842 | 446 |
| activesupport | 32,657 | 85 | 51 | 626 | 762 | 190 |
| rubygems | 57,112 | 163 | 101 | 1,379 | 1,643 | 349 |
| mail | 66,752 | 426 | 314 | 4,647 | 5,386 | 415 |
| rubocop | 122,110 | 359 | 220 | 2,353 | 2,932 | 784 |
| aws-sdk-s3 | 84,322 | 179 | 101 | 1,277 | 1,557 | 314 |

parse だけなら CRuby の全部より少ない。8 割が compile なので、そこをしないのがいちばん効く。

## 2. 延ばすもの・延ばさないもの

- **延ばす: `def` の本体**（引数の既定値の式も）。`def` は新しい scope を開くので、外側の変数・`captured` の判定・`it`・loop・`rescue` のどれとも関係が無い。外から要るのは file ごとのこと（encoding・refinement の印）だけ
- 延ばさない: class / module の本体とトップレベル（読むとすぐ走る）、block（外側の関数の変数の置き場所〔環境か register か〕が block の中身で決まる。`captured` は本体を歩けば分かるが、外側の AST の木と scope の列を持ち続けることになる）。延ばした `def` の中の block・入れ子の `def`・class の本体は、その `def` と一緒に（入れ子の `def` はもう 1 度延ばして）作る
- 延ばさない `def`: compile だけが見つける SyntaxError を持ちうるもの（本文に `retry` の字がある、`yield` と `class <<` の両方がある）、heredoc があって file のどこかにそれらの字があるもの（本文が node の範囲の外にありうる）、`using` が効きうる file の全部（docs/refinements.md 2。byte 列を歩いて、`using` の呼び出しか、`:using`・`"using"` の literal か、label の `using:` と literal でないものを渡す `send` の両方があるか。label・同じ名前の変数・comment だけなら延ばす）。`refine` の block の中の `def` は、refinement の印を付けて延ばす

## 3. 何を持っておくか

| 案 | 持つもの | 初めて呼ぶときの仕事 | |
|---|---|---|---|
| Rust の AST | 1 行あたり 1 KB 前後（node は 100 byte を超える） | compile だけ | 大きすぎる |
| **prism の serialize した byte 列** | source の 0.7〜2 倍（activerecord 2.4 MB → 3.0 MB） | その `def` の分だけ AST に読む + compile | **これ** |
| source の範囲から読み直す | source（1 倍） | もう 1 度 parse（magic comment・前方の文脈を渡し直す） | 走る method は parse が 2 倍、prism の文脈の再現が要る |

prism は `DefNode` にだけ長さを書いていて（飛ばして読むため）、AST に読むときも本体を飛ばせる。番地・名前の表・行の表は file 全体のものをそのまま使うので、行番号・`__LINE__`・flip-flop と `/o` の番号は、先に作ったときと同じになる。延ばした `def` が 1 つも無い file の byte 列は捨てる。

## 4. 読んだ時に作るもの

- **関数の番号は読んだ時に決める。** `Method::Func(番号, ..)` は表・alias・Method object・cache に写されるので、変えない
- 中身の無い `Code`（`Code::is_deferred`）: 引数の数と種類は本物。`arity`・`parameters`・`source_location`・`inspect`・`ruby2_keywords` は、これと `sigs` で答え、本体を作らない。frame の大きさは「どんな register の列にも入らない」値、`simple` は偽
- 本体の Regexp の literal の検査（SyntaxError と `$VERBOSE` の警告）は読んだ時に、書かれた順でする。byte 列を歩いて literal だけを見る（AST は作らない）。`/` も `%r` も無い本文は歩かない

## 5. 初めて呼ぶとき（`Vm::compile_deferred`）

- 呼び出しの速い道には検査を足さない。`send_miss`（inline cache を埋める前）で作る。そこを通らない呼び出し（組み込みから・refinement・`send`）は `enter_func` に来て、frame が register に入らないので遅い道に落ち、そこで作ってやり直す
- できた本体は、file は元のまま、表は後ろに足した unit（`eval` と同じ足し方）。`codes[番号]` を差し替える。元の番号から新しい unit の番号への対応（`Vm::homes`）を、BASSAN（JIT）・`ScopeInfo`（`binding`・`eval`）・refinement の写しを引く所だけが見る。中の block の `ScopeInfo::parent` は新しい方の番号
- file ごとの compile の設定（組み込みの file か、`binding` / `eval` の名前があるか）は 1 つの値 `compile::Settings` で、unit が持ち、延ばした本体は丸ごとそれで作る。**file で決まる設定を足すときは `Compiler` でなく `Settings` に**（写し忘れが起きない）
- `import_methods` などが関数を写すときは、その関数と中の `def` を先に全部作る（Regexp の literal・`/#{x}/o`・`END` は、元と写しで 1 つ）
- 自分で frame を積む入り口（`enter_names`・`bind_site` ほか）は、`Code::is_deferred` を先に見るか、`simple`・`direct` が偽なことで避ける。足すときは tests/rb `deferred_def_1225` にその形を足す
- その間、Ruby のコードも GC も割り込みも走らない（literal は byte 列のまま unit に入り、object を作らない）。だから GC の root は増えず、2 本の Thread が同時に来る形も起きない（VM の lock を持ったまま終わる）
- 失敗（まだ無い構文の NotImplementedError、native stack が足りない SystemStackError）は、その呼び出しの例外。中身の無い `Code` は残り、次の呼び出しでまた試す。**先に作る形では、対応していない構文は file を読む時に process を終わらせていた**

## 6. JIT・道具

- profile は本物の `Code` の中の数なので、作ってから数え始める。機械語が埋める相手（`simple` な関数）は必ず作られている
- `--dump`・`--dump-code` と `GARUBY_EAGER_COMPILE=1` は、今までの形（全部を先に作る）

## 7. 長い literal の配列（`dup_array`）

割り当て器は、同時に生きている値の数の 2 乗かかる。mail の Ragel の表（数千個の Integer の配列）がこれに当たっていた。

- 要素が全部、ヒープの object でない literal で 32 個以上なら `dup_array`（要素は unit の表に 1 つ。評価するたびに新しい Array）。短いものは、機械語がその場で作る `new_array` のまま
- それ以外で 1,024 個を超える Array の literal は、1,024 個ずつ `new_array` して `concat_array` でつなぐ
- Hash の literal は前のまま（todo）

## 8. 前と後（7df177e → load1、開発機、命令数 M の 2 回の小さい方。かっこは最大メモリ MB）

| | 前 | 後 | CRuby master |
|---|---|---|---|
| `1` だけ | 17.7（17） | 6.0（17） | 24.7（17） |
| load_big.rb | 470.9（21） | 76.3（17） | 123.7（16） |
| activerecord | 1,885（41） | 約 610（25） | 470（20） |
| activesupport | 794（22） | 238（17） | 214（17） |
| rubygems の全 file | 1,677（32） | 475（18） | 373（18） |
| mail | 5,507（126） | 959（58） | 439（27） |
| rubocop | 3,002（61） | 833（34） | 806（27） |
| aws-sdk-s3 | 1,579（34） | 約 480（24） | 339（23） |
| Rails の環境（rubygems なし、当て木つき、1 回） | 40,392（307） | 30,046（182） | 5,876（95、4.0.10） |

- library の行は、file を読むだけ（`if $nope` で包む）。class の本体も走らない
- Rails の環境では、`def` 約 26,900 個のうち 2,532 個だけが compile された。コードに関わるメモリは約 110 MB → 63 MB（うち byte 列 16 MB、JIT だけが使う BASSAN 29 MB。1 回、内訳は構造体の大きさからの計算）
- branch boot1（`require` と定数の直し）と合わせると、Rails の環境は 14,264 M（`GARUBY_EAGER_COMPILE=1` で 18,410 M）、rubygems つきの起動は 329 M（同 553 M、CRuby 142 M）。1 回ずつ

残りの内訳（`load_stages`、起動を除く）: activerecord 601 = prism 204・AST 85・compile 312、mail 876 = 426・305・145、aws-sdk-s3 469 = 179・83・207。
まだしていないことの見積もり（測ったのは命令の数の割合。作ってはいない）:

- class の本体の block も延ばす: 読む時に作る BASSAN の命令のうち、block は activerecord で 13 %（外側の変数に触らないものはその半分）、aws-sdk-s3 で 11 %、rubygems で 6 %。全体では数 % にしかならないので、しない
- 整数の並ぶ配列を、AST を作らずに読む: mail の AST 305 M の大半（全体の約 3 割）。ほかの library では現れない

Rails の環境の 182 MB（m5、1 回、`/proc/self/smaps` と `GARUBY_GC_STATS`）: malloc の領域 約 135 MB（コードに関わる表と byte 列 63 MB、残り約 70 MB は class・method の表、Symbol、AST を捨てた後の隙間で、分けていない）、Ruby のヒープ 約 30 MB（生きているのは 7.7 MB。半空間なので 2 倍と余り）、実行ファイルと拡張 15 MB。

## 9. 試験

- tests/rb: `deferred_def_1225`（初めて呼ぶ道の種類、stack の底、Fiber）・`deferred_files_1225`（読んだ時に出す誤りと警告、encoding、refinement）・`long_literals_1225`。関門の `rbcheck` は `GARUBY_EAGER_COMPILE=1` でも流す
- jitfuzz の mode `eager`・`jit1-eager`: 先に作る形と同じ結果か
- `examples/load_stages.rs` の `dump`: 出るコードの全文。速さだけの変更で md5 が変わらないことを見る
