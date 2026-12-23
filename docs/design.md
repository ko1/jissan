# JISSAN / BASSAN / garuby — Design Document

## 1. 概要

JISSAN は、SSA-based register virtual machine と従来型の JIT compiler を備えた、Rust 製の言語処理系フレームワークである。

新しい実行方式を発明するのではなく、SSA、register VM、JIT compilation といった既存の技術を素直に組み合わせ、現代の環境でゼロから言語処理系を構築する。

最初の対象言語として Ruby を採用する。

## 2. プロジェクト構成・名称

| 名称 | 正式名称 | 役割 |
|---|---|---|
| JISSAN | JIT Interpreter with Static Single Assignment and Native compilation | 言語処理系フレームワーク |
| BASSAN | Bytecode As Static Single Assignment Notation | SSA-based bytecode / IR |
| KASSAN | Knowledge-Annotated Static Single Assignment Notation | JIT の HIR（guard・型つき演算・deopt の状態。docs/jit.md 2.2。user 2026-12-22） |
| TOSSAN | Target-Oriented Static Single Assignment Notation | JIT の LIR（機械語のすぐ上。docs/jit.md 2.3。user 2026-12-22） |
| garuby | Grand Ancestor Ruby | Ruby 処理系 |

実行コマンドは `garuby` とする。

ASTro 系との対応関係は以下の通り。

| | ASTro 系 | JISSAN 系 |
|---|---|---|
| フレームワーク | ASTro / ASTrust | JISSAN |
| プログラム表現 | AST | BASSAN |
| Ruby 処理系 | koruby / saruby | garuby |

~~JISSAN は Ruby 固有の処理を含まない、汎用的なフレームワークを目指す。~~

2026-11-28 に取り下げ: JISSAN / BASSAN は Ruby 特化でよい（user「ん－、Ruby 特化でいいや。別言語作る余裕無さそうだから。」）。きっかけは `nil_p` + `branch` を「nil ならジャンプ」の 1 命令にする案（YARV の `branchnil`）で、`nil` という Ruby の値を bassan の terminator に入れてよいか、という lead の問い。bassan crate と garuby crate の分け方はいまのまま（分けたままにするかは決めていない）。

## 3. 基本設計方針

- 実装言語は Rust とする。
- Rust の言語機能やイディオムに人為的な制限を設けない。
- SSA form をプログラムの正準内部表現とする。
- SSA-based register VM によるインタプリタを実装する。
- 従来型の JIT compiler を実装する。
- Precise Moving GC を当初からサポートする。
- JIT backend は現時点では限定しない。
- 実装の複雑化を避け、まず素直な処理系を構築する。

## 4. 全体アーキテクチャ

    Ruby source
        |
        v
       AST
        |
        | AST-to-BASSAN compiler (garuby)
        v
    BASSAN IR
        |
        +-----------------------+
        |                       |
        v                       v
    Interpreter          JIT compiler
                                |
                         Type specialization
                         SSA optimization
                         Lowering
                                |
                                v
                         Native code backend
                                |
                                v
                           Native code

    Runtime / Object model / GC

garuby が Ruby の意味論、オブジェクトモデル、ランタイム、AST から BASSAN への変換を提供する。

JISSAN は BASSAN の表現、実行機構、JIT compilation infrastructure などを提供する。

## 5. BASSAN: SSA-based bytecode

### 5.1 基本構造

BASSAN は SSA form による register-based bytecode である。

各命令は入力となる SSA value と、必要に応じて新たな SSA value を生成する出力を持つ。

例：

    v0 = load_arg 0
    v1 = load_arg 1
    v2 = add v0, v1
    v3 = mul v2, v1
    return v3

Operand stack は存在しない。

以下のような stack manipulation instructions は不要となる。

- dup
- swap
- pop
- topn
- setn

通常のローカル変数への代入も、可能な限り SSA value の対応関係として処理する。

### 5.2 Control flow

SSA の φ function は、basic block parameter によって表現する。

    entry(v0, v1):
        v2 = add v0, v1
        v3 = const 10
        v4 = gt v2, v3
        branch v4, then, else

    then:
        v5 = const 2
        v6 = mul v2, v5
        jump exit(v6)

    else:
        v7 = const 1
        v8 = add v2, v7
        jump exit(v8)

    exit(v9):
        return v9

