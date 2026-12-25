# 経緯（過去の目標と、過去の集計）

いまの目標は [current_goals.md](current_goals.md)、いまの状態は [status.md](status.md)。ここは、その 2 つから 2026-12-26 に移した記録で、
文面は変えていない。書かれている数字と「いま」は、その日のもの。2026-11-27 の決定（Fiber の作り方など）は今も有効。

# 目標の経緯

## 2026-12-22〜26 の最優先（user 2026-12-22〜23 JST）: JIT で最速に

「fable team 使っていいので JIT 進めましょう。」「最高速の Ruby 処理系作りましょう。」「ZJIT 超えたいね」「unsafe は最小限でいきましょう。ただ、要るのもわかるので、躊躇しないでいいです。」下の順位の 3 と 4 の間では、当面こちらを先にする。

いまの位置（sp4、2026-12-24 19:06 JST、ce1fe7c、`~/ruby/src/trials/2026-12-24-garuby-string-builtins/sp4/`。13 本の表は README の「Speed」）:

- `--jit` は 13 本すべてで YJIT と ZJIT の両方より速い（Optcarrot 809.7 fps 対 304.6 / 348.8、alloc_small 0.183 秒 対 0.387 / 0.317）
- monoruby には Optcarrot（1346.2 fps）で負けている
- `--jit` 無しは、CRuby のインタプリタより binary_trees で遅い

次にすること（詳しい順番は docs/jit-opt.md 5 章、個別の件は todo）:

1. Optcarrot の定常フレームの残り（trials `2026-12-24-garuby-optcarrot-gap` の ⑧ から）: ivar の型
2. 文字列の `size`・`<<`・`+`・式展開を機械語の側でも（encoding の段 1 の後）
3. インライン化を広げる（ブロックの中に呼び出しが残る形、`inject`、再帰の 1 段）、読みの使い回し、割り当ての除去、残った検査の整理
4. 13 本以外のプログラムで測る（いまの数字は、目標にしてきたベンチのもの）

守ること:

- **正しさを先に。** 機械語・GC に触る変更は、merge の前に (1) `tools/jitfuzz` を 1,000 seed 以上、(2) 実装したのとは別の agent による review、(3) GC stress・exit stress を含むテスト。2026-12-23 に、fuzzer を通った変更から review で誤った結果が 3 件見つかった
- ベンチは 1 本ずつ前後を出し、平均を書かない。区切りごとに sp4 で時間を測る
- 互換性の作業（CRuby との違いを直す）は、これと並べて続ける。組み込みは足してよい（2026-12-24 から。CLAUDE.md）

まだ目標にしないもの: arm64、`--jit` を既定で入れること、世代別 GC、Ractor。Thread は「その次」の 2。

## 2026-12-24 からの目標（user 2026-12-24 JST）: garuby をまともにして、フェアな条件で比べる

「高速化がひと段落したら、garuby をまともにしていきましょう。フェアな条件で比べてみたい」「じゃあよろしく　railsbench 行けるまでがんばりましょう」

**目標: ruby-bench の railsbench が、CRuby と同じ応答を返して動くこと**（`~/ruby/var/ruby-bench/benchmarks/railsbench`、Rails 8.1）。その先が、下の「フェアな比べ方」。2026-12-24 19:06 JST の計測（13 本すべてで YJIT・ZJIT より速い）で、高速化は「ひと段落」とした。

いまの garuby は、割り込みの検査・Thread・signal・String ごとの encoding が無い分、身軽で得をしている。比べる前に、相手と同じ仕事をするようにする。

順番（rails-0 の調査〔2026-12-24〕で直した。束・大きさ・途中の目標は docs/rails-plan.md）:

