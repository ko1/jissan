# 現在の目標（JISSAN / garuby）

作業そのものは `docs/todo.md` から取る。この文書は、どの todo を先に消化するかを決めるための優先度だけを書く。user の指示で変わったら、ここを直す（会話にだけ残さない）。


## user からの依頼

user から直接頼まれたことは、todo に「user 依頼（日付・原文）」として入れ、下の順位より先に扱う。user が優先度を言ったら（「のんびり」など）それに従う。

## 優先順位（user 2026-11-27 了承）

design.md 3 の基本方針から:

1. 設計の原則: SSA を正準の内部表現にする、JISSAN に Ruby 固有の処理を入れない、Precise Moving GC を当初から、まず素直な処理系
2. unsafe を増やさない（prism の FFI だけ）
3. CRuby 互換（照合先は CRuby master）
4. 性能（実測に基づいて足す、design.md 14）

## いまの最優先: 言語の中核を広げる（ロードマップ Phase 3 の途中）

- 2026-11-26 の方針（todo「Ruby の機能」）: builtin は増やさず、コンパイラと VM の言語の中核を進める。順は `docs/coverage.md` の rubyharness の集計による。
- 次に効くもの（coverage.md、止まったファイル数）:
  - 済み: `A::B`（306）、`def obj.x`（149）、`class << x`（59）（fde8655 / 1b807a3）、`&.`（37）、`defined?`（35）、`__FILE__`（31）、`alias`（27）（2c286b2）、ブロックのキーワード引数・`&b`（36）、`*rest` の後の必須引数（17）（845a1d1）、Splat（26）、ネストした多重代入・引数の分解（25）、クラス変数（22）、補間つき Symbol（20）、`...` の転送（12）（4a845e1）、`private` / `public`（17）、`def` の中の `def`（15）、`undef`（15）、`alias_method`（12）、ブロックの中の引数なし `super`（5）、Proc の中の `yield`（69be3eb）
、`case ... in`（13）（1e98dda）
  - 未（2026-11-27、core-5 の後）: coverage 順で残る言語の中核はほぼ無い。止まりどころの大半は範囲外の builtin（`define_method`、`extend`、`class_eval`、`method` など）か Regexp / Float。次の目標を user に相談中（control frame stack / Optcarrot / builtin の方針）
  - 後回し: Regexp（266）と Float（249）。runtime の側で、ASTrust を待つ（Float の値の表現、flonum だけは garuby が持つ）
- 中核の土台で、早めにやるもの: control frame stack（backtrace・非局所脱出・Fiber・deopt の土台、todo「インタプリタ」）
- 最初の実用的なマイルストーン: JIT なしで Optcarrot を動かす（design.md 13）

## 低い優先度で続けるもの

- カバレッジの集計を取り直す（照合先を master にして）。coverage.md を更新する
- 計測: sp4 で CRuby と並べて測る、ベンチを増やす（todo「計測」）

## まだ目標にしないもの

- JIT（Phase 4 以降）
- builtin の拡充（runtime を ASTrust と共有するかが決まってから）