ループも block parameter を利用して表現する。

インタプリタにおける block parameter の受け渡しは parallel copy として実装する。

SSA は静的な性質であり、ループの反復に伴って同じ VM register slot が繰り返し更新されることは許容する。

### 5.3 命令の粒度

当初は YARV と同程度の意味的な粒度を採用する。

ただし、stack machine に由来する命令は取り除く。

代表的な命令候補：

| 分類 | 命令例 |
|---|---|
| リテラル | const, new_string, new_array, new_hash |
| メソッド呼び出し | send, super, invoke_block |
| オブジェクト操作 | get_ivar, set_ivar |
| 環境操作 | get_env, set_env |
| 変数・定数操作 | get_global, set_global, get_constant |
| 制御フロー | jump, branch, return |
| ブロック | make_block |
| 例外 | raise |

命令名は暫定的なものである。

オブジェクト内部の load/store やポインタ演算まで BASSAN の命令として分解することは、当初は行わない。

BASSAN は言語の意味論に近い high-level SSA とし、JIT compilation 時に低レベル化する。

instance variable の読みの転送（2026-12-10）: compiler が同じ block の中で、前の `get_instance_variable :@x` の値か `set_instance_variable :@x, v` の `v` を、間の命令がすべて Ruby のコードを走らせず ivar を変えないもの（`Insn::keeps_ivars`）なら、次の `@x` の読みに使う（命令を出さない）。send・`opt_*`・yield・super・定数・global などを挟めば読み直す。規則と理由は docs/ivar.md 2.「Forwarding」。

### 5.4 命令定義

インタプリタの命令実装は、通常の Rust コードとして記述する。

JIT compiler における命令の lowering は別途実装する。

命令の意味を低レベル SSA assembler で全面的に記述する方式や、インタプリタの実装から JIT compiler を自動生成する方式は、当初の設計には含めない。

これは従来型 JIT compiler の実装方式に相当する。

命令定義には、必要に応じて以下の情報を付与する。

- Operand / result の型と個数
- Side effects
- GC の発生可能性
- 例外の発生可能性
- メソッド呼び出しの可能性
- Basic block terminator かどうか

これらの情報から verifier、disassembler、最適化処理などを支援できることが望ましい。

具体的な命令定義 DSL や Rust macro の設計は未決定である。

## 6. Interpreter

### 6.1 VM register

最初の実装では、SSA value ID をそのまま VM register slot のインデックスとして利用する。

    SSA value v0 -> regs[0]
    SSA value v1 -> regs[1]
    SSA value v2 -> regs[2]

各関数が必要とする VM register 数は静的に決定される。

garuby の VM register は tagged VALUE を保持する。

物理 VM register allocation や slot の再利用は、初期実装では行わない。

### 6.2 Register stack

Operand stack は存在しないが、メソッド呼び出しのための register frame stack は存在する。

各メソッド呼び出しに対して、必要な register 領域を確保する。

    Register stack:

    +------------------+
    | Caller registers |
    +------------------+
    | Callee registers |
    +------------------+
    | Unused           |
    +------------------+

各 frame は register base pointer を持つ。

命令は概念的には以下のように実行される。

    regs[dst] = add(regs[lhs], regs[rhs])

命令の実行ごとに stack pointer を更新する必要はない。

Control frame と VALUE を保持する register 領域は、論理的に区別する。

具体的なメモリレイアウトは未決定である。

### 6.3 メソッド呼び出し

引数は任意の SSA register ID の列として指定する。

    v12 = send :foo, v3, [v7, v2, v9]

この命令は以下を表す。

    receiver = v3
    arguments = [v7, v2, v9]
    result = v12

引数を別の operand stack に積むことはしない。

Callee frame を確保し、caller の指定された register slot から直接引数をコピーする。

概念的な処理：

    for i in 0..argc:
        callee_regs[i] = caller_regs[arg_regs[i]]

Receiver、keyword arguments、block argument などについては別途 calling convention を定義する。

この方式は Dalvik / ART の register VM に近い。

### 6.4 Register window を採用しない理由