1. **走っているもの**: 割り込みの検査と trap（int-1）、refinement（ref-1、user 2026-12-24「あと refinement とかの対応かなあ」。使わないコードの道は変えない）、String ごとの encoding（enc-1）
2. **束 1**: autoload・const_added・include の hook・Module のサブクラス・ruby2_keywords（中核、ref-1 の後）と、File / Dir / IO（並べてよい）
3. **正規表現の本物**（束 3）: 中核と重ならず、いちばん大きいので早く始める
4. **C 拡張**（束 4: CRuby の C API の互換層。user 2026-12-24「B いきましょう　koruby と同じ感じでいいかな」。段 1 は仕組みと racc・json）と、encoding の残り（束 2）、Pathname（束 5）
5. **Thread**（束 6、int-1 の後）: railsbench で要る本物の Thread は、接続プールの見回り 1 本だけ
6. **つなぐ**（束 7）: 当て木を全部外し、bundler を通して、手を加えない railsbench を動かす

作り方の原則（user 2026-12-24「意味を損なわず『よくある形だけを、最小限の手順で済ませている』ようにコンパイルできるなら一番です」）: 機能を足しても、よくある形の機械語に検査を足さない。前提（再定義されていない・割り込みが無い・TracePoint が無い・refinement の範囲の外）を置いてコンパイルし、崩れたら無効化（patch point・上限の書き換え）か side exit でインタプリタに戻す。意味は省かない。呼び出しに触る機能は、fib・tak・Optcarrot の 1 回あたりの命令数を前後で出す
- **特定のベンチマークだけに合わせた調整はしない**（user 2026-12-25「あまり特定ベンチマークだけに特化したチューニングはやめといてね。ある程度一般性を担保して。」）。速くする変更を入れる条件:
  - 効く形を、ベンチの名前でなく言語の形で書ける（「引数つきの `super`」はよい、「railsbench の `get_header`」はだめ）
  - きっかけのベンチのほかに、別に書かれたプログラム（ruby-bench のほかの項目、gem、操作ごとの計測）でもその形が現れ、効くことを数で示す。きっかけのベンチでしか効かないなら入れない
  - 効かない側（形が外れたとき、使わないコード）の費用も一緒に出す
  - しきい値や表の大きさを、1 つのベンチの数に合わせて決めない

フェアな比べ方（lead の案）:

- プログラムは、結果を見る前に決める: ruby-bench（`~/ruby/var/ruby-bench/benchmarks`）のうち、手を加えずに動くもの全部。動かないものは、理由と一緒に一覧に残す
- 相手は CRuby（interp・YJIT・ZJIT）・koruby（interp・AOT・PGO）・saruby・monoruby。同じ日に、同じ機械（sp4）で交互に。全部の出力を CRuby と照合する
- 起動とコンパイルを含む時間と、温まった後の時間を分けて出す。メモリ（最大 RSS）も並べる。ベンチごとに出し、平均は書かない

## 2026-12-09 からの最優先（済み: 2026-12-10 に sp4 で CRuby のインタプリタを上回った。user 夜 JST「とりあえず optcarrot で CRuby に勝ちたいねえ」）

11-30 の「今は性能よりも互換性拡充」を置き換える。lead の解釈: 相手は CRuby master のインタプリタ（JIT なし。JIT はまだ目標にしない）、指標は sp4 の `bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` の fps（checksum 59662 のまま）。出発点は garuby 15.5 fps・CRuby 59.5 fps（sp4、11-28 / 12-01）で、約 4 倍の差。

