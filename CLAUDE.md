# JISSAN / BASSAN / garuby

進め方は ~/ruby/src/agent-process/PROCESS.md に従う（lead・subagent とも §10 は必ず守る）。以下はこのプロジェクトの profile。

## プロジェクト profile

- 目標と優先度: `docs/current_goals.md`（作業は todo から、この優先度で選ぶ）
- **token**: user 2026-12-11 06:1x JST「sonnet 一本でできることにしぼってください」「トークンがやばい」で節約モード（agent は sonnet 1 本、照合先がはっきりした作業だけ。opt-9（opus）は止めた）。同日 11:xx JST「お任せでどんどん一本は走らせといて」: sonnet 1 本を切らさず回す。12-12 00:3x JST「token がやばいのでキリがいいところで agent 止めといて」: 走っている 1 本を終わらせてマージし、新しい agent は起こさない（再開は user の指示で）。12-16 06:1x JST「freeze は実行しましょう」: frozen state の実装に opus 1 本（fix-37 の設計メモの案）。ほかの agent は起こさない。同日 06:2x JST「TODO はたかだか 1 subagent を上限に、ドンドン進めてください」: 同時に 1 本まで、終わったら todo から次を選んで切らさず回す（モデルは作業に合わせて: 照合先のはっきりした作業は sonnet、設計・呼び出し経路・GC は opus）。同日夜「トークン数ひっ迫してきたので節約モードでいきましょう」: 走っていた bignum-1（opus）は終わらせてマージし、その後は sonnet 1 本だけ・照合先のはっきりした作業だけ（opus は起こさない）、報告は短く。12-22 JST「fable team 使っていいので JIT 進めましょう。」「最高速の Ruby 処理系作りましょう。」「unsafe は最小限でいきましょう。ただ、要るのもわかるので、躊躇しないでいいです。」: 節約モードを解き、JIT（design.md 8、docs/jit.md）を fable の agent で進める（中核に触る作業は同時に 1 本、重ならない作業は足してよい）。同日「team 制はこちらを参考に」: `~/ruby/src/agent-process/TEAM.md` の lead → manager → worker で回す。この project の値と brief は `~/ruby/src/trials/2026-12-22-garuby-jit-teams/`（MANAGER_BRIEF.md・TEAMS.md・gates.sh）。manager は fable、worker は中核・設計が fable、照合先のはっきりした作業だけ sonnet。lead は最終報告の数字・author・`Claude-Session:` 行 0 を自分で確かめ、同じ返答で次の team を起こす。12-23 JST「どんどん頼むー。fable subagents を何個か使っていいよ」: 重ならない作業なら fable の team / agent を同時に数本（目安 3〜4 本）走らせてよい。それまで: 12-09 21:4x JST「いいよ。余裕ができたので、節約もしないで大丈夫。」で節約モードを解いた。設計・呼び出しの経路・GC の rooting・性能・コンパイラは opus、照合先がはっきりした作業は sonnet。回の切り方は PROCESS.md §11（短い回・新しい agent）。（経緯: 11-28「sonnet でできる簡単な作業だけ」→ 12-06 11:4x「Opus つかっていいよ」→ 同日 16:3x「token 消費を節約するモード」→ 12-09 解除）
- **agent は同時に 2 本まで**（user 2026-11-29「トークン節約のために、agent の数を 2 本に制限しましょう。」）。走っている agent が 2 本以上のあいだは新しく起こさない（そのとき走っていた 4 本は止めずに終わらせた）
- 常時の agent 数: 下限 1 本（下回ったら起動する。上の token の決まりの間は、sonnet でできる作業が無ければ 0 本でよい）。上限は資源と重なりで決める。コンパイラ（AST → BASSAN）とインタプリタの中核に触る作業は同時に 1 本まで。それと重ならない作業（計測・カバレッジの集計・docs など）は足してよい（user 2026-11-27）
- 照合先（oracle）: CRuby master `~/ruby/install/master/bin/ruby`（Makefile の `RUBY`。saruby / koruby と同じ。nightly が毎朝更新）。二番目の確認は 4.0.10
  - docs/coverage.md の 2026-11-26 の集計は 4.0.10 が正解だった。次の集計から master で取る
