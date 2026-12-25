# rubyharness で測る garuby のカバレッジ

`~/ruby/rubyharness`（saruby・koruby と共有する、CRuby を正解にした差分テスト）を garuby に
当てる。`make test`（`CAT=array` で絞る、`STRESS=1` で GC stress）。止まった理由の集計は
`ruby tools/why.rb`（各ファイルの最初のエラー行を数える）。

garuby はファイル全体を先にコンパイルするので、未対応の構文が 1 つあるとファイルの
出力は全部なくなる。行単位の PASS 数は、ほとんど「コンパイルできたファイル」の数で決まる。

## 2026-12-25（io-2: File / Dir / IO と子 process の前後）

mt の全体は gates/io-2-1.txt（比べた file は 3,527、前 = master c682bec（re-1 の前）、後 = io2 の ecdaa40、正解は CRuby master fc64ea34e8）。単位は出力行。

| | PASS 前 → 後 |
|---|---:|
| `--jit` 無し | 600,003 → 650,137 |
| `--jit`（しきい値 30） | 597,788 → 652,017 |
| `GARUBY_NO_OPT=1` | 600,001 → 652,015 |
| GC stress と影の表（`GARUBY_CHECK_LOCALS=1`） | 592,367 → 647,670 |

- PASS から FAIL の行は、`long_body_split_1128`（コンパイルが二次だった。直した）、負荷の時間切れ（`cov_branch14_1128`・`cov_fn88`・`garuby_enc_loop`。命令数は前と同じか少ない）、`t48_audit_1220` の 1 行（todo）。
- GC stress では `sort_merge_paths`・`io_universal_newline_read` も時間切れになる。前者は変数が object を持ち続けるようになり、割り当てごとの GC が見る量が増えた（命令数 1,937 億 → 1 兆 6,083 億。stress でなければ 14.5 億 → 15.1 億）。後者は前はすぐ止まっていた。
- re-1 を取り込んだ後（6669497、前 = master f570098）は、触った範囲の io・file・dir・process・regexp・string・str・cov・garuby を流して、PASS から FAIL は 0 行（gates/io-2-2.txt・io-2-3.txt）。全体は流し直していない。
- 前は途中で止まっていた program が先へ進み、`Thread` が無い所（束 6）で止まるようになったものが 5 本ある。
- ruby/spec（language・core、2,239 file）は基準より良い file が 343、悪い file は 0。基準を上げた。

## 2026-12-25（re-1: 本物の正規表現の前後）

関門の `mt-plain` ほか（gates/re-1-1.txt、3,522 file、前 = master 66f04e1（encoding・C 拡張の段 1 まで）、後 = d23fdf4、正解は CRuby master fc64ea34e8）。単位は出力行。

| | PASS 前 → 後 | PASS から FAIL |
|---|---:|---:|
| `--jit` 無し | 594,877 → 625,586 | 18 行（3 本） |
| `--jit`（しきい値 30） | 594,568 → 625,586 | 同じ 18 行 |
| GC stress | 590,656 → 620,541 | 同じ 18 行 |

- 18 行のうち 10 行（`cov_fn299_1201`・`cov_ss340_1201`）は誤りで、直した（gates/re-1-3.txt で 0）。残る 8 行（`cov_sub52_1129`）は中身が CRuby と同じになった行で、前からある手前の違いで行番号がずれている。
- `GARUBY_NO_OPT=1` と、GC stress + しきい値 1 では、このほかに時間切れの 6 本がある。`cov_branch14_1128`（負荷。前から）と、単独で流すと前後の命令数がほぼ同じ 5 本（docs/bug-ledger.md には載せない）。
- 新しく時間切れになる `uniprop_*_1125p2` の 8 本は、全文字 × 約 200 式の重いテスト（CRuby は 100 秒で終わらない）。前はすぐエラーで終わっていた。known-hangs の一覧に入れた。
- ruby/spec（language・core）は、master 171db18 の時の基準より良い file が 59、悪い file は `core/mutex/sleep_spec.rb` だけ（前からの todo）。基準を上げた。regexp・matchdata・string・stringscanner の 262 file では、失敗した例が 792 → 515、全部通る file が 117 → 165。

