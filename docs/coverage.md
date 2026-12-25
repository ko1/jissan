# rubyharness で測る garuby のカバレッジ

`~/ruby/rubyharness`（saruby・koruby と共有する、CRuby を正解にした差分テスト）を garuby に
当てる。`make test`（`CAT=array` で絞る、`STRESS=1` で GC stress）。止まった理由の集計は
`ruby tools/why.rb`（各ファイルの最初のエラー行を数える）。

garuby はファイル全体を先にコンパイルするので、未対応の構文が 1 つあるとファイルの
出力は全部なくなる。行単位の PASS 数は、ほとんど「コンパイルできたファイル」の数で決まる。

@@NEW@@

前の集計（2026-11-26〜12-25）は [history.md](history.md)。