Lua や mruby では、caller の register frame の末尾と callee の register frame の先頭を重ね、引数コピーを省略する。

例えば、rN から P 個の引数を渡す場合、rN 以降を caller-save register 領域とする。

この方式には以下の利点がある。

- 引数コピーを省略できる。
- 計算結果を直接 parameter slot に格納できる。
- Register stack の使用量を削減できる。

一方、以下の制約が発生する。

- 引数を連続した register に配置する必要がある。
- Call をまたいで live な値を clobber 領域から退避する必要がある。
- VM register allocation が必要になる。
- SSA value ID と実際の register slot が一致しなくなる。

初期実装ではこれらの制約を避け、SSA form を直接実行することを優先する。

引数コピーの実際のコストを計測し、必要に応じて register window 方式などを検討する。

### 6.5 将来的な VM register allocation

SSA value ID と物理 VM register slot を分離することで、以下の最適化が可能となる。

- Liveness に基づく slot reuse
- Register frame size の削減
- Register coalescing
- Block parameter のコピー削減
- メソッド呼び出し時の引数コピー削減
- Overlapping register window

VM register 数には machine register のような厳しい固定上限がないため、通常の register allocation とは異なる最適化問題となる。

SSA form は JIT compiler 用の正準表現として保持する。

### 6.6 Register allocation（2026-12-10、user 合意「打倒 CRuby」の次の段）

それまで register は SSA value id そのもの（`nregs = num_values + 1`）で、frame が大きく（fib 14、5 行の while の `<main>` 11）、`send_op` の nil 埋めと、loop の back edge ごとの phi copy（`move` + `jump`、Optcarrot 1 回で 35.8M）が残っていた。BASSAN は SSA のまま、`lower`（code.rs）が value → register の表を作り、op・pool・site の register をその表で書き換える。

1. **Liveness**（JISSAN 上、`lower` の中）: 使用は命令の operand、terminator の operand、edge の引数（行き先の parameter が読まれるものだけ）。`opt_*_imm` になる引数の `lit` は使用に数えない（その `lit` は出さない）。定義は命令の値、block の parameter（block の入口）、`Try` の値。
2. **Interference**: 命令の定義はその直後に live な値と干渉する（自分の operand とは干渉しない: `v8 = opt_plus_imm v4, 1` は v4 と同じ register になれる。op は operand を読んでから結果を書く）。block の parameter は互いに、入口で live な値と干渉する。例外の経路は保守的に: `Try` の値と handler の例外の parameter（VM が unwind で書く）は、`Try` の時点で live な値（edge の引数を含む）すべてと干渉する。
3. **Coalescing**: 各 edge の (parameter, 引数) を、二つの class が干渉しなければ一つにする（union-find、class の隣接を合わせる）。同じ register になった move は出さない。
4. **割り当て**: 固定するもの: entry block の parameter（self と引数、VM が `1..` に並べる）は register `0..n`。`binding` が frame からいつでも読む自前の environment（entry の `new_env`、`ScopeInfo::env_reg`）は専用の register にして、どの値とも共有しない（`lower` が新しい番号を返し、`ScopeInfo` を書き換える）。`self`（register 0）も同じく専用: VM が instance variable・block・`binding` のために `regs[base]` をいつでも読む。残りは定義順に greedy（干渉する class の色を避ける最小の番号）。edge でまだ copy される値は、その edge の parameter の register をできれば避ける（copy に循環を作らない: gcd の `a, b = b, a % b` が scratch 経由の 3 move でなく 2 move）。scratch は最後の 1 個（`nregs - 1`、`opt_*_imm` の fallback の引数・`opt_aset` の結果・move の循環）。
5. **残った phi の move**: これまでどおり並列コピーを順に並べ、循環は scratch を通す。

「1 値 1 register」に頼っていたものと扱い:

