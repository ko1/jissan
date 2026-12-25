# `super` の探索を覚える（`Vm::super_cache`、2026-12-25）

前は `super` のたびに祖先の列（`Vm::mro`）を作って、いまの method の場所を探していた。

## 表

256 個の表を（self の class、いまの method の owner と名前）で引き、見つけた method と、それがどの出現か（`Holder`、docs/refinements.md）を得る。`send_cache` と同じく `Vm::serial` が違えば無いものとする。定義・`include`・`prepend`・`undef`・可視性・特異 class の解放はどれも `serial` を変えるので、消す所は足していない。

site ごとの cache にしなかった理由: `super` を書いた関数は 1 つでも、module を通して複数の class の、alias や `define_method` で複数の名前の method になる。鍵に入っていれば、行き来しても別の場所に入る。

`super`（`op_super`）と `defined?(super)` が使う（`super_target`）。組み込みからの `super_of` は使わない。

## 覚えない

- **owner が祖先に 2 度以上ある**: どの出現の続きかは frame による（`super_place`）
- **block の self が替わっている**（`rebound_class`）: 探し始める class が self の class でない
- **refinement が 1 つでもある**（`Vm::refine`）: 答えが scope による。この条件が要る program は見つけられていない（外した版でも tests/rb と fuzzer は通った）。安全側に置いている
- 見つからないとき、組み込みの file をこれから読む `Method::Lazy`

## 命令数

trials/2026-12-25-garuby-callkinds の `call3-super.tsv`（1 回ずつ、loop の分を含む）。引数 1 つの `super` で 1,402 → 941、`--jit` 1,128 → 668（CRuby 798、YJIT 377）。機械語も、いまは `op_super` を呼ぶ。直接呼ぶには `Callee` に「self の class」の guard と `Holder` の印の付いた frame が要る（まだ）。

## 試験

tests/rb `super_cached_1225`（答えを変えうること全部を、温まった呼び出しの途中で）・`super_scopes_1225`（refinement の scope）、`super_*`、fuzzer の `super_mix`。わざと条件を外すと、「2 度ある」は tests/rb 5 本と fuzzer、「self が替わっている」は tests/rb 1 本（`super_late_mix`）が落ちる。