- 進め方: プロファイルで大きいものから。`opt_*` は「無くても動く」の決まり（CLAUDE.md）を守る。ベンチ専用の細工はしない（Optcarrot だけが速くなる形にしない）
- lead の最初の profile（2026-12-09、開発機、`perf record -e instructions:u`、863ad83）: `slow_op` 30.2 %・`run_body` 28.5 %・`get_ivar` 19.8 %・`set_ivar` 5.6 %・`invoke` 4.7 %・Array の builtin 3.6 %・`class_of` 1.9 %。ivar は `(Sym, Value)` の Vec の線形探索、`send` と ivar の命令は `slow_op`、`[]` / `[]=` / `&` / `|` / `<<` / `>>` は `opt_*` が無く普通の呼び出し
- 互換性の作業は止めないが、中核の agent 1 本の枠はこちらを先にする
- user 2026-12-10 0x JST「止まらずにどんどん他のことでも進めてね」: lead は返事を待って止まらない。決めかねる点は問いを出したうえで、返事を待たずに別の作業（中核と重ならないもの）を進める。同じ返事で opt-1 の fib 約 +3 % を受け入れた（「いいよ」）
- user 2026-12-10 夕 JST「お任せします。打倒 CRuby!」: sp4 で master ffbfa10 が CRuby master を約 2 % 上回った（55.1 vs 54.1 fps）後、差を広げる。次の構造的な一歩はレジスタ割り当て（phi のコピーの合併を含む、ra-1）。nil 埋めをなくす root map はその後（docs/gc.md、design.md 7.3）

## 2026-11-27 の目標（済み。user「builtin を増やさない方針の見直し 以外を全部やって」）

lead が 3 つの候補（control frame stack / JIT なしで Optcarrot / builtin を増やさない方針の見直し）を出したのに対する答え。方針の見直しはしないので、builtin を増やさない方針（下）はそのまま。

1. **control frame stack**（todo「インタプリタ」）: Ruby の 1 呼び出しを Rust の 1 再帰にしない。backtrace・非局所脱出・Fiber・deopt の土台。呼び出しの経路そのものに触るので、コンパイラ・インタプリタの中核の agent は同時に 1 本の決まりのとおり、ほかの中核の作業と重ねない
2. **JIT なしで Optcarrot を動かす**（design.md 13、最初の実用的なマイルストーン）。`~/ruby/var/ruby-bench/benchmarks/optcarrot`。まず何で止まるかを順に調べ、言語の中核で止まるものから片付ける
   - builtin: 方針は変えない。Optcarrot が要るものは「テストに要る最小限」として足す（lead の解釈。Optcarrot をそのテストとみなす）。範囲が大きくなりそうなら（Float・Regexp・IO の大半など）、足す前に user に相談する
3. 言語の中核の残り（todo の「core-N の残り」）: 1 と 2 の合間に。`method_missing` は core-7 で作業中

進み（2026-11-27）: 1 は済み（cfs、72135bb）。2 は済み（oc-3、26be0d1: `garuby bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` が何も手を入れずに checksum 59662）。残りは 3 と、各段の「残り」の項目

2026-11-27 の user の決定（lead の質問への回答）:
- control frame stack の設計（docs/frames.md）: builtin の呼び出しでもフレームを積む、深さの上限 10,000 フレーム（builtin も数える）、止める線は fib / tak +2 %・while +1 %、Integer#step は Fiber の段で prelude に移す —「提案どおりでよい」。Fiber の作り方は、user「ASTrust/saruby どうしてる？」→ lead「saruby は機械スタックを mmap して asm で切り替える（unsafe 23）。garuby は unsafe を prism だけにしているので同じ作りにできない」→ user「ゆるめましょう！　最小限、くらいにしましょう」→（lead が一度 saruby 式を第一案にした後）user「Rust の call をしない限り、Fiber 切り替えは VM のスタック切り替えになるから一切のマシン制御要らないって理論だよね」。→ lead「ブロックを呼ぶ builtin だけ Ruby で書き、`<=>` などの callback は Rust のまま」→ user「一般論として callback method を呼ぶと任意の Ruby が走るでしょう。…これらが Fiber.yield を呼ばない、というのはナイーブすぎる仮定」→ lead が 3 案（1. saruby 式の Fiber ごとの機械スタック / 2. Lua の `lua_callk` 式に builtin を再開できる形に / 3. Fiber ごとに OS のスレッド）を出し、user「まぁつまんなくはあるんだよね。『絶対に Rust からの VM 起動を許さない』と extreme を狙うのはアリ。だけど、ASTrust と比較しづらくなるから、いいかな。TODO に夢的選択肢としてかいておいて。で、1 でいきましょう。」
決まり（2026-11-27）: **Fiber は 1 = saruby 式**。Fiber ごとに機械スタックと VM の列（フレームの列・レジスタの列）を持ち、切り替えでは両方を入れ替える。Rust の builtin がどこで VM を呼び直していても `Fiber.yield` できる。unsafe は専用のモジュールに閉じ込めて docs/unsafe.md に記録する（CLAUDE.md「安全性の指標」）。設計は control frame stack の agent が docs/frames.md の Fiber の節に書き、lead が確認してから実装する。「Rust から VM を起動しない」極端な作りは todo の夢の選択肢
- Float: 「最小限を入れる」= flonum の値の表現と、四則演算・比較・`floor` / `round`・`to_s`・`"%.2f"`・`Process.clock_gettime` だけ。ほかは ASTrust を待つ
- File の `binread` / `basename` / `extname`、`require` / `require_relative` を実行時に読む作り（設計を先に docs に書いて確認、control frame stack の後）、ARGV:「3 つとも進める」