- 落とす `lit nil`（frame は nil で始まり、その op しか書かない）: その register にあるのが `lit nil` の値だけのときに限り落とす。`lit nil` の値は coalesce せず、ほかの値が使わない 1 つの register を共有させる（opt-7、440f886）。
- binding / local_variables / eval: register の local は名前だけで値を読まない（`Slot::Reg`）。読むのは environment の register だけ（上の専用 register）。backtrace は pc と line だけ。`--dump-code` は register 番号を `v` で出す。
- 捕まえた変数: environment の中（register ではない）。block literal の environment は send の operand なので、その send までは生きている。`BlockRef` は値を写す。
- send の引数: pool の番号を register に書き換える（`Code::pool`）。`SiteBlock`・`ClassDef::under` も。結果の register が引数と同じでもよい（引数は frame を積むときに写し、結果は戻りで書く）。
- block の parameter: entry と同じ固定。handler: `Handler::exc` は割り当てた register、stub の move はその後。
- Fiber: frame の形は同じ（ctx ごとの regs）。
- GC: frame は push のときに nil で埋めたまま（root map は 7.3、次の段）。register は書かれた Value しか持たない（op の結果・引数・move・scratch の Fixnum）ので、死んだ値が残っても有効な参照で、moving GC はそれも更新する。古い値を残すのは今と同じ（死んだ値の object を生かしておくだけ）。

## 7. Garbage Collection

### 7.1 要件

Precise Moving GC を当初からサポートする。

Non-moving GC に限定することで実装を簡単にする方針は採用しない。

ASTro / ASTrust の既存 GC infrastructure の設計および実装の再利用を検討する。

実装の現状（2026-12-23）: 自前のヒープ（`crates/garuby/src/heap/`。参照は object のアドレス、16 バイトの header と slot を生メモリに並べ、bump で割り当て、Cheney の copy で動かす）。ASTro / ASTrust の実装は使わず、決まり（rooting・stress・古い参照の検査）を参考にした。いまの姿は docs/gc.md、配置を決めた経緯と計測は docs/heap2.md、`unsafe` は docs/unsafe.md 4 章。

### 7.2 Interpreter の root management

VM register slot を GC root の格納場所として利用する。

初期実装では以下の方式を採用できる。

- Register slot を NIL で初期化する。
- 有効な frame の全 register slot を走査する。
- Tagged VALUE によって object reference を識別する。
- Moving GC 時には register slot を書き換える。

この方式は precise GC であるが、dead value も root として保持される。

### 7.3 Liveness-based root map

BASSAN は SSA form であるため、liveness analysis により各 safepoint で必要となる register を決定できる。

    RootMap {
        pc,
        live_registers
    }

GC 時には live register のみを走査する。

これにより以下が可能になる。

- Dead object の不要な生存を防ぐ。
- GC の root scan コストを削減する。
- Dead register を実行時にクリアする必要をなくす。

例外経路、非局所脱出、runtime helper が使用する operand なども含めて、正しい root map を構築する必要がある。

### 7.4 Runtime helper と slots ABI

ASTro の slots ABI に相当する方式を利用する。

GC が発生し得る runtime helper には、VALUE 自体ではなく書き換え可能な VALUE slot を渡す。

概念例：

    runtime_add(context, &regs[lhs], &regs[rhs])

Moving GC 後は slot から VALUE を再取得する。

BASSAN interpreter では、VM register がもともとメモリ上に存在するため、slot を用意するためだけの追加 store を削減できる可能性がある。

ただし、helper 内部の間接参照や reload のコストは残る。

### 7.5 Fast path / Slow path

GC が発生しない操作については VALUE を直接渡すことができる。

    nogc_helper(VALUE, VALUE)
    may_gc_helper(Slot, Slot)

頻出する処理については、GC が発生しない fast path と、GC が発生し得る slow path を分離する。

Moving GC を維持しながら、GC safepoint の通過頻度と root の保存・復元コストを減らすことを目指す。

## 8. JIT Compiler

### 8.1 基本方針

従来型の JIT compiler を実装する。

BASSAN 命令ごとの lowering、型特殊化、ガード挿入、最適化を明示的に記述する。

初期段階では、多くの命令を runtime helper の呼び出しに変換するだけでもよい。

段階的に言語固有の最適化を追加する。

### 8.2 IR の階層

    BASSAN IR
        |
        v
    Type specialization
    Inlining
    Speculative optimization
        |
        v
    Low-level SSA IR
        |
        v
    Native code backend
        |
        v
    Machine code

Low-level IR では以下のような処理を表現する。