## 2026-12-24（rails-1c: autoload・include の hook・ruby2_keywords の前後、正解は CRuby master 97ba7325bc）

関門の `mt-plain` / `mt-jit30`（gates/rails-1c-1.txt、3,514 file、前 = master 171db18、後 = ecb85e2）: PASS は `--jit` 無しで 593,648 → 598,843、`--jit`（しきい値 30）で 592,930 → 598,843。
約 6,000 行が FAIL から PASS に変わった。PASS から FAIL の行は、直した 4 種（docs/bug-ledger.md）、行のずれ 2 本、負荷の時間切れ 2 本と、`ruby2kw_set_guard_1021` の後ろ 4 行（`Kernel#system` が無いので途中で止まる。rails-1d が足す）。
ruby/spec（language・core）は、基準より良い file が 76、悪い file は `core/mutex/sleep_spec.rb` だけ（前からの todo）。基準を上げた。

## 2026-12-24（String ごとの encoding の前後、正解は CRuby master 97ba7325bc）

前 = refinement まで（ref1 の 8be45a9）、後 = その上に encoding を入れた 0d20c17。同じ回に同じ rubyharness を流した（`~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/enc-1-gate7.txt`、`JOBS=2`）。単位は出力行。

| | PASS | FAIL | CRASH | TIMEO |
|---|---:|---:|---:|---:|
| 前（`--jit` 無し） | 471,347 | 474,607 | 0 | 0 |
| 後（`--jit` 無し） | 593,247 | 352,347 | 0 | 1（`kfail49_1210`。負荷による。命令数は前 489 億・後 496 億） |
| 前（`--jit`、しきい値 30） | 471,346 | 474,608 | 0 | 0 |
| 後（`--jit`、しきい値 30） | 593,556 | 352,400 | 0 | 0 |

- 122,148 行が FAIL から PASS に、4 本の 1 行ずつが PASS から FAIL に変わった。`cov_fn131_1130`（同梱の prism の版）と `proc_class_label_1018`（Proc の subclass が無い）は todo。`cov_sym130_1130`・`cov_sym282_1130` は、前は 13 行目で止まっていて、最後の行の番号がずれただけ。
- ruby/spec（language・core、2,239 file）は、基準より良い file が 172、悪い file が 1（`core/mutex/sleep_spec.rb`。割り込みで `sleep(nil)` が本当に待つようになったため。todo「Mutex#sleep」）。基準を上げた。

## 2026-12-24（garuby 611f351 = ref1 の merge 826f879 と同じコード、正解は CRuby master 97ba7325bc）

関門の `mt-plain`（gates/ref-1-1.txt、`--jit` 無し、3,485 file）: PASS 471,255・FAIL 472,472・CRASH 0・TIMEO 0（同じ回の直前の版は PASS 466,415）。refinement で増えたのは約 4,800 行。refine を名前に持つ 33 本は 0 → 28 本が全部一致し、残る 5 本は refinement ではない所で違う（`Proc` のサブクラスの `new`、`Module#append_features`、`inspect` が String でないとき、TracePoint、method の外の `super` の例外の class）。

## 2026-12-23（garuby 4763265 = interp3 の merge の直前、正解は CRuby master 8c579c076a）

関門として流した `make test` の集計（`~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/interp3/make-test-new.txt`、`JOBS=2`、`--jit` 無し）。単位は出力行。

| category | PASS | FAIL | CRASH | WCRASH | TIMEO | REFTO | REFBAD |
|---|---:|---:|---:|---:|---:|---:|---:|
| cov | 1468 | 2460 | 0 | 0 | 0 | 0 | 0 |
| hand | 438559 | 483464 | 0 | 0 | 3 | 1 | 1 |
| syntax | 45 | 0 | 0 | 0 | 0 | 0 | 0 |