順序: control frame stack を先にし、Optcarrot の調べ（コードに触らない）はそれと並べて進める。Optcarrot のための中核の修正は、control frame stack のマージの後か、触る部分が重ならないことを確かめてから。

## それより前の最優先（2026-11-26〜27、ほぼ済み）: 言語の中核を広げる

- 2026-11-26 の方針（todo「Ruby の機能」）: builtin は増やさず、コンパイラと VM の言語の中核を進める。順は `docs/coverage.md` の rubyharness の集計による。
- 済み: `A::B`（306）、`def obj.x`（149）、`class << x`（59）（fde8655 / 1b807a3）、`&.`（37）、`defined?`（35）、`__FILE__`（31）、`alias`（27）（2c286b2）、ブロックのキーワード引数・`&b`（36）、`*rest` の後の必須引数（17）（845a1d1）、Splat（26）、ネストした多重代入・引数の分解（25）、クラス変数（22）、補間つき Symbol（20）、`...` の転送（12）（4a845e1）、`private` / `public`（17）、`def` の中の `def`（15）、`undef`（15）、`alias_method`（12）、ブロックの中の引数なし `super`（5）、Proc の中の `yield`（69be3eb）、`case ... in`（13）（1e98dda）、`$!` ほか core-1〜5 の残り（e5b92bc）
- 2026-11-27 の coverage（docs/coverage.md）: 構文で止まるのは 32 ファイル。止まりどころの大半は範囲外の builtin（1158）と Regexp（399）・Float 系（376）
- 後回し: Regexp と Float。runtime の側で、ASTrust を待つ（Float の値の表現、flonum だけは garuby が持つ）。Float は 2026-11-27 に最小限を入れた。Regexp は user 2026-11-27「もうちょっと待とうか」「間に合わせるためにインチキ実装くらい作ろうか」: 本物は ASTrust を待ち、Optcarrot に要る分だけ間に合わせを作る（ASTrust のものが来たら置き換える）

## 2026-11-30 からの重点（user 11:4x JST「今は性能よりも互換性拡充（runtime 以外）に注力しておこう」）

lead が sp4 で性能を測り（`~/ruby/src/trials/2026-11-30-garuby-sp4-perf/`）、fib / tak がまだ 11-26 の版より遅い理由を話した直後の指示。決まり: 性能の作業（todo「fib / tak が 11-26 の版より遅い」ほか）はいまは起こさない。互換性は runtime（builtin のメソッド・クラス）の外、つまりコンパイラと VM の言語の機能から進める（todo「構文だけで止まるファイル」の項など）。builtin は下の「最小限」の決まりのまま（lead の解釈: 禁止ではなく、重点を言語の機能に置く）。設計の作業（文字列の `eval` など）を opus で進めるかは user「2 は、もうちょっと待とうか」（2026-11-30）で待つ