- 型ガード
- Unboxing / boxing
- 整数・浮動小数点演算
- Overflow check
- Load / store
- Runtime call
- Safepoint
- Deoptimization

独自の low-level IR を設けるか、backend の IR を直接利用するかは未決定である。

### 8.3 Native code backend

候補：

| Backend | 特徴 |
|---|---|
| Cranelift | SSA-based IR、高速なコード生成、Rust との親和性 |
| LLVM | 強力な最適化、stack map、既存ツールとの連携 |
| MIR | 軽量な JIT compiler |
| SLJIT | CPU 非依存の低レベルコード生成 |
| 独自 backend | GC、deopt、calling convention の自由度 |

Cranelift は有力候補だが、採用を確定しない。

必要な機能、生成コード品質、コンパイル時間、実装コストに基づいて選択する。

### 8.4 最適化

段階的に以下を導入する。

- Inline cache
- Type profiling
- Type propagation
- Speculative type specialization
- Constant propagation
- Dead code elimination
- Unboxing
- Method inlining
- その他の SSA-based optimization

Interpreter の quickening と JIT compiler の型プロファイルを共有することも検討する。

## 9. Deoptimization

SSA value と interpreter state の対応を利用する。

各 deopt point において、インタプリタを再開するために必要な状態を定義する。

    DeoptPoint {
        resume_pc,
        live_values,
        frames
    }

各値について、以下の情報を持つことが考えられる。

    VM register -> SSA value
    VM register -> Box(SSA value)
    VM register -> Constant

インライン化したメソッドの frame を復元する場合は、複数の論理 frame の状態を保持する。

### 9.1 明示的な side exit

型ガード失敗時などに side exit block へ分岐する。

Side exit block で必要な SSA value を VM register slot に保存し、インタプリタを再開する。

この方式であれば backend の特別な deopt 機能に依存しない。

### 9.2 Stack map による復元

より汎用的な方式として、各 SSA value の物理的な格納位置を stack map から取得する。

    VM state
        |
        v
    SSA value
        |
        v
    Machine register / Stack slot / Constant

これにより共通の deoptimization trampoline を利用できる可能性がある。

## 10. JIT Code と Moving GC

Moving GC では、GC 発生後に object reference が変更される可能性がある。

これは通常の SSA における「同一 SSA value は同じ値を表す」という前提に影響する。

したがって、GC をまたぐ object reference の更新を JIT IR 上でも正しく表現する必要がある。

### 10.1 Cranelift の stack map

Cranelift は GC reference を safepoint の前に stack slot へ spill し、その後 reload する方式を採用している。

Moving GC 後の参照を新しい SSA value として扱うことで、通常の最適化パスとの整合性を維持する。

利点：

- Moving GC と SSA optimization の整合性を確保しやすい。

欠点：

- GC が実際に発生しなくても spill/reload が発生し得る。
- Stack map が deopt に必要な value identity を直接提供するとは限らない。

### 10.2 将来的な検討事項

- Register location を含む stack map
- GC が実際に必要となった場合のみ register を保存する方式
- Safepoint の削減
- GC slow path における deoptimization
- GC 用 stack map と deopt 用 location map の分離

Moving GC 対応を失わない範囲で、通常実行時のコストを最小化する。

## 11. JIT Calling Convention

Interpreter と JIT の calling convention を同一にする必要はない。

以下の実行境界が存在する。

| Caller | Callee |
|---|---|
| Interpreter | Interpreter |
| Interpreter | JIT code |
| JIT code | Interpreter |
| JIT code | JIT code |

Interpreter 間では VM register slot に引数をコピーする方式を採用する。

JIT code 間では、以下の二つの方式を検討する。

### 11.1 Native call / return

通常の native function call を利用する。

利点：

- Backend の register allocation を最大限利用できる。
- Machine register による引数渡しが可能。
- 標準的な native calling convention を利用できる。
- GDB、perf、native stack unwinding などとの親和性が高い。

課題：

- Ruby の例外処理・非局所脱出
- Deoptimization
- Fiber
- Interpreter frame と native frame の混在
- Moving GC における native frame の走査

例外処理には native unwinding や明示的な status return などが考えられる。