- ビルド構成: `cargo build --release`（release は LTO）。GC は割り当ての中で行う（ASTro / ASTrust と同じ）。safepoint で GC する比較用の feature `gc_at_safepoint` は消した（user 2026-11-27「うん、消していいよ」）
- 関門（コマンド）:
  - 警告: `cargo build --release` と `cargo test` の警告 0
  - `cargo test`（bassan の verifier・builder、garuby）
  - rubyharness: `make test`（`CAT=…` で絞る）を master と比べる。PASS 行が減っていないこと、`ruby tools/why.rb` の上位の変化
  - GC: `make test STRESS=1`（`GARUBY_GC_STRESS=1`）。stress が効いていることを GC 回数で確かめてから
  - timeout まで待つだけの既知のテストは `tools/known-hangs.list`（STRESS は `tools/known-hangs-stress.list`）で飛ばす（Makefile の `SKIP_LIST` の既定）。直したら行を消す。新しく timeout するものは足さずに原因を見る
  - 回し方（待ちを増やさない、user 2026-11-27）: commit ごとは `cargo test` と触った範囲（`CAT=…`、自前のテスト）だけ。`make test` の全体と `STRESS=1` の全体は、ひとまとまりの最後に 1 回（全体 1 回で 6〜15 分、STRESS は 17〜26 分かかる）。timeout まで待つテストが増えたら、原因を見るか todo に入れる
  - `--dump` / `--dump-code` の出力が、触った命令で意図どおりか
- 安全性の指標: `unsafe` は最小限（user 2026-11-27「ゆるめましょう！　最小限、くらいにしましょう」。それまでは「prism の FFI だけ、増やさない」）。bassan は `unsafe` 無しのまま。garuby で足すときは、1 つずつ `docs/unsafe.md` に「場所・なぜ要るか・safe な代わりの案とその代償」を書き（ASTrust の `sample/saruby/docs/unsafe_catalog.md` の形）、`unsafe` は専用のモジュールに閉じ込めて、ほかのファイルは `#![deny(unsafe_code)]` にする。lead はマージのたびに `grep -rn unsafe crates/*/src` の数と `docs/unsafe.md` を前回と比べる
- 計測機と排他: sp4（計測対象、専用）/ sp3（比較）。必ず `~/.local/bin/bench-lease claim / check / release`（sandbox の外で）。開発機では命令数だけ（時間は取らない）
  - ベンチ: fib / tak / loop / gcd（増やす予定、todo「計測」）。CRuby と並べてベンチごとに出す
  - 命令数だけでは見えない遅れがある（658ca62: 命令数 −7.5 % で cycles +10〜20 %、perf-1）。それでも merge ごとの関門に cycles は足さない。ときどき（目標の区切りや呼び出しの経路を変えた後）sp4 で時間を測る（user 2026-11-28「まぁ、時々 sp4 などでちゃんと計ってってやればいいよ。そんなに毎回厳密にはからないでも。時間かかるしね。」）。比べるのは直前の版だけでなく、11-26 の binary（`~/ruby/src/trials/2026-11-26-garuby-first-interp/garuby`）とも
- scratch: agent も lead も、session の scratchpad の中に自分専用のサブディレクトリを作って使い、片付けもそのサブディレクトリだけにする（2026-11-27、control frame stack の agent が scratchpad ごと `rm -rf` して、走っていた別の agent の binary と結果を消した）
- 重いジョブのラッパー: `~/.local/bin/saruby-heavy`（空きメモリで入場）。lease を待つコマンドは包まない
  - Makefile の `JOBS ?= 2`（rubyharness の `make test` の並行度の既定値）は 2 のまま（user 2026-11-27「まぁ2でいいのでは？」「並列度は他のセッションも走ってるから低く行きましょう」）。agent も lead も `JOBS` を上げて回さない。待ちは並列度ではなく、回す回数とハングするテストを減らして縮める
- todo: `docs/todo.md`
  - 済んだら本文に「**済み**」と書くだけにしない。`- [x]` にしてその場で `docs/done.md` へ移し、残りは別の `- [ ]` 項目にする。後の作業の残りを、済んだ user 依頼の下にぶら下げない（2026-11-29、lead が 3 つの user 依頼で付け忘れ、user「こういう管理ミス起こさないように」）
  - lead は定期チェックとマージのたびに `ruby tools/check_todo.rb` を流し、0 件にしてから報告する（「**済み**」のまま残った項目、todo に残った `[x]`、未解決の「要確認（stale?）」を出す）。「要確認（stale?）」は整理の agent が付けた疑いで、lead がその日のうちに事実（commit・コード・照合先との比較）を確かめて、移すか印を外す