2026-11-30 16:5x JST: lead が次の重点を A（文字列の `eval`）/ B（環境の捕まえ方・Binding・`END`・`catch`/`throw`、opus）/ C（Rational・Bignum）/ D（待つ、sonnet で builtin の不具合直し）で聞いた答え、user「D かな。上限にもう到達しそう。つらい。」。決まり: D。token の上限が近いので、走っている fix-4 を終わらせたら新しい agent は起こさない（user が再開を言うまで）。定期チェックは変化が無ければ報告を短くする

2026-12-06 11:4x JST: lead が「sonnet の agent を 1 本再開して `[S]` を片付けてよいか」と聞いた答え、user「Opus つかっていいよ」。決まり: D を解き、設計の作業（A の文字列の `eval` から）を opus で再開する。agent は同時に 2 本まで・中核は 1 本までのまま。lead の解釈: 重点は 11-30 の「互換性拡充（runtime 以外）」のまま、性能の作業はまだ起こさない

2026-12-06 16:3x JST: user「token が復活したので、token 消費を節約するモードに入ってください。」。決まり（lead の解釈）: agent は sonnet で同時に 1 本まで、`[S]` だけ。opus の作業は待つ。重点は同じ

## builtin の足し方（user 2026-11-30「じゃあ最小限で」。2026-12-24 に取り下げ: 足してよい）

lead が「rubyharness で止まるファイルの多い順に sonnet で builtin を足し続けるか」と聞いた答え（2026-11-29 に 8 本で builtin を足し、起動の命令数 +1.7 %、1 本あたり PASS +100〜+240 と減ってきていた）。lead は最初「足さない」と読み違え、user「ああいや、最小限の追加なら認めますって意味」で訂正。決まり: rubyharness で止まるファイルの多い順に builtin を足してよい。ただし 1 つずつ最小限（止まっているファイルが要る形だけ。周りのメソッドや option を先回りして揃えない）。起動の命令数を増やさない（Rust で書くか、Data / Struct のように初めて使うときに読む。prelude に足すのは避ける）。Float・Regexp・Bignum・Rational の本体は ASTrust を待つ（2026-11-27 の決定のまま）

## 低い優先度で続けるもの（2026-11 の時点）

- カバレッジの集計を取り直す（照合先は master。2026-11-27 に取り直した）。目標の区切りごとに coverage.md を更新する
- 計測: sp4 で CRuby と並べて測る、ベンチを増やす（todo「計測」）

## まだ目標にしないもの（2026-11 の時点。JIT は 2026-12-22 に解除）

- JIT（Phase 4 以降）
- builtin の拡充（runtime を ASTrust と共有するかが決まってから）。上の Optcarrot に要る最小限は別

2026-12-09 21:4x JST: user「いいよ。余裕ができたので、節約もしないで大丈夫。」（lead の問い「Rational を入れてよいか」「fiber_deep_nest の SEGV を opus で直してよいか」への返事）。節約モードを解く。agent は同時に 2 本まで・中核は 1 本までのまま

2026-12-09 22:0x JST: user「今すぐじゃないけど、ひと段落して落ち着いたら agent を増やすのをやめてください。リスタートします。」。決まり: いま走っている rat-1（Rational、opus、worktree agent-a4726502fa01bd8cb）と hit-1（Hash の反復中の追加、opus、worktree agent-ab795932ad4fde63b）を終わらせてマージしたら、新しい agent は起こさない（fiber_deep_nest の SEGV も起こさず todo に置く）。リスタートで agent が止まっていたら、worktree の commit と scratchpad の rat1/ hit1/ の handoff を見て、マージするか未マージとして記録する

# rubyharness の集計の経緯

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
