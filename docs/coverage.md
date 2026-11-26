# rubyharness で測る garuby のカバレッジ

`~/ruby/rubyharness`（saruby・koruby と共有する、CRuby を正解にした差分テスト）を garuby に
当てる。`make test`（`CAT=array` で絞る、`STRESS=1` で GC stress）。止まった理由の集計は
`ruby tools/why.rb`（各ファイルの最初のエラー行を数える）。

garuby はファイル全体を先にコンパイルするので、未対応の構文が 1 つあるとファイルの
出力は全部なくなる。行単位の PASS 数は、ほとんど「コンパイルできたファイル」の数で決まる。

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