- TIMEO の 3 本: `bf25_invalid_retry_1218.rb` と `w88fix_time_class_dup_1223.rb` は前から。`cov_branch14_1128.rb` は単独なら約 9 秒で終わり、負荷による
- REFTO / REFBAD は CRuby の側の時間切れと、比べられない出力
- 数は、同じ binary でも数行から十数行動く。rubyharness の中身も毎日増えるので、日をまたいだ差は比べられない。変更の前後は、同じ回に 2 つの binary を流して比べる
- 止まった理由の集計（`ruby tools/why.rb`）は、この日は取っていない。下の表は 2026-11-27 のもので、そこにある構文・Float・Bignum・Rational の多くは、いまは動く

## 2026-11-27（garuby 0073844、rubyharness b2ed08d、正解は CRuby master）

- 照合先: `~/ruby/install/master/bin/ruby` = `ruby 4.1.0dev (2026-11-25T20:48:00Z HEAD 4282b7110c) +PRISM`（Makefile の `RUBY` の既定）
- 方法は 2026-11-26 と同じ（`cargo build --release`、`make test`、`JOBS=2`、`ruby tools/why.rb`）。`make test STRESS=1` は回していない
- 飛ばしたファイル（`tools/known-hangs.list`、6 件）: `array_1124c.rb` `array_join_recursive.rb` `puts_recursive_array.rb`（再帰する Array）、`range_huge_walk2_1125.rb` `range_minmax.rb` `range_minmax_endless.rb`（巨大な Range）
- コーパスが前回と違う（rubyharness の commit が 4c81dce から b2ed08d に進み、why.rb の対象は 2247 → 2259 ファイル）。前後の数は「同じ入力の比較」ではない
- 1 回目の `make test` は、他の作業が `t/hand` に一時ファイル（`toplevel_def_object_1103_w.tmp.rb`）を作って消したため、harness が ENOENT で中断した。集計は 2 回目のもの

`run_specs.rb` の集計（単位は出力行）:

| category | PASS | FAIL | WCRASH | TIMEO | REFTO |
|---|---:|---:|---:|---:|---:|
| cov | 0 | 3772 | 0 | 0 | 0 |
| hand | 1827 | 77100 | 6 | 0 | 1 |
| syntax | 35 | 10 | 0 | 0 | 0 |

（前回: cov 0/5296、hand 683/76769（WCRASH 5、TIMEO 5、REFTO 10）、syntax 8/37。TIMEO が 0 なのは skip リストのため。）

`tools/why.rb`（t/hand と t/syntax の 2259 ファイル）。前回の上位を、今回の数と並べる。
「0」は今回の why.rb の出力（上位 60 件と、`not supported yet` の全件）に、その理由が出ていないこと。

| 前回のファイル数 | 前回の理由 | 今回 |
|---:|---|---:|
| 306 | ConstantPathNode（`A::B`） | 0 |
| 266 | RegularExpressionNode | 394（InterpolatedRegularExpressionNode は別に 5） |
| 249 | FloatNode | 335（RationalNode 12、ImaginaryNode 4、Fixnum に収まらない整数 4 は別） |
| 149 | `def obj.x` | 0 |
| 76 | 最後まで走った | 143 |
| 59 | SingletonClassNode | 0 |
| 37 | `&.` | 0 |
| 36 | ブロックの kw・`&b` | 0 |
| 35 | DefinedNode | 0 |
| 31 | SourceFileNode | 0 |
| 27 | AliasMethodNode | 0 |
| 21 | SplatNode | 0 |
| 20 | MultiTargetNode | 0 |
| 19 | トップレベルの `def self.x` | 0 |
| 19 | クラス変数 | 0 |
| 17 | `*rest` の後の必須引数 | 0 |

`not supported yet` で止まるファイルは全部で 786（Regexp 399、Float 系 355 を含む）。残りの構文は
RedoNode 5、XStringNode 5、ForNode 4、FlipFlopNode 3、SourceEncodingNode 2、PostExecutionNode 2、
ConstantTargetNode 2、AliasGlobalVariableNode 2、ほか 1 件ずつ。

ファイルは最初のエラーで止まるので、コンパイラの壁が取れたぶん、その先にあった
実行時のエラー（未定義のメソッド・定数）が上に出てきた。止まった理由を分けると
（分け方は私の推定。個々のメッセージの文字列で機械的に振った）:

| 分類 | ファイル数 | 中身 |
|---|---:|---|
| 範囲外の builtin（`undefined method` / `uninitialized constant`） | 1158 | `require` 208、`new` 60、`Struct` 37、`File` 32、`method` 28、`message` 27、`define_method` 24、`refine` 23、`extend` 22、`IO` 20、`dup` 18 ほか |
| Regexp | 399 | RegularExpressionNode 394、InterpolatedRegularExpressionNode 5 |
| Float・Rational・Imaginary・Bignum | 376 | FloatNode 335 ほか |
| その他（上のどれでもないエラー） | 117 | 引数の数の違い、`<internal:prelude>` 以外の例外など。中身は分けていない |
| 最後まで走った（出力の一致は別） | 143 | |
| 言語の中核（残りの構文ノード） | 32 | Redo、XString、For、FlipFlop ほか |
| prelude の中（ブロックなしの Enumerable など） | 23 | `each_slice` / `each_with_index` / `select` / `each_cons` をブロックなしで呼ぶ、など |
| 時間切れ・スタックオーバーフロー | 11 | `exit 124` 6、stack overflow 5 |

読み取れること（推定）:
- 言語の中核の構文は、上位から消えた（残りは 32 ファイル）。
- 止まった理由の最大は「範囲外の builtin」。このうち `new`・`method`・`define_method`・`extend`・`refine`・`message` は
  Class / Module / Kernel / Exception の基本のメソッドに見えるので、増やさない方針（todo「Ruby の機能」）の
  対象外かもしれない。`require`・`Struct`・`File`・`IO` は範囲外のはず。どちらかは lead の判断。
- Regexp と Float は、今回も runtime 待ち（件数はむしろ増えた。以前は別の理由で先に止まっていたファイルが、ここまで来た）。

取れなかった値: 「`def obj.x` などの旧メッセージが今回 0 であること」は、why.rb の出力に出ていないことからの判断で、
旧メッセージの文字列そのものでの grep はしていない（個別ファイルの確認もしていない）。

## 2026-11-26（garuby 7a52c63、rubyharness 4c81dce、正解は CRuby 4.0.10）

`run_specs.rb` の集計（単位は出力行）:

| category | PASS | FAIL | WCRASH | TIMEO | REFTO |
|---|---:|---:|---:|---:|---:|
| cov | 0 | 5296 | 0 | 0 | 0 |
| hand | 683 | 76769 | 5 | 5 | 10 |
| syntax | 8 | 37 | 0 | 0 | 0 |

`tools/why.rb`（t/hand と t/syntax の 2247 ファイル）の上位:

| ファイル数 | 最初に止まった理由 | 直す側 |
|---:|---|---|
| 306 | ConstantPathNode（`A::B`） | コンパイラ・VM |
| 266 | RegularExpressionNode | runtime（Regexp） |
| 249 | FloatNode | 値の表現（flonum）と runtime |
| 149 | `def obj.x`（self 以外の受け手） | コンパイラ・VM |
| 76 | 最後まで走った（出力の一致は別） | |
| 59 | SingletonClassNode（`class << x`） | コンパイラ・VM |
| 37 | `&.` | コンパイラ |
| 36 | ブロックのキーワード引数・`&b` 引数 | コンパイラ |
| 35 | DefinedNode（`defined?`） | コンパイラ |
| 31 | SourceFileNode（`__FILE__`） | コンパイラ |
| 27 | AliasMethodNode | コンパイラ・VM |
| 21 | SplatNode（配列リテラル・多重代入の中） | コンパイラ |
| 20 | MultiTargetNode（ネストした多重代入） | コンパイラ |
| 19 | トップレベルの `def self.x` | コンパイラ |
| 19 | クラス変数 | コンパイラ・VM |
| 17 | `*rest` の後の必須引数 | コンパイラ・VM |

上位はほとんど言語の中核（コンパイラと VM）で、ASTrust の runtime を待たずに進められる。
Regexp は runtime の側なので後回しにする。
