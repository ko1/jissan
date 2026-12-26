# garuby の試験

garuby を「何で、どう試しているか」「変えたら何を流すか」「どこが守られていないか」の一覧。

ひとことで言うと、garuby の試験はほとんどが **「同じ Ruby のプログラムを CRuby と garuby に流して、出力が同じか」** を見る。
garuby は同じプログラムを何通りもの動かし方（JIT 有り無し、GC を極端に増やす、機械語から途中で抜けさせる、など）で走らせられるので、
プログラムを増やす代わりに動かし方を増やして、めったに通らない道を通している。

- 期待値はいつも CRuby master の出力で、手で書いた期待値は使わない（例外: 機械語の部品と heap の単体テスト）。
- 数には日付か commit を添えた。確かめていないものは「未確認」と書いた。
- 手本: koruby の `~/ruby/astro/sample/koruby/docs/tests.md`。

目次:
[言葉](#言葉) /
[早見表](#早見表) /
[比べる相手の CRuby と、テストの置き場](#比べる相手の-cruby-とテストの置き場) /
[CRuby 自身のテスト](#cruby-自身のテスト) /
[何を変えたら何を流すか](#何を変えたら何を流すか) /
[試験の種類](#試験の種類) /
[全体の関門](#全体の関門toolsgatesh) /
[誤りの台帳から分かること](#誤りの台帳から分かること) /
[検出力の記録](#検出力の記録) /
[守られていない所](#守られていない所) /
[環境変数と、組み合わせの落とし穴](#環境変数と組み合わせの落とし穴) /
[koruby・saruby の試験との対応](#korubysaruby-の試験との対応)

## 言葉

| 言葉 | 意味 |
|---|---|
| 照合先（oracle） | 正解とみなす相手。ここでは CRuby master |
| JIT・閾値 | よく使うメソッドやループを実行中に機械語にすること。何回目で機械語にするかが閾値で、普段は 30。1 にすると最初から機械語で走る |
| side exit | 機械語が「想定と違う値が来た」と気づいて、インタプリタに戻ること。戻るときにローカル変数などを正しく書き戻す必要がある |
| exit stress | 想定どおりでも N 回に 1 回わざと side exit させる試し方。書き戻しの誤りが出やすくなる |
| GC stress | メモリを割り当てるたびに GC する試し方。garuby の GC は object を動かすので、古い場所を覚えたままのコードが見つかる |
| 検査 build | 古い場所を読んだら必ず止まるように作った garuby（`--features garuby/gc_check`）。遅い |
| fuzzer | プログラムを乱数で自動生成して流し続ける道具。garuby では `tools/jitfuzz` |
| seed | fuzzer の乱数の種。同じ seed なら同じプログラムになる |
| mutation | garuby のコードをわざと 1 か所壊して、試験が気づくかを見ること。試験の試験 |
| review | 書いた人とは別の agent が、コードを読むか、壊そうとするプログラムを書いて確かめること |
| 関門（gate） | merge の前に通す試験の組 |

## 早見表

所要は開発機（16 スレッド、ほかの作業と共有）、並列 2 で測ったもの。`load` はその時の負荷。

| 試験 | 何を守るか | 由来 | 流し方 | 所要 | いつ流すか |
|---|---|---|---|---|---|
| `cargo test` | 下の「cargo test」の全部（単体、tests/rb を 10 通りの動かし方で） | 自作 | `cargo test --release` | 11 分半（load 18〜30）。うち 10 分は tests/rb | commit ごと |
| `make test`（素） | 言語と組み込みの出力が CRuby と同じ | rubyharness（koruby・saruby と共有） | `make test`、絞るなら `CAT=array` | 6〜15 分（2026-11-27 の記録） | commit ごとは `CAT=`、全体は区切りで 1 回 |
| 同 `JIT=1` | 機械語（閾値 1）で同じ | 同じテスト | `make test JIT=1` | 素と同じくらい（未計測） | JIT を触ったら |
| 同 閾値 30 + `GARUBY_JIT_CHECK=1` | 普段の設定の機械語。型の記録・ループの途中からの機械語・exit の書き戻し | 同じテスト | `make test INTERP="env GARUBY_JIT=1 GARUBY_JIT_CHECK=1 target/release/garuby"` | 同上 | JIT を触ったら |
| 同 `STRESS=1` | GC で動いた後の古い参照 | 同じテスト | `make test STRESS=1` | 17〜26 分（2026-11-27 の記録） | GC・heap・組み込みを触ったら |
| 同 `JIT=1 STRESS=1` | 機械語が持つ参照 | 同じテスト | `make test JIT=1 STRESS=1` | 未計測 | JIT の割り当て・呼び出しを触ったら |
| 同 exit stress | side exit の書き戻し | 同じテスト | 関門の段 `mt-exit` | 未計測 | exit・inline 化を触ったら |
| 同 old と new の行ごとの比較 | 1 行でも PASS から FAIL になったか、新しく途中で落ちるファイルが無いか | `tools/mt_cmp.rb` | make test の段（`--old` があるとき）が自動で | 段に含む（CRuby を数十本流し直す程度） | 毎回 |
| `GARUBY_EAGER_COMPILE=1` | method の本体を、初めて呼ばれるときでなく読んだ時に作っても同じ（lazy-compile.md） | tests/rb・fuzzer | 関門の段 `rbcheck`、jitfuzz の mode `eager`・`jit1-eager` | 段に含む | compiler・呼び出しを触ったら |
| 同 `GARUBY_NO_OPT=1` | `opt_*` 命令が無くても同じ | 同じテスト | 関門の段 `mt-noopt`・`mt-jitnoopt` | 未計測 | 命令・compiler を触ったら |
| jitfuzz | CRuby・インタプリタ・JIT の 7 通り・GC stress が同じ結果 | 自作の生成器 | `ruby tools/jitfuzz/run.rb --garuby BIN --out DIR 1 1000` | 1,000 本で 9 分（load 12〜20、2 並列） | JIT・呼び出し・数値を触ったら。merge の**前** |
| refuzz | 乱数の正規表現と文字列で、位置・捕捉・String の method・エラーの文面が CRuby と同じ | 自作の生成器 | `ruby tools/refuzz/run.rb --garuby BIN --out DIR 1 10000`（`GARUBY_RE_MEMO=1` でもう 1 度）、関門の段 `refuzz` | 段の時間は gates の記録 | `regexp/` を触ったら |
| C 拡張（`cext/test/`） | C の API が CRuby と同じに動く、C だけが持つ VALUE が GC で生き残る、json と racc がそのまま動く | 自作 + koruby の `api_test.c` | `crates/garuby/cext/test/run.sh BIN OUT`、関門の段 `cext` | 1 分（load 10〜25）。検査 build も流すと 15 分 | `cext/`・`heap/`・Fiber・呼び出しを触ったら |
| 検査 build | 古い参照を読んだら必ず止まる | tests/rb の `gc_root_*`・`jit_*` | 関門の段 `gcbuild`・`gcmodes` | 13 分（load 10） | GC・heap・割り当てを触ったら |
| `gc_audit.rb --check` | 古い参照を持ちうる場所が増えていない（静的） | 自作 | `ruby tools/gc_audit.rb --check` | 37 秒（load 19） | 毎回 |
| Miri | heap の `unsafe` が Rust の決まりを破っていない | heap の単体テスト | `cargo +nightly miri test -p garuby --lib heap::` | 約 17 分（1,033 秒、a4c0fe3、2026-12-23） | `heap/` の `unsafe` を触ったら |
| Optcarrot の checksum | 大きい実プログラムが正しく動く | mame/optcarrot（書き換えなし） | 関門の段 `checksum` | 14 秒（load 22） | 毎回 |
| ruby/spec・btest | CRuby 自身のテスト。ファイルごとの基準（`tools/upstream/baseline/`）より悪くなったら落とす | CRuby の木から | 関門の段 `spec`・`btest`・`spec-jit`（閾値 30） | spec 3 分・btest 40 秒・spec-jit 3 分（load 10〜17、並列 2） | 組み込み・compiler・言語を触ったら（`lang`）。`full` にも入っている |
| tests/rb の `.expected` | 期待値が今の CRuby とまだ同じ | 自作の点検 | 関門の段 `rbexp`（`ruby tools/rb_expected_check.rb`） | 25 秒 | `lang`・`full` |
| docs の点検 | todo の付け忘れ、命令の表の抜け | 自作 | `ruby tools/check_todo.rb`・`ruby tools/check_bassan_doc.rb` | 1 秒未満 | 毎回 |
| threadfuzz | Thread をどこで切り替えても成り立つこと（更新・起こされること・`ensure` を失わない、全部終わる）が CRuby と同じ | 自作の生成器 | `ruby tools/threadfuzz/run.rb --garuby BIN --out DIR 1 100`（10 mode。検査 build なら `--modes calls,jit-calls`） | 未計測 | `thread.rs`・`blop.rs`・`fiber.rs`・`interrupt.rs`・`io.rs` の待つ所を触ったら |
| CRuby の `test/ruby/test_thread*.rb` ほか | 同じ | CRuby の木から | `BIN tools/upstream/mini_unit.rb TEST.rb [/名前/]`（test/unit の小さい代わり） | 未計測 | 同上 |
| 命令数 | 遅くなっていない（試験ではないが、出力も確かめる） | 自作のベンチ 12 本 + Optcarrot | `tools/bench_counts.sh --dir DIR OLD NEW` | 約 4 分（2 つの binary、load 22） | 性能・呼び出しを触ったら |

## 比べる相手の CRuby と、テストの置き場

| もの | 置き場 | 版の決まり方 |
|---|---|---|
| 比べる相手の CRuby | `~/ruby/install/master/bin/ruby` | `master.<revision>` への symlink。毎朝の nightly が更新する。2026-12-24 は `8c579c076a`（4.1.0dev） |
| tests/rb のプログラム | `crates/garuby/tests/rb/*.rb`（428 本、81e8bdc） | garuby の commit |
| tests/rb の期待値 | 隣の `.expected`（**保存してある**） | 作った日の CRuby の出力。どの版かは書いていない。**`rbexp` の段が、今の CRuby で流し直して比べる**（2026-12-24 は 97ba7325bc で全部同じ） |
| make test のテスト | `~/ruby/rubyharness/t/`（別の repo。koruby・saruby と共有） | その時の作業の木。garuby と別に、毎日増える |
| make test の期待値 | 置いていない | 流すたびに、上の CRuby で同じファイルを流して作る |
| jitfuzz の生成器 | `tools/jitfuzz/gen.rb`・`focus.rb` | garuby の commit。生成器が変わると、同じ seed でも別のプログラムになる |
| ruby/spec・mspec・btest | garuby にも rubyharness にも写しは無い | `tools/upstream/run.rb` が、照合先と同じ revision を `~/ruby/src/master` から `git archive` で取り出す |
| Optcarrot | `~/ruby/var/ruby-bench/benchmarks/optcarrot` | その木の今の中身。期待する checksum は 59662 |
| ベンチ | `~/ruby/src/trials/2026-11-30-garuby-sp4-perf/bench`・`2026-12-22-garuby-jit-benches/bench` | trials（変えない） |

### 今ある食い違い（2026-12-24）

- **tests/rb の期待値は、作った日の CRuby のもの。** CRuby master が変わっても気づかない。2026-12-24 に 446 本を流し直すと 3 本が違った（下）。今は `rbexp` の段が毎回流し直す。
  - `fiber_builtin`: `Array#sort` が比較を呼ぶ順と回数が CRuby で変わった（3 要素で 3 回 → 2 回の例）。順・回数は決まりではないので、試験を「全部が比較で、1 回以上、結果はこれ」の形にした。
  - `stdio_lazy`: `$stdout = $stderr` の後の `p` は STDERR に出るのが CRuby の挙動。garuby は STDOUT に出す（garuby だけの誤り。koruby・saruby は CRuby と同じ）。試験は `STDOUT.puts` に替え、再現は rubyharness の `garuby_stdout_is_stderr_1224`。
  - `stringio`: `StringIO#gets("")`（段落モード）が `"p1\n\n\n"` で、CRuby は `"p1\n\n"`（garuby と saruby の誤り）。試験から外し、再現は rubyharness の `garuby_stringio_paragraph_1224`。
- **make test は rubyharness の作業の木を直接読む。** 別の session が足している途中のファイルも流れ、1 回の途中でも中身が変わる（2026-12-22〜24 に、古い版と新しい版の比較が 3 回これで狂った）。関門の script は、最初に clone して固定する。
- **`cargo test` は `saruby-heavy` に包まない。** 中で `"$@" &` と起動するので、子の SIGINT・SIGQUIT が「無視」になり（`/proc/self/status` の SigIgn が 6）、INT を送る `signals_at_the_start`・`uncaught_exceptions`（`int_kill.rb`）が落ちる。同じ条件なら変更前の garuby と CRuby でも `int_kill.rb` は終わらない（2026-12-25）。関門の `cargo` の段は包んでいない。
- `t/hand/cov_fn88_1129.rb` は JIT 1 で 12.4〜12.7 秒かかり、make test の 15 秒の上限に近い（2026-12-25、c682bec と fc96774 で同じ）。負荷が高いと時間切れになり、588 行が PASS から FAIL に見える。`cstack_overflow_1206.rb` も同じ。
- 照合先は毎朝変わる。日をまたいだ PASS の数は比べられない。変更の前後は、同じ日に 2 つの binary を並べて流す。

## CRuby 自身のテスト

CRuby の開発で使われているテストを、garuby に流しているか。

| テスト | 何か | 定期に流しているか | 流した結果 |
|---|---|---|---|
| ruby/spec（`spec/ruby`） | Ruby の仕様をメソッドごとに書いたもの。3,859 ファイル（core 2,159、library 1,526、language 80 ほか、8c579c076a） | **language と core は関門の段 `spec`**（library ほかは流していない） | 下 |
| btest（`bootstraptest`） | CRuby をビルドした直後に「まず動くか」を見る、小さいプログラムと期待値の組。test_*.rb 35 本・2,281 件 | **関門の段 `btest`** | 下 |
| test-all（`test/`） | CRuby の一番大きいテスト（test-unit で書かれている） | **いない** | 一度も流していない。garuby には `test/unit` が無く（`cannot load such file -- test/unit`、2026-12-24 に確かめた）、今は 1 本も動かない |
| rubyharness の `t/cov/cruby`（38 本） | 名前は似ているが CRuby のものではない。koruby の作業が CRuby の `test/ruby` の形で生成したもの | `make test` に入っている | make test の数に含む |

rubyharness に ruby/spec の写しは入っていない（README にある、式を抜き出した `t/spec` も今の木には無い）。

### 2026-12-24 に初めて流した結果

garuby 81e8bdc（`--jit` 無し）、テストは CRuby 8c579c076a のもの。書き換えずに `tools/upstream/run.rb` で流し、CRuby 自身にも同じ道具で流して対照にした。

**ruby/spec の language と core**（2,239 ファイル。library・command_line・optional・security は流していない）:

| | garuby | CRuby（対照） |
|---|---:|---:|
| 全部通ったファイル（例の数も CRuby と同じ） | 717 | 2,229 |
| 数が取れなかったファイル | 2 | 0 |
| 走った例 | 22,144 | 26,973 |
| 失敗 + エラー | 10,957 | 35 |

- エラー（途中の例外）が 9,487、値の違い（mspec の FAILED）が 1,462。エラーの多くは機能が無いもの: String ごとの encoding、`File.open`・`popen`、ARGF、TracePoint、`IO::Buffer`、Marshal など。
- 通ったファイルの割合が高いもの: Float 41/50、Rational 24/32、Numeric 33/46、Integer 47/70、Struct 20/30。低いもの: String 19/153、Kernel 11/118、Module 10/86、IO 1/109。language は 27/80。
- 1 つ無いだけでファイルごと読めないものが 213 本ある（`fork`・`autoload`・`refine`・トップレベルの `public` など）。足せば大きく増える見込み（未確認）。
- CRuby 側の 35 は、道具（mspec の実行の仕方を簡単にした）と環境による分。
- 流して分かった誤り: `deprecate_constant` の後で `Math` が消える（core/math が 0/29 だった原因）。

**btest**（35 本・2,281 件）: garuby の失敗 649、CRuby の失敗 2。

| 失敗の多いもの | 件数 | 理由 |
|---|---:|---|
| ractor・ractor_nt_switch | 272 | Ractor が無い |
| insns | 198 / 391 | 195 は `set_trace_func` が無い（同じ試験を 2 通りで流す仕組みの片方） |
| yjit | 70 / 422 | TracePoint・Ractor・トップレベルの `public` が無いなど |
| thread | 37 / 57 | Thread が無い |
| flow | 9 / 65 | **ループの中の class 本体からの `break`**（新しく見つけた違い） |
| 残り | 63 | syntax 12、autoload 7、yjit_rust_port 7、eval 6 ほか |

- `--jit`（閾値 1）では 652。増えた 3 件は、1 件の上限を 10 秒から 60 秒にすると `--jit` 無しと同じになった（時間切れだった。大きい関数を機械語にするのに時間がかかる）。道具の上限は 60 秒にした。
- 30 分ほどで両方流せる（ruby/spec は garuby が約 6 分、btest は約 2 分、load 20）。

### 関門の段（2026-12-24）

`tools/gate.sh` の `spec`・`btest`・`spec-jit`（`full` と `lang`）。ファイルごとの基準は `tools/upstream/baseline/{spec,btest}.tsv`。

- **基準の取り方**: 先頭の行に、取った CRuby の revision（97ba7325bcedeb0cf79703a3cc3b34d60e2725f5）と garuby の commit（7083a45）がある。3 回流して、回ごとに違うファイルは範囲（pass_min〜pass_max）で持つ（`core/random/bytes_spec.rb`・`urandom_spec.rb` の 2 本だけ。乱数）。`ruby tools/upstream/baseline.rb make OUT RUN1.tsv RUN2.tsv ..` で作る。
- **「通った例」**: 例の数 − 失敗 − エラー（0 未満は 0）。基準より少ないファイル、数が取れなかったファイル、無くなったファイルがあれば FAIL。多いファイルは一覧に出て、**基準を上げる命令**（`ruby tools/upstream/baseline.rb raise BASE RUN.tsv`）が出る。FAIL にはしない。
- **revision**: 段は、基準の revision の木を `git archive` で取り出して流す（`run.rb --rev`）。照合先の CRuby が毎朝変わっても、テストの中身は動かない。出力に「基準の revision / 今の照合先」を両方書く。`baseline.rb` は、基準と流した結果の revision が違えば比べずに終了コード 2 で止まる。基準を作り直すのは、revision を上げるとき（`~/ruby/src/master` に無い revision は取れない）。
- **時間切れ**: 悪くなったファイルだけを、並列 1 でもう 1 回流して判定する（負荷で 60 秒の上限をまたぐものを救う）。
- **`--jit`**: 閾値 30 と 1 のどちらも、基準（`--jit` 無し）との差は **0 ファイル**（spec 2,239・btest 35、2026-12-24）。前に見た閾値 1 の 3 件の差は時間切れで、60 秒の上限になってからは出ていない。
- 結果（97ba7325bc、garuby 7083a45、`--jit` 無し）: spec は 2,239 ファイルのうち 736 が全部通り（CRuby は 2,226）、22,150 例・失敗とエラー 10,888。btest は 35 本中 10 本、2,281 件・失敗 649。
- 2026-12-24 の sem-3 の後（同じ revision、garuby 39c3a9a、`--jit` 無し）: spec は 821 ファイルが全部通り、22,917 例・失敗とエラー 10,708。btest は 13 本、失敗 621。基準はこの束で上げた。
- 所要: spec 2〜3 分（2 並列、load 10〜17）、btest 30〜40 秒（閾値 1 では spec 5 分・btest 100 秒）。
- 確かめたこと（2026-12-24）: 本物の garuby で 3 段とも ok。1 ファイルだけ失敗を 1 つ増やす偽の garuby と、数を出さない偽の garuby で FAIL（下の「関門」）。

## 何を変えたら何を流すか

`tools/gate.sh` の段で書いた（`lang` = 組み込み・compiler・言語を触ったとき: `quick` + make test の素と `opt_*` 無し + CRuby 自身のテスト + tests/rb の期待値）。`quick` = todo などの点検・build の警告 0・cargo test・checksum・fuzzer 200 本（`--cat` を付けると、その範囲の make test を素と閾値 30 で）。

| 変えたもの | 流すもの | 足すもの・理由 |
|---|---|---|
| docs だけ | `ruby tools/check_todo.rb`（BASSAN の表を触ったら `check_bassan_doc.rb`） | |
| 組み込みメソッド（Rust） | `quick --cat <class>` | 呼び出しや割り当てをまたぐ値を持つなら `gc` の `gcbuild,gcmodes`。再定義との組は fuzzer が見る |
| 組み込みメソッド（prelude の Ruby） | `quick --cat <class>` | 演算子の再定義（`bit_length`・`pow` が終わらなくなった例） |
| インタプリタの `run`・呼び出しの道 | `full` | `bench_counts.sh`（`--jit` 無しは ±0.3 % 以内）、fib の 1 呼び出しの命令数 |
| GC・heap | `gc` | `heap/` の `unsafe` なら Miri。`--jit` も（機械語が heap の配置を知っている） |
| KASSAN の pass（`jit/opt/`） | `jit` | fuzzer は 1,000 本以上を merge の前に（0 除算の例外が消えた誤りは merge の後に見つかった）。mutation |
| lowering（`jit/lower*`） | `jit` | `begin` の中の形を必ず試す（handler だけが読む値。同じ誤りが 2 回出た） |
| `crates/jissan`（機械語を作る所） | `cargo test -p jissan`、`jit` | 独立の review の記録が無い。長い乱数テスト（`#[ignore]`）は手で |
| exit・OSR・frame の復元 | `jit` | 閾値 1 だけでは足りない。閾値 3・30 と `GARUBY_JIT_CHECK=1` |
| inline 化 | `jit` と `gc` | review 2 本（コードを読む・プログラムから壊す）、mutation |
| 無効化（再定義・特異クラス・alias） | `jit` | 「変えるのが何か」×「いつ変えるか」の組を tests/rb に足す |
| compiler（AST → BASSAN）・命令 | `full` | `GARUBY_NO_OPT=1` の段、`check_bassan_doc.rb`、`--dump` |
| 組み込みメソッド・言語の機能（出力が変わる） | `lang`（`--old BIN` つき） | `spec` で通る例が増えたら基準を上げる（`baseline.rb raise`） |

## 試験の種類

### cargo test

- 由来: 全部自作。`#[test]` は bassan 10・jissan 23・garuby 95（81e8bdc に数えた。うち `#[ignore]` 6）。

| まとまり | 何をするか |
|---|---|
| `crates/bassan`（10） | BASSAN の組み立てと verifier（壊れた命令列を断るか） |
| `crates/jissan/tests/encode.rs` | 作った機械語の byte が、GNU `as` の作るものと同じか。`as` の答えは `as_expected.txt` に保存 |
| `crates/jissan/tests/random.rs`（4 本 + 長い 1 本） | 乱数で作った TOSSAN（機械語の 1 つ手前）を、機械語と、素直に計算する評価器で走らせて比べる。レジスタ割り付けを守る唯一の試験 |
| `crates/jissan/tests/run.rs`（16） | 分岐・呼び出し・side exit・書き換えを 1 つずつ |
| `crates/garuby/src/heap/tests.rs`（34） | heap と GC。Miri でも流す |
| `crates/garuby/src/jit/`（17） | KASSAN の verifier と pass |
| `crates/garuby/tests/run.rs`（34） | 下の tests/rb と、`--jit-dump`・統計を見る JIT の試験、エラーの出方 |

**tests/rb**: 428 本の Ruby プログラムを、下の動かし方で流して `.expected`（31,826 行）と比べる。
由来は、直した不具合の再現と機能ごとの手書き（2026-11-26〜12-23 に足した）。名前の先頭が題（jit 35・lazy 18・array 14・string 11・enum 11・…）。

- 素 / GC stress / 小さい heap（64 KiB ごとに GC） / `opt_*` 無し
- JIT 閾値 1 / + GC stress / + exit stress 3 と 1 / + `opt_*` 無し
- `jit_*` だけ: 閾値 3・30 で素・GC stress・exit stress・`opt_*` 無し、4 KiB ごとに GC する組（毒あり無し）
- `gc_root_*` だけ: 検査 build のときに `GARUBY_GC_STRESS_CALLS`

限界: 標準出力と成功したかだけを見る（標準エラーを見るのは一部の試験だけ）。

### make test（rubyharness）

- 仕組み: `tools/run_specs.rb`（rubyharness の側）が 1 ファイルを 1 プロセスで流し、CRuby の出力をその場で作って、行の位置ごとに比べる。
- garuby が流す分: 3,412 本（rubyharness e2943e2 に commit 済みのもの、2026-12-24 に数えた。作業の木には commit 前のファイルもあり、それも流れる）。

| ディレクトリ | 本数 | 由来 |
|---|---|---|
| `t/hand` の下の 3 行以外 | 約 2,500 | koruby（とその前身）のために書いた手書き。写しではない |
| `t/hand/cov_*` | 402 | koruby・saruby のカバレッジを増やすための手書き |
| `t/hand` の saruby の分 | 約 330 | saruby の session が足したもの（`SARUBY_ADDED.list`） |
| `t/hand/garuby_*_1224` | 70 | **garuby で見つけた誤りの形**（2026-12-24 から。1 種類 1 本） |
| `t/cov`（`gen`・`cruby`・`cases` 各 38、`tools` 2） | 116 | `cases` の表から生成したもの。`cases` と `tools` は試験として意味が無い（下） |
| `t/syntax` | 3 | 手書き |
| `t/cruby_cov` | 333 | CRuby の C のカバレッジ用。印（`.harness-skip`）で流れない |

- 今の数（素、garuby 94b2c8b999 の binary = 9e75f24、2026-12-24 JST）: PASS 440,931 行・FAIL 486,083 行・CRASH 0・TIMEOUT 2。
  **半分以上が FAIL なのは、garuby に無い機能（encoding・Thread・Marshal など）で止まると、そのファイルの残りの行が全部 FAIL になるから。** 数えているのは行で、ファイルでも機能でもない。0 を目標にする数ではなく、変更の前後で減らないことを見る数。
- 判定の列: `PASS` / `FAIL`（行）、`CRASH`（signal で死んだ行）、`WCRASH`（どの行か分からない crash）、`TIMEO`（時間切れ）、`REFTO` / `REFBAD`（CRuby の側が時間切れ・異常終了で、比べられない）。最後の 3 列を CRASH と読み違えた記録がある（2026-12-22）。

- ファイルで数えると（3,412 本、81e8bdc、CRuby 8c579c076a、2026-12-24 に 1 本ずつ流した）: 出力が全部同じなのは **991 本**。garuby が途中で例外で終わるのが 1,557 本。

**この試験が見ていないもの**（2026-12-24 に確かめた）:

- **標準エラーと終了コードを見ない。** 出力が同じなら、途中で落ちていても PASS になる。今そうなっているのは 4 本（例 `t45b_inspect_1219` は、257 byte 出したあと NotImplementedError で終わっている）。標準エラーが違うのは 62 本。
- **garuby の Rust の panic を crash と数えない。** panic の終了コードは 101 で、crash と数えるのは 128 以上だけ。panic するだけの偽の処理系を流すと、最後まで出力した後の panic は「PASS、exit 0」になった。今の garuby で panic したファイルは 0 本。`tools/gate.sh` は panic を別に数える。
  **素の `make test` でも見えるようにした**（2026-12-24、rubyharness 7e160567 の `--rc-diff` を Makefile で付けた）: 終了コードが CRuby と違うファイルが、最後の `RCDIFF-TOTAL <n>` の後に `RCDIFF <file> actual=<n> expected=<m>` で並ぶ。panic は `actual=101`。PASS / FAIL の数と `make` の終了コードは変わらない（一覧が出るだけ）。標準エラーは今も見ない。
- **何も試していないファイルが 57 本。** CRuby も何も出力しないので、いつも一致する。内訳は `t/cov/cases` 38・`t/cov/tools` 2（生成の元で、試験ではない）、fixture 2、`t/hand` 15（多くは、置き場の隣のファイルを読む試験が、写しで流されて CRuby でも落ちるもの。1 本は CRuby の時間切れ）。
- 行の位置で比べるので、1 か所ずれると後ろが全部 FAIL になる。すでに FAIL の行の中の退行は見えない。

### jitfuzz

- 由来: garuby のために書いた生成器（2026-12-23 JST）。詳細は [tools/jitfuzz/README.md](../tools/jitfuzz/README.md)。
- 1 つの seed から 1 つのプログラムを作り、CRuby と、garuby の `interp`・`noopt`・`jit`（閾値 30）・`jit3`・`jit1`・`jit-exit`・`jit1-exit`・`jit1-noopt`・`jit1-gc` で流す。JIT の mode では `GARUBY_JIT_CHECK=1` も付く。
- 割り込みの mode（`int`・`jit-int`・`jit3-int`・`jit1-int`、2026-12-24）: `GARUBY_INT_STRESS` と `tools/jitfuzz/int_handler.rb`（GC する・メソッドの表を変える・演算子を一瞬だけ再定義する handler）。
- プログラムの 7 割は文法から、3 割は狙いを絞った部品（constructor、名前での `send`、ループの後で読む変数など 14 種）から作る。
- 途中でメソッドや演算子を再定義する・特異クラスを作る・凍らせるなど、「機械語にした後で前提が変わる」形を多く含む。
- 作らないもの: object id、時刻、乱数、thread、`ObjectSpace`、文字列の `eval`。

### GC の試験

どれも「object が動いた後に、古い場所を読むコード」を探す。下へ行くほど強く、遅い。詳細は [gc.md](gc.md) の Validation。

| 仕掛け | 見つかるもの | 見えないもの |
|---|---|---|
| `GARUBY_GC_STRESS=1` | 割り当てをまたいで持った参照（読んだ値が違えば出力に出る） | たまたま合ったもの。**割り当ての機械語の速い道**（毎回 GC するので通らない） |
| `GARUBY_GC_THRESHOLD_MIN=4096` + `GARUBY_GC_POISON=1` | 上の速い道。古い場所を毒で上書きするので違いが出やすい | GC が来ない間の誤り |
| `GARUBY_GC_BACKING=fresh-ranges` | 古い場所を読んだ瞬間に止まる（どの build でも使える） | 割り当てが起きなかった道 |
| 検査 build + `GARUBY_GC_STRESS_CALLS=1` | 「呼び出し先がたまたま割り当てなかった」道でも GC する | 置いた地点（`gc_point!`）以外 |
| 検査 build の collector が見る String の印（heap/object.rs の `check_string`、2026-12-24） | header の coderange が中身と違う String（CRuby と同じ出力でも止まる） | GC のときに生きていない String |
| `gc_audit.rb --check` | 参照を持ちうる場所の一覧（644 か所、964ff86）に、知らない行が増えていないか | 型も制御の流れも見ない。行の多くは無害 |
| Miri | `heap/` の `unsafe` が Rust の決まりを破る所 | heap の単体テストだけ。Ruby のプログラムは流していない |

### mutation（試験の試験）

1 行ずつ壊した garuby を作り、tests/rb と fuzzer が気づくかを見る。JIT の束ごとに手で流していて、道具は trials の `gates/*/mut*` に散らばっている（repo には無い。大きい変更のたびに壊す場所の一覧を書くため）。結果は「検出力の記録」。

### review

- JIT・GC・呼び出しの道の大きい変更は、merge の前に、書いた agent とは別の agent が見る。形は 2 つ: コードを読む側と、読まずに Ruby のプログラムで壊す側。
- 指摘は lead か書いた側が再現してから採る。
- codex は、JIT・GC の review を安全判定で断ることがあり（2026-12-23 に 3 本）、今は Claude の agent だけ。

### CRuby のアプリ・ベンチ

- Optcarrot（`-f 180`、checksum 59662）を `--jit` 有り無しで。garuby が動かしている唯一の大きい実プログラム。
- ベンチ 12 本（fib・tak・loop・gcd・nbody・mandelbrot・binary_trees・alloc_small・blocks・yield・inline_getter・inline_arith）は、`tools/bench_counts.sh` が出力も CRuby と比べる。

### 速さ（試験ではない）

- 開発機では命令数だけ（`tools/bench_counts.sh`）。時間は sp4 で、ときどき lead が測る。決まりは `CLAUDE.md`、結果は [README](../README.md) の Speed と [optimizations.md](optimizations.md)。

## 全体の関門（`tools/gate.sh`）

2026-12-24 に、team ごとに書いていた script（trials の `gates.sh`・`post4.sh`・`gate3.sh` ほか）を 1 本にまとめた。

```sh
tools/gate.sh --dir /scratch/x quick                     # commit の前
tools/gate.sh --dir /scratch/x --cat array quick         # + rubyharness の array*
tools/gate.sh --dir /scratch/y --old BIN jit             # merge の前。BIN = 変更前の garuby
tools/gate.sh --dir /scratch/y --old BIN jit             # 途中で止まったら、同じ引数で続きから
tools/gate.sh --list full                                # 段の一覧
```

| 段 | 中身 | quick | jit | gc | full | lang |
|---|---|:-:|:-:|:-:|:-:|:-:|
| `static` | check_todo・check_bassan_doc・gc_audit・check_cext_hooked（C 拡張の表で、Ruby を動かしうる関数が `HOOKED` にあるか）、`unsafe` の行数 | ○ | ○ | ○ | ○ | ○ |
| `build` | release build、警告 0。できた binary を写して固定する | ○ | ○ | ○ | ○ | ○ |
| `cargo` | `cargo test --release` | ○ | ○ | ○ | ○ | ○ |
| `checksum` | Optcarrot を `--jit` 有り無しで | ○ | ○ | ○ | ○ | ○ |
| `rbcheck` | tests/rb 全部を閾値 1・3・30 と `GARUBY_JIT_CHECK=1` で | | ○ | | ○ |  |
| `cext` | C 拡張の試験を 6 通り、2 回の review の再現（`cext/test/review/`、460 件）を 4 通り、C++ の拡張、json + racc と、段 2 の拡張 7 種（`cext/test/stage2/`、99 行）、段 3 の 5 種（`cext/test/stage3/`、端末ありを含む）、socket（`cext/test/stage3b/`、227 行）を 4 通りで。捨てた文書や stream で memory が増えないこと（`stage3/memory.rb`）。検査 build があれば、それでも | ○ | ○ | ○ | ○ | ○ |
| `gcbuild`・`gcmodes` | 検査 build を作り、`gc_root_*`・`jit_*` を 7 通りで（`jit_array_leaf` は検査 build だと 300 秒で終わらないので、そこだけ外す） | | | ○ | ○ |  |
| `mt-plain` | make test（素） | `--cat` | ○ | ○ | ○ | ○ |
| `mt-jit30` | 同（閾値 30 + `GARUBY_JIT_CHECK=1`） | `--cat` | ○ | | ○ |  |
| `mt-jit1`・`mt-exit`・`mt-jitnoopt` | 同（閾値 1、+ exit stress 3、+ `opt_*` 無し） | | ○ | | ○ |  |
| `mt-noopt` | 同（`opt_*` 無し） | | | | ○ | ○ |
| `mt-stress`・`mt-jitstress` | 同（GC stress、+ 閾値 1） | | | ○ | ○ |  |
| `spec`・`btest` | ruby/spec の language・core と btest を、ファイルごとの基準と比べる（上の「関門の段」） | | | | ○ | ○ |
| `spec-jit` | 同じ spec を `--jit`（閾値 30）で、同じ基準と比べる | | | | ○ | |
| `rbexp` | tests/rb の `.expected` を今の CRuby で流し直して比べる | | | | ○ | ○ |
| `fuzz` | jitfuzz（quick は 200 本、ほかは 1,000 本） | ○ | ○ | ○ | ○ | ○ |

- **固定する**: binary・rubyharness・ソースの状態を DIR に控え、違うものを混ぜようとすると断る。
- **黙って通さない**: 各段は「欲しい数が取れたか」まで見る。取れなければ FAIL。最後の行は必ず `GATE-END rc=…` で、途中で死んだときも出る。
- **make test の判定**（`--old` があるとき）: (1) new だけの crash・時間切れ・**Rust の panic**（rubyharness は数えない。下）、(2) **1 行でも PASS から FAIL になった行**（`tools/mt_cmp.rb`。ファイルと行番号が出る）、(3) new だけが**途中で落ちる**ファイル（終了コードが 0 でない・標準エラーに捕まえない例外・panic）。合計の PASS の数は参考に出すだけ。
  - 仕組み: 各 program の標準出力・終了コード・標準エラーの例外の有無を `panic_log.sh` が保存し（標準エラーは標準出力と混ぜない）、old と new の出力が違う program だけ CRuby で流し直して、行ごとに「CRuby と同じ」だった行が違う行になったかを見る。
  - **出力の行がずれる**形（new が行を 1 つ多く・少なく出す）は、以降の行が全部 FAIL になるので全部 REGRESSED になる。出力が実際に変わっているので FAIL でよい。一覧に「shift」と付くので、原因は最初の行。
  - **同じ binary で 2 回流した**（2026-12-24、3,425 本、1 回 11 分）: PASS・FAIL の合計は同じ（451,730 / 489,742）。出力が 1 byte でも違った program は 118 本あったが、PASS と FAIL が入れ替わった行は **0**（`tools/mt-flaky.list` は空）。「PASS が回ごとに数行動く」のは、CRuby 側の出力が回ごとに違う program（時刻・乱数・path）で、old と new を直接比べるこの方法では出ない。出たら `ruby tools/mt_cmp.rb flaky ..` で一覧にして `tools/mt-flaky.list` に書く（理由つき）。
  - 参考: 同じ形の比較（違う行の集合）を koruby は `ab_cmp.rb` で持つ。
- 判定は `--old` があるときの方が強い。無いと、時間切れになる既知のファイルでも FAIL になる。
- 入れていないもの: Miri、mutation、review、命令数、debug build の cargo test（40 分でも終わらなかった、2026-12-24）。
- 確かめたこと: `quick`（`--cat garuby_`）・`jit`・`gc`（`--cat garuby_jit`）を 2026-12-24 に実際に流した。続きから流すと済んだ段を飛ばす。別の引数では断る（終了コード 2）。わざと壊した garuby で FAIL になることを確かめた（2026-12-24）: panic する偽物（PASS の数が同じでも FAIL）、1 つの program の 1 行だけ違う出力（`1 lines PASS -> FAIL`、PASS は 1 行しか減らない）、出力が途中で終わる（23 行）、全部出力したあとで終了コード 1 と例外を出す（NEWSTOP）、spec の 1 ファイルの失敗を 1 つ増やす・数を出さない（`WORSE`）、基準の revision が存在しない（FAIL）、基準と結果の revision が違う（`baseline.rb` が終了コード 2）。**`full` は、まだ通して流していない**（ほかの作業と重なるため。段は 1 つずつ流した）。`--cat` なしの make test は、同じ binary の old・new で 1 回流した（上）。
- 所要（load 11〜23）: `static` 37 秒、`build` 2 分、`cargo` 11 分半、`checksum` 10 秒、`rbcheck` 1 分（1,326 回、load 10）、`gcbuild` 1 分半、`gcmodes` 12 分（331 回、load 10）、`fuzz` 1,000 本 9 分

`tools/known-hangs.list`（素）と `known-hangs-stress.list` は、時間切れまで待つだけのファイルの一覧で、make test と関門が飛ばす。2026-12-24 に 1 本ずつ流して、今の要否を確かめた。

| ファイル | 今（964ff86） | どうしたか |
|---|---|---|
| 素の一覧 | `timeslice_busy_main_1123t` は、すぐにエラーで終わるようになった（agent sem-1 が消した） | **一覧は空**。前から時間切れだった `bf25_invalid_retry_1218`・`w88fix_time_class_dup_1223` も 0.1 秒で終わる |
| STRESS: `fiber_suspended_weak_1120` | 71〜89 秒で終わる（上限 120 秒） | 消した |
| STRESS: `fiber_pool_reuse_1122`・`cstack_overflow_1206` | 100〜131 秒・100 秒 | 上限をまたぐので残した |
| STRESS: `deep_nested_eq_stack_1124`・`gc_remset_overflow_1030`・`pgo_stackline_1210`・`cov_coerce300_1201` | 240 秒でも終わらない | 残した（遅いだけと記録にある） |

## 誤りの台帳から分かること

1 件ずつの表は [bug-ledger.md](bug-ledger.md)（2026-12-22〜24 の分）。JIT 12 件・GC 6 行（約 30 か所）・言語 11 行。

| 見つけたもの | JIT（12 件） | 得意だったもの |
|---|---:|---|
| fuzzer | 5 | 値の置き場・pass の誤り・再定義。**生成器が作る形なら**強い |
| review | 5 | 生成器にまだ無い形（`begin` の中の `yield`、`attr_*` だけのループ、実行中の `self`） |
| 手（監査・同じ形を探す） | 2 | 直した誤りと同じ形がほかに無いか |
| tests/rb・make test | 0 | 直した誤りが戻らないこと。この 12 件を最初に見つけたことは無い |

- JIT の誤りの種類は 3 つに偏る: 書き戻し・値の置き場（5 件）、無効化の漏れ（3 件）、前提や同一性の見落とし（残り）。
- review が見つけた形は、その後に生成器へ足した。足す前の fuzzer は、その 3 件を 1 万本余りで 1 度も出していない。
- GC の漏れは、**動く heap に替えて、読んだ瞬間に止まる仕掛け（fresh-ranges）を入れてから**まとまって出た。その後は「割り当てない道でも GC する」（STRESS_CALLS）と、コードを読むことの両方で見つかっていて、片方だけでは足りなかった。
- 言語の違いは、CRuby 自身のテストを初めて流した 1 日で、fuzzer・rubyharness・todo の整理のどれも出していなかったものが 4 件出た。
- merge の後に見つかった `--jit` の誤りは 8 件、merge の前に止めたものは 4 件。

## 検出力の記録

わざと壊した garuby と、直す前の garuby に対する数字。

### 直す前の binary に対する fuzzer

| 誤り | 本数 | 見つけた数 | 条件 |
|---|---:|---:|---|
| ループの後で読む literal（1300218） | 100（`after_loop` だけ） | 出力の差 2、**`GARUBY_JIT_CHECK=1` で 46** | 9e75f24。検査は `jit`・`jit3` で 46、`jit1` で 25 |
| `begin` の中の `yield`・`attr_*` だけ・`self` の特異クラス | 600（950001〜） | 54（うち絞った部品 3、残りは文法） | ef740f8 |
| `begin` の中の `send` ほか | 600（同） | 59 | 7bf8629 |
| 同じ `yield` の形 | 300（`yields` だけ） | 18 | ef740f8 |
| 同じ `send` の形 | 300（`dispatch` だけ） | 9 | 7bf8629 |
| 3 つの形 | 各 300（`construct`・`receivers`・`struct`・`dispatch`） | 0 | ef740f8。絞った部品は文法の代わりにならない |

### mutation

| 束 | 壊した数 | 気づいた数 | 気づかなかったもの |
|---|---:|---:|---|
| 最適化の pass（O1、jit-opt.md 7） | 13 | 13 | — |
| Float を箱に入れない（段 1・2、同 8） | 21 | 20 | 1 つの double が 2 つのレジスタにある形（その段では起こせない） |
| heap の読み書き（jit.md 5.14） | 30 | 24 | 6 つ。別の検査が同じことを守る・使われない |
| 割り当て（同 5.15） | 48 | 36 | 12。11 は無害、1 は死んだコード |
| `send` の native call（同 5.16） | 22 | 21 | 1。遅くなるだけ。6 つは初め気づかず、テストを足した |
| `begin`・特異クラスなど（jit-fix3） | 8 | 8 | —（別に 1 つ、壊しても何も変わらない処理が見つかり、消した） |
| OSR（同 5.11） | 8 | 4 | 4。遅くなるだけと見ているが、`jit_fill` の 1 つは詰めていない |
| builtin の直接呼び出し（同 5.12） | 10 | 8 | 2。うち `jit_const` の `COMPACT` の検査は**誤りになり得る**（todo） |

- **足した試験は、最初は狙った所に届いていないことが多い。** inline 化の 1 回目の mutation では、`self`・`sp`・nil 埋めの試験が狙いに届いておらず、`!` の展開は一度も使われていなかった。
- 命令数だけが変わる mutation は、どの試験も気づかない（出力は正しいので）。

### 検出できないと分かっているもの

- `GARUBY_JIT_CHECK=1`: 名前のあるレジスタに入った**値そのもの**の誤りと、OSR の入口が読むレジスタ。入口の検査は、誤検出が 3 seed で出て外した。
- exit stress 1・2: inline 化した中の exit が出ない（いつも最初の guard で抜けるため）。3・7 を使う。
- `GARUBY_GC_STRESS=1`: 割り当ての機械語の速い道。
- 閾値 1: 型の記録を使った機械語と、記録の後の作り直し。

## 守られていない所

重い順。2026-12-24 に、元の 2・3・9（CRuby 自身のテスト、行ごとの比較、tests/rb の期待値）は埋めた。番号はそのまま。「確かめた」は 2026-12-24 に再現したもの。大きさは見積もり（S: 半日まで、M: 1〜3 日、L: それ以上）。

| # | 守られていない所 | 根拠 | 埋める案 | 大きさ |
|---:|---|---|---|---|
| 1 | 標準エラー・終了コード・panic を make test が見ない | **確かめた**（上の「make test」。偽の処理系で PASS になり、本物でも 4 本）。**関門の側は埋めた**: panic、新しく終了コードが 0 でない・捕まえない例外で終わるファイルを old と比べて落とす。素の `make test` でも `--rc-diff` の `RCDIFF` の行に出る（2026-12-24） | 標準エラーの違いを見る。`RCDIFF` が増えたら読む（落とす判定は関門だけ） |
| 4 | exit で書き戻した**値そのもの**の誤りと、OSR の入口 | 記録（jit-fix4）。`GARUBY_JIT_CHECK` は「書いたか」だけを見る | exit のたびに、インタプリタで同じ所まで走らせた値と比べる検査モード | L |
| 5 | 機械語を作る `crates/jissan` のレジスタ割り付けを、別の目で見ていない | 記録。最初の版（2026-12-22）は manager が差分を読んだ。その後の変更（呼び出しをまたいでレジスタに残す、5ce1bc1 ほか）に独立の review の記録は無い。守るのは乱数テスト 4 本と、上の層の試験 | 読む review を 1 回。乱数テストの長い版（`#[ignore]`）を定期に | S |
| 6 | mutation で気づかれず、誤りになり得る検査が残っている | 記録（todo）。`jit_const` の `COMPACT`、`block_yield` の比較、レジスタ 8〜15 の nil 埋めなど | 衝突させるテストを書く | S |
| 7 | GC の漏れの監査が、道具の外を見ていない | 記録（gc.md）。`gc_sites.rb` が「参照なし」とした 905 の呼び出しは読んでいない。検査 build で make test 全体を流した回は、FAIL の行を比べていない | 検査 build の make test を old / new で比べる。Rust の lint（todo、user に問い） | M |
| 8 | 11 本のベンチと Optcarrot 以外の実プログラム | 記録（todo `[P1]`）。gem のテストも流していない | ruby-bench のうち動くものを数え、checksum の段に足す | M |
| 10 | 時間切れが 1 本 15 秒で、負荷で動く | 記録（`cstack_overflow_1206` ほか）と 12-24 の実測。spec・btest は悪くなったファイルを並列 1 で流し直すようにした。make test は未 | 命令数の上限に替えるか、時間切れだけ単独で流し直す段 | S |
| 11 | fuzzer が作らない形 | README に一覧。文字列の `eval`・`ObjectSpace` など（2026-12-24 に refinement は `refine_mix`、Regexp は `regexp_mix` を足した） | rubyharness と ruby/spec に任せるか、部品を足すかを形ごとに決める | M |
| 12 | 長い時間動かす試験 | 記録なし。長くても 1 分ほど。機械語の領域（64 MiB）を使い切る道、shape・symbol が増え続ける道は、流した記録を見つけていない | 再定義しながら数十分回すプログラムを 1 本、小さい `--jit-code-size` でも | M |
| 13 | Miri が Ruby のプログラムを通していない | 記録（gc.md）。heap の単体テストだけ | 小さい tests/rb を数本。FFI（prism）を越えられるかは未確認 | M |
| 14 | debug build の cargo test 全体 | 記録（jit-fix4）。40 分の上限で終わらず、そこまでの失敗は 0 | GC stress の組だけ分けて、夜に | S |
| 15 | Thread・Ractor・encoding | 機能が無い（README の Not there）。signal は入った（2026-12-24、docs/interrupts.md） | Thread を入れるときは、割り込みの stress を切り替えにも使う | L |
| 16 | arm64 | 機械語を作る所が x86-64 だけ | 移植のときに `encode.rs` の形（`as` との byte 比較）を使う | L |

## 環境変数と、組み合わせの落とし穴

| 変数 | 何をするか |
|---|---|
| `GARUBY_JIT=1`（`--jit`） | JIT を使う（既定は使わない） |
| `GARUBY_JIT_THRESHOLD=N` | N 回目で機械語にする（既定 30） |
| `GARUBY_JIT_EXIT_STRESS=N` | guard を N 回に 1 回、わざと外す |
| `GARUBY_JIT_EXIT_LIMIT=N` | 同じ exit を N 回通ったら機械語を作り直す（0: しない） |
| `GARUBY_JIT_CHECK=1` | exit の書き戻しが足りているかを、機械語を作るときに検査する。足りなければ panic。debug build ではいつも |
| `GARUBY_JIT_OPT=0`・`_INLINE=0`・`_HEAP=0` | pass・inline 化・heap の展開を切る（誤りの切り分け用） |
| `GARUBY_JIT_STATS=1`（`=2`） | 何を機械語にし、何回抜けたか。**JIT が本当に動いたかはこれで見る** |
| `GARUBY_NO_OPT=1` | `opt_*` 命令を使わず、全部メソッド呼び出しにする |
| `GARUBY_INT_STRESS=N` | N 回に 1 回、signal（63 番）が来たことにする。`trap(63)` があればそれを呼び、無ければ 1 回おきに GC。効いたかは `GARUBY_JIT_STATS=1` の `interrupts` の行で見る（docs/interrupts.md 7） |
| `GARUBY_THREAD_STRESS=<seed>` | 割り込みの検査の所ごとに、3 回に 1 回、乱数で選んだ走れる Thread に切り替える（docs/threads.md 11）。検査はいつも遅い道を通る。機械語の loop は `GARUBY_INT_STRESS` を併せて指定したときだけ検査に来る |
| `GARUBY_THREAD_WATCH=1` | Thread の番犬: 誰も見ない印・済んだのに眠る Thread・切り替わらない時間切れを見つけたら、様子を全部書いて status 99 で終わる（docs/threads.md 10）。検査 build ではいつも。`tools/threadfuzz` はいつも付ける |
| `GARUBY_GC_STRESS=N` | N 回の割り当てごとに GC |
| `GARUBY_GC_STRESS_CALLS=1` | 呼び出しの入口などでも GC（検査 build だけ。ほかの build は断る） |
| `GARUBY_GC_BACKING=fresh-ranges` | 古い場所を読めなくする |
| `GARUBY_GC_POISON=1`・`GARUBY_GC_THRESHOLD_MIN=BYTES` | 古い場所を毒で上書き・GC の間隔 |
| `GARUBY_GC_STATS=1`・`GARUBY_GC_QUIET=1` | GC の回数を出す・stress の断り書きを出さない |

落とし穴（どれも実際に踏んだもの）:

- **`make test JIT=1` は閾値 1。** 型の記録も、ループの途中から機械語に入る道も通らない。普段の 30 の形は別に流す（1300218 は 30 でだけ出た）。
- **`GARUBY_GC_STRESS=1` は、割り当ての機械語の速い道を通らない。** `GARUBY_GC_THRESHOLD_MIN=4096` の組も流す。
- **exit stress 1・2 では、inline 化した中の exit が出ない。** 3 と 7 を使う。
- **stress が効いているかを先に確かめる。** GC の回数・side exit の数が増えていることを見てから、差 0 と言う。
- **rubyharness は途中で中身が変わる。** clone して固定する。old と new の間に 1 commit 入っただけで数がずれる。
- **binary を固定しないと入れ替わる。** `target/release/garuby` を指したまま長く流し、途中で別の merge の build に替わった（2026-12-23）。
- **mutation でも同じ。** build に失敗して前の binary のまま流した 5 件を捨てた。
- **時間切れは負荷で動く。** `cstack_overflow_1206`・`cov_branch14_1128`・`kfail49_1210` は単独でも 9〜16 秒で、上限の 15 秒をまたぐ。単独で流して、old と new の命令数を比べて決める。
- **PASS の合計は、CRuby 側の出力が回ごとに違う program で動くことがある**（420,820〜420,824 など）。同じ binary を 2 回流しても、行ごとの比較（`tools/mt_cmp.rb`）は 0 行（上の「make test の判定」）。
- **メモリの上限（`systemd-run … MemoryMax=4G`）で make test 全体を包まない。** 照合先の CRuby が 4〜16 GB 使うテストがあり、全体が止まる。
- **address space の上限（`ulimit -v`）は使えない。** Fiber が 1 本 32 MiB を予約する。
- `make 2>&1 | grep warning` は build の失敗を隠す。終了コードを見る。

## koruby・saruby の試験との対応

koruby の詳細は `~/ruby/astro/sample/koruby/docs/tests.md`。saruby は `~/ruby/astrust/sample/saruby/`（まとまった文書は無く、`tools/` と `docs/todo.md` から拾った）。

| 役割 | garuby | koruby | saruby |
|---|---|---|---|
| CRuby との差 | `make test` | 同じ（同じテスト） | 同じ |
| 自分の repo の小さいテスト | tests/rb（`cargo test`） | 無い（全部 rubyharness へ） | `tools/unit` |
| ruby/spec | 関門の段 `spec`（language・core をファイルごとの基準と比べる） | `make rubyspec`、gate に入っている | **全部の関門に入っていて、前回との regression を見ている**（script は `~/ruby/src/trials/2026-12-23-saruby-fullgate-team11/`。saruby の lead から、2026-12-24） |
| btest・test-all | 関門の段 `btest`。test-all は無い | どちらも手で流した記録がある | 記録を見つけていない |
| 別々の動かし方を比べる fuzzer | jitfuzz | `fuzz_soundness.rb`（SEGV と出力の差。最後に流した日は未確認） | 見つけていない |
| 機械語・AOT の正しさ | JIT の各 mode、`GARUBY_JIT_CHECK`、exit stress | AOT の checksum 4 本、PGO の段、`make test-sd-entry` | `aot_fork_test.sh`・`reuse_test.sh`、**`tools/aot_interp_share.sh`（AOT 中にインタプリタで動く割合。20 本、期待 0.00 %、2026-12-23。saruby の lead から、2026-12-24）** |
| GC stress | 毎回の GC、`STRESS_CALLS` | 間隔 64・17・7 と毎回 major | 間隔を振る `gc_stress_gate.sh` |
| 古い参照で必ず止まる | fresh-ranges・検査 build | PURGE | `FEATURES=gc_check` |
| 落ちた GC の地点を絞る | **無い** | 無い | `gc_bisect.rb`（何回目の割り当ての GC で落ちるかを 2 分探索） |
| 静的な検査 | `gc_audit.rb`（文字列で探す） | CodeQL、Lean の証明 | `heap_audit.rb`、CodeQL |
| `unsafe` の検査 | Miri、`docs/unsafe.md` | （C なので無い） | `unsafe_catalog.rb` |
| 実アプリ | Optcarrot | Optcarrot・DOOM・rubykon・ruby-json ほか | Optcarrot を通常実行と AOT で sp4 で測っている（ほかと gem は未確認。saruby の lead から、2026-12-24） |
| gem のテスト | **無い** | 131 gem ほか（2026-09） | 未確認 |
| C 拡張 | 無い（機能が無い） | `make cext-test` | 無い |
| mutation | 束ごとに手で | 記録を見つけていない | 記録を見つけていない |
| 全体の関門 | `tools/gate.sh` | `ab_go.sh`（sp3 で base と new） | `CLAUDE.md` の関門（数時間に 1 回） |

借りたもの: koruby の「比べ方」（ファイルごとに違う行の集合を old と new で比べる `ab_cmp.rb`）は `tools/mt_cmp.rb` に、ruby/spec の基準の表（`tools/spec_sweep/`）は `tools/upstream/baseline.rb` に。すぐ借りられるもの: saruby の `gc_bisect.rb`、`aot_interp_share.sh` の考え方（機械語の中で動いた割合を数える）。