Deopt した frame だけをインタプリタ実行に切り替え、正常終了後に native caller へ戻る方式も検討する。

### 11.2 VM continuation

Ruby のメソッド呼び出しを native call とせず、VM frame と continuation を利用して実行する。

Tail call や jump により制御を移す。

利点：

- VM stack を native stack から独立させられる。
- 例外処理や非局所脱出を実装しやすい。
- Interpreter と JIT の混在を扱いやすい。

課題：

- Call をまたぐ SSA value の保存が必要。
- Backend の register allocation が分断される。
- 独自の実行規約が必要となる。
- GDB や perf との連携が複雑になる。

### 11.3 現時点の結論

Calling convention は未決定である。

独自の calling convention や control stack は既存のデバッグ・プロファイリング環境との連携コストがあるため、安易には採用しない。

通常の native ABI を利用する方式も有力な候補として残す。

## 12. Ruby 固有の課題

garuby では以下について個別の設計が必要となる。

- Closure に捕捉されるローカル変数
- Binding によるローカル変数の観測・変更
- eval
- Exception handling
- ensure
- break / return などの非局所脱出
- throw / catch
- Fiber
- Keyword arguments
- Splat arguments
- Block arguments
- Method redefinition
- Inline cache invalidation
- Backtrace
- Object identity と Moving GC

通常のローカル変数は SSA value として表現し、外部から観測・変更され得る変数については environment slot などを利用する。

詳細な変換規則は今後設計する。

## 13. 実装ロードマップ

### Phase 1: BASSAN

- SSA IR のデータ構造
- Basic block と block parameter
- Instruction definition
- IR builder
- SSA verifier
- Disassembler
- SSA liveness analysis の基盤

### Phase 2: JISSAN Interpreter

- Register-based interpreter
- Register frame stack
- Control frame
- メソッド呼び出し・復帰
- Block parameter の parallel copy
- GC safepoint と root enumeration

### Phase 3: garuby

- Ruby runtime
- Object model
- Precise Moving GC
- AST-to-BASSAN compiler
- Ruby の基本的な言語機能
- 既存 Ruby プログラムの実行

最初の実用的なマイルストーンとして、JIT なしで Optcarrot を実行できることを目指す。

### Phase 4: Baseline JIT

- Native code backend の選定
- BASSAN instruction lowering
- Runtime helper call
- Interpreter / JIT bridge
- Moving GC 対応
- 基本的な side exit

### Phase 5: Optimizing JIT

- Type profiling
- Speculative specialization
- Unboxing
- Deoptimization
- Method inlining
- SSA optimization
- Calling convention の最適化

### Phase 6: Performance Engineering

- Interpreter dispatch の最適化
- VM register allocation
- 引数コピーの削減
- Liveness-based GC root map
- GC spill/reload の削減
- JIT compilation latency の削減
- Native code quality の改善
- GDB / perf との連携

## 14. 評価

以下の項目を計測できるようにする。

| 分類 | 評価項目 |
|---|---|
| Interpreter | 実行時間、動的命令実行数 |
| Register | Frame size、live register 数 |
| Method call | 呼び出し回数、引数コピー数 |
| GC | Root 数、safepoint 通過数、GC pause |
| JIT | コンパイル時間、生成コードサイズ |
| Native code | 実行時間、spill/reload 数 |
| Deopt | 発生回数、復元コスト |
| Implementation | 実装規模、複雑性、保守性 |

最適化は実測結果に基づいて追加する。

ASTro との比較も可能だが、JISSAN / garuby 自体の設計を ASTro との比較実験に限定しない。

## 15. 未決定事項

- BASSAN の具体的な命令セット
- Bytecode の binary encoding
- 命令定義の形式
- JISSAN と garuby の Rust API
- GC infrastructure の具体的な再利用方法
- Runtime helper の ABI
- Native code backend
- JIT 用 low-level IR の構造
- JIT calling convention
- Native stack unwinding
- Deoptimization metadata
- Moving GC における spill/reload の最適化
- Ruby の例外・環境・Fiber の実装方法

## 16. キャッチコピー

**garuby — Grand Ancestor Ruby**

A new Ruby implementation built on old, proven technologies.

Powered by JISSAN and BASSAN.

