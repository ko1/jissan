# rubyharness で測る garuby のカバレッジ

`~/ruby/rubyharness`（saruby・koruby と共有する、CRuby を正解にした差分テスト）を garuby に
当てる。`make test`（`CAT=array` で絞る、`STRESS=1` で GC stress）。止まった理由の集計は
`ruby tools/why.rb`（各ファイルの最初のエラー行を数える）。

garuby はファイル全体を先にコンパイルするので、未対応の構文が 1 つあるとファイルの
出力は全部なくなる。行単位の PASS 数は、ほとんど「コンパイルできたファイル」の数で決まる。

## いまの集計（2026-12-25、master 16ddf2d）

- 3,636 file。CRuby と一致した行 700,776、一致しない行 262,242、panic 0
- 一致しない行の多くは、無い機能で止まった file の残りの行
- ruby/spec と bootstraptest の数は [status.md](status.md)「互換性」

前の集計（2026-11-26〜12-25）は [history.md](history.md)。