- 済みの記録（done）: `docs/done.md`（todo の整理で作る）
- 実験と台帳: `~/ruby/src/trials/yyyy-mm-dd-garuby-…/`、`~/ruby/src/ideas/`（slug は `garuby-…`）
- 上流の不具合の記録: CRuby のものは `~/ruby/src/trials/2026-11-24-cruby-oddities/`（ASTrust と共有）
- 未マージの記録: `~/ruby/src/unmerged/jissan/`（`~/ruby/src/agent-process/bin/wt-archive`）。tag は `unmerged/<slug>`
- worktree: すべて `.claude/worktrees/`（harness の既定）。片付けは `wt-reap`
- 比べたい兄弟の実装: saruby（ASTrust、`~/ruby/astrust`）と koruby（ASTro）。prism と `src/prism*.rs` は saruby からの写し（`tools/gen_prism_ast.rb` で再生成）。ただし design.md 14「設計を ASTro との比較実験に限定しない」
- タイムゾーン: JST（マシンは UTC）
- このプロジェクト特有の注意:
  - JISSAN / BASSAN は Ruby 特化でよい（user 2026-11-28「ん－、Ruby 特化でいいや。別言語作る余裕無さそうだから。」、design.md 2）。それまでの「Ruby 固有の処理を含まない」は取り下げ。crate の分け方はいまのまま
  - builtin は**足してよい**（user 2026-12-24「じゃあよろしく　railsbench 行けるまでがんばりましょう」: lead の「組み込みはテストに要る最小限しか増やさない方針を終わりにしてよいか」への返事。それまでの 2026-11-26 の方針は取り下げ）。順番は railsbench と ruby-bench を動かすのに要るものから。CRuby の出力を正解にし、使わないコードの速さと起動の命令数を増やさない（初めて使うときに読む）。runtime は自前で持つ（ASTrust と共有しない。user 2026-12-09「じゃあ 1 で。実装に困ったら koruby/saruby を参考にする程度でお願いします。」。ASTrust の moving GC は 12-05 に既定になったが、組み込みは saruby の `Ctx`・フレームと結び付き、`unsafe` も約 1,100 か所で、そのままは使えない）
  - **見つけたバグ（誤った結果・crash・CRuby との違い）は、再現を rubyharness の `t/hand/` にも入れる**（user 2026-12-24「見つけたバグは rubyharness で他の処理系もチェックできるようにしてね」）: 直した commit と同じ回に、種類ごとに 1 ファイル（`garuby_<何>_<月日>.rb`。先頭に actual / expected のコメント、出力は決定的、garuby 固有の env を前提にしない、回数は 1,000 回前後まで回して他の処理系の最適化も通す）。自前の `tests/rb` とは別に。rubyharness は自分の file だけを名前で stage して commit する。koruby / saruby でも落ちるなら次の項のとおり報告する
  - koruby / saruby のバグを見つけたら、CRuby のバグと同様に報告する（user 2026-12-09「もし、それらにバグが見つかれば、CRuby のバグを指摘するのと同様に、それらにバグ報告しておいてください」）: 相手の todo（koruby `~/ruby/astro/sample/koruby/docs/todo.md`、saruby `~/ruby/astrust/sample/saruby/docs/todo.md`）に「（jissan から、日付）」と再現・CRuby の出力を付けて足し、その 1 ファイルだけを commit する。相手の lead セッションが生きていれば（`ListAgents` で見る）、書いたこと（ファイルと項目の見出し）を `SendMessage` で短く伝える（user 2026-12-09）。相手の todo に未コミットの変更があるときは触らず、`~/ruby/src/trials/2026-11-24-cruby-oddities/` の横に置く記録と同じ形で lead に報告して保留する。push はしない
  - インタプリタの `run` には単純な命令だけを置き、ほかは `slow_op` に出す（`run` が大きくなるとホットな変数がスタックに落ちる、6c1d403 で loop +9 %）
  - 呼び出しの経路は機能を足すたびに重くなっている（fib で 1 呼び出し約 100 命令増）。呼び出しに触る変更は命令数を測る
  - builtin の rooting: 割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない（docs/gc.md）
  - 命令名は YARV の `opt_*` に合わせる
  - `opt_*` 命令は「無くても動く」（user 2026-11-27「YARV で opt_ は、『なくても動く』（なぜならただのメソッドだから）、というのがあります。bassan でもそうしたいな。」）: どの `opt_*` も、同じ名前のメソッドの `send` に置き換えて同じ結果になること（再定義・可視性・`method_missing`・backtrace も）。速い経路は「受け手がその builtin のメソッドを持ち、再定義されていない」ときだけ。コンパイラは `opt_*` を出さずに全部 `send` にする切り替えを持ち、テストを両方で流す。メソッドでないもの（`nil_p`・`defined` など）は `opt_` を付けない
  - BASSAN の命令を変えたら docs/bassan.html を作り直して artifact を republish する（README の URL）
  - 安いモデルの agent に渡さないもの: BASSAN の命令設計、インタプリタの `run` と呼び出しの経路、GC の rooting の設計
  - この機械では sandbox が起動しない（nested user namespace）。sandbox の外で走らせる
