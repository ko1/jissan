# JISSAN / BASSAN / garuby — Design Document

## 1. 概要

JISSAN は、SSA 形式の表現（BASSAN）から作るバイトコードを動かす register virtual machine（OBVM）と従来型の JIT compiler を備えた、Rust 製の言語処理系フレームワークである。

新しい実行方式を発明するのではなく、SSA、register VM、JIT compilation といった既存の技術を素直に組み合わせ、現代の環境でゼロから言語処理系を構築する。

最初の対象言語として Ruby を採用する。

## 2. プロジェクト構成・名称

| 名称 | 正式名称 | 役割 |
|---|---|---|
| JISSAN | JIT Interpreter with Static Single Assignment and Native compilation | 言語処理系フレームワーク |
| BASSAN | Block-Argument Static Single Assignment Notation | プログラムの正準の表現。block argument 形式の SSA の IR（実行はしない） |
| OBASSAN | Ordered Bytecode Allocated from Static Single Assignment Notation | BASSAN から作るバイトコード。OBVM が動かす（`code.rs`、`--dump-code`） |
| OBVM | OBASSAN Virtual Machine | OBASSAN を動かすインタプリタ（`vm.rs`。user 2026-12-25「OBVM がいいな」）。JIT の作る機械語は含まない（フレームとヒープは共有する） |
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
- インタプリタ（OBVM）は、SSA form から作る OBASSAN を動かす register VM とする。
- 従来型の JIT compiler を実装する。
- Precise Moving GC を当初からサポートする。
- JIT backend は自前で持つ（2026-12-22 に決定。それまでは「限定しない」。8.3）。
- 実装の複雑化を避け、まず素直な処理系を構築する。

この文書は最初に全体の設計として書き、決まったことを後から書き込んでいる。5〜7 章の「当初」「初期実装」は最初の設計で、いまの姿は各章の「実装の現状」と、そこから指す文書にある。

## 4. 全体アーキテクチャ

    Ruby source
        |
        v
    prism AST
        |
        | AST-to-BASSAN compiler (crates/garuby/src/compile.rs)
        v
    BASSAN（SSA の IR、crates/bassan）
        |
        +-----------------------------+
        | lower (code.rs)             | build (jit/build.rs)、--jit のとき
        v                             v
    OBASSAN（バイトコード）        KASSAN（HIR: guard・型つき演算・snapshot）
        |                             |   pass (jit/opt/): 型・再定義 guard・定数・不要コード・Float の表現
        v                             v
    OBVM（インタプリタ、vm.rs）    TOSSAN（LIR、crates/jissan）
                                      |   レジスタ割り当て、x86-64 の emitter
                                      v
                                   機械語

    Runtime / Object model / GC (crates/garuby)

garuby が Ruby の意味論、オブジェクトモデル、ランタイム、AST から BASSAN への変換を提供する。

crate の分け方: `crates/bassan` は BASSAN の表現・builder・検証器、`crates/jissan` は JIT の後半（TOSSAN から機械語まで。Ruby を知らない）、`crates/garuby` は残り全部（インタプリタ、JIT の前半、ヒープと GC、組み込みクラス）。

名前（user 2026-12-25）: それまで BASSAN は「Bytecode As Static Single Assignment Notation」、`lower` の出力は「線形のコード」と呼んでいた。BASSAN は実行しないのでバイトコードではなく（user「しかし　bassan はバイトコードじゃないじゃんね」）、バイトコードの側に OBASSAN の名前を付け、BASSAN の B を実際の形（block argument）に替えた。OBASSAN と KASSAN は、どちらも BASSAN から作る。文書に残る「線形コード」は OBASSAN のこと。

## 5. BASSAN: block argument 形式の SSA

### 5.1 基本構造

BASSAN は SSA form による IR である。インタプリタは、これから作る OBASSAN（register-based bytecode）を動かす。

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

実装の現状: 値と register の対応は 6.6 のレジスタ割り当てで決める。下の「SSA value ID をそのまま」は 2026-12-10 までの形。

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

実装の現状: control frame の列（`Ctx::frames`）と register の列（`Ctx::regs`）を context（main と Fiber）ごとに持つ。どちらも固定容量で、伸ばすときに動かさない（JIT のコードが先頭のアドレスを持てるように）。docs/frames.md 6、docs/jit.md 3.2。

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

6. **変数は object を持ち続ける**（io-2、2026-12-25）: 名前のある local の値は、その変数に代入し直すか frame が終わるまで、register をほかの値に貸さない（`named_stay`）。CRuby と同じく、`lock = File.open("l"); lock.flock(...)` の後で `lock` を使わなくても、GC が file を閉じない（C 拡張の object・WeakMap も同じ）。どの変数がどこで何になるかは builder が記録し（`Func::assigns`）、`held.rs` がそこから各点で変数が持つ値を求める。誰も読まない合流の parameter（`lock = c ? a : b`）と、変数が持っている間に書き直される値（loop の中の `prev = cur`）には、`Func::clears` で書く値を足す。検査は `GARUBY_CHECK_LOCALS=1`（locals.rs、docs/gc.md）: 解析を使わない別の表に代入を書き、GC の前に frame の register と突き合わせる（関門の rbcheck・gcmodes・mt-stress・fuzz）。組み込みの Ruby コードの変数は対象にしない（解析が起動のたびにかかる）。機械語の側は docs/jit.md 4.2。費用（命令数、`--jit`）は register が 1 つ増える fib +2.5 %・tak +2.3 %、ほかは +0.5 % 以内、時間（sp4）は fib +5.9 %・tak +2.5 %・binary_trees +1.4 %。却下した案（型が分かるものを外す、など）と数字は `~/ruby/src/trials/2026-12-25-garuby-local-lifetime/`。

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

実装の現状: まだ無い。frame は積むときに nil で埋め、register を全部走査する。JIT のコードの frame だけは、埋めずに済ませる案が docs/jit-opt.md 4.7（O8）にある。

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

実装の現状: 組み込みのメソッドは引数を register の位置（`Args`）で受け取り、割り当てや Ruby の呼び出しの後で読み直す。守れているかは `GARUBY_GC_STRESS`・検査 build・`tools/gc_audit.rb` で見る（docs/gc.md）。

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

2026-12-22 から実装した。`--jit` のときだけ動く（既定は切）。詳しい設計と「できたもの」の記録は docs/jit.md、最適化は docs/jit-opt.md、インライン化は docs/jit-inline.md、ほかの処理系の調査は docs/jit-survey.md。ここには決めたことだけを書く。

### 8.1 基本方針

- メソッド（とブロック）を単位に、呼ばれた回数かループの回数がしきい値（既定 30）に達したらコンパイルする。走っているループは途中から機械語に入る（OSR）。
- 最初の段で、どの関数もコンパイルできる形にした: 特殊化しない命令は、インタプリタのその命令の関数を呼ぶ（KASSAN の `Interp`）。そこから、よく通る命令を順に機械語へ展開してきた。
- 型は、インタプリタが集めた inline cache と型の記録から推測し、guard で確かめる。

### 8.2 IR の階層

BASSAN → KASSAN（HIR）→ TOSSAN（LIR）→ 機械語の 3 段。

- KASSAN は BASSAN と同じ枠組み（block parameter つきの SSA、検証器、liveness）に別の命令の組を載せたもの（`bassan::Func<Kassan>`）。guard、型つきの演算、インタプリタの状態を表す snapshot を持つ。最適化はここで行う。
- TOSSAN は機械語のすぐ上の SSA。整数と浮動小数点のレジスタの値、load / store、呼び出し、side exit。
- BASSAN から直接 TOSSAN にしない理由と、命令の一覧は docs/jit.md 2 章。

### 8.3 Native code backend

自前の x86-64（`crates/jissan`: 線形走査のレジスタ割り当て、アセンブラ、実行可能メモリ、書き換え）。2026-12-22 に user が了承（「いいよ」）。

検討した候補は Cranelift・LLVM・MIR・SLJIT・自前。Cranelift にしなかった主な理由は、できたコードを後から書き換えられないこと（再定義のときに guard を無効にする patch point に要る）。比較の表は docs/jit.md 2.4。arm64 は TOSSAN の下にもう 1 つ emitter を書く（まだ）。

### 8.4 最適化

入っているもの: 型の伝播と guard の除去、再定義の検査を patch point に、定数の畳み込み、不要コードの除去、Float を箱に入れない（ループをまたぐ分、整数との混合も）、instance variable・配列・捕まえた変数の読み書きと割り当ての展開、`Math.sqrt` などを命令に、機械語どうしの直接の呼び出し（`yield`、Symbol の `send` も）。

小さいメソッドのインライン化（docs/jit-inline.md）も入っている。これから: ブロックのインライン化、同じ object の検査と読みの使い回し、割り当ての除去、ループの外への移動、値の置き場とレジスタ割り当ての改良。層ごとの一覧と効果、候補の展望は docs/optimizations.md、束の順番と見込みは docs/jit-opt.md 5 章。

## 9. Deoptimization

9.1 の side exit を採った。

### 9.1 明示的な side exit

guard が外れたら、その場所の snapshot（resume する pc と、register ごとの値の在りか）に従って VM register へ値を書き、インタプリタがその frame の続きを実行する。

- 出口は小さい stub と、値の在りかを並べたデータ。値を書くのは共通の 1 つの関数（`Vm::jit_exit`、docs/jit.md 5.4）。
- 箱に入れていない Float は、出口で Float に戻す（docs/jit-opt.md 8）。
- 同じ出口が何度も使われたら、その間に見た型でコンパイルし直す。3 回作ってだめならインタプリタに任せる。
- インライン化した呼び出しの出口は、複数の frame を作り直す（docs/jit-inline.md）。

### 9.2 Stack map による復元

採らなかった。GC の root は VM register にあるので（10 章）、deopt のためだけに stack map を持つ理由が無い。

## 10. JIT Code と Moving GC

**呼び出し（GC が起きうる所）をまたぐ値は、必ず VM register に置く。** 機械語のレジスタや native のスタックには、呼び出しをまたいで heap の参照を残さない。collector は VM register だけを走査し、書き換える。呼び出しの後は VM register から読み直す。

- stack map は無い。インタプリタと同じ決まり（docs/gc.md）がそのまま JIT の決まりになる。
- 機械語に object のアドレスは書かない。class と shape は番号で比べる（docs/jit.md 5.14）。
- TOSSAN の検証器は、object から取り出したアドレスが呼び出しをまたいで生きていたら拒否する。
- 割り当ての速い経路は機械語の中で済ませ、領域が足りないときだけインタプリタの命令を呼ぶ（docs/jit.md 5.15）。
- 代償は、呼び出しをまたぐ値の store と load。整数や Float と分かっている値はレジスタに残せる余地がある（docs/jit-opt.md 4.7）。

Cranelift の stack map（GC の前に spill して後で reload）も同じ形に行き着くので、比べる対象にはならなかった。

## 11. JIT Calling Convention

11.1 の native call / return を採った（2026-12-22 user「基本は call/ret で」）。VM continuation（frame と continuation を自前で回し、jump で移る）は採らなかった。

- 機械語どうしは `call` / `ret`。引数は呼ばれる側の VM register に直接書く。control frame の記録は、呼び出しごとに 1 語だけ書き、残りは要るとき（GC・例外・backtrace・`binding`）に埋める（docs/jit.md 5.7）。
- 例外・`break`・遠い `return` は、戻り値の特別な印で 1 段ずつ伝える（docs/jit.md 3.4）。
- 機械語からインタプリタへは、入れ子の `Vm::run` で入る。出口で抜けた frame は、その `run` が終わらせて、元の機械語へ値を返す。
- `perf` で関数の名前が見える（`GARUBY_JIT_PERF_MAP=1`）。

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

どれも実装済み。それぞれの記録: 捕まえた変数と環境・`binding`・`eval` は docs/eval.md、例外・`ensure`・非局所脱出・Fiber・backtrace は docs/frames.md、inline cache は docs/ivar.md と docs/jit.md 5.6、object identity は docs/gc.md。

## 13. 実装ロードマップ

### Phase 1: BASSAN

状態（2026-12-24）: 済み。

- SSA IR のデータ構造
- Basic block と block parameter
- Instruction definition
- IR builder
- SSA verifier
- Disassembler
- SSA liveness analysis の基盤

### Phase 2: JISSAN Interpreter

状態（2026-12-24）: 済み。

- Register-based interpreter
- Register frame stack
- Control frame
- メソッド呼び出し・復帰
- Block parameter の parallel copy
- GC safepoint と root enumeration

### Phase 3: garuby

状態（2026-12-24）: 済み（組み込みの範囲は広げながら。Optcarrot は 2026-11-27 から動く）。

- Ruby runtime
- Object model
- Precise Moving GC
- AST-to-BASSAN compiler
- Ruby の基本的な言語機能
- 既存 Ruby プログラムの実行

最初の実用的なマイルストーンとして、JIT なしで Optcarrot を実行できることを目指す。

### Phase 4: Baseline JIT

状態（2026-12-24）: 済み（2026-12-22）。

- Native code backend の選定
- BASSAN instruction lowering
- Runtime helper call
- Interpreter / JIT bridge
- Moving GC 対応
- 基本的な side exit

### Phase 5: Optimizing JIT

状態（2026-12-24）: 途中（インライン化から先が残り。docs/jit-opt.md 5 章）。

- Type profiling
- Speculative specialization
- Unboxing
- Deoptimization
- Method inlining
- SSA optimization
- Calling convention の最適化

### Phase 6: Performance Engineering

状態（2026-12-24）: 途中（register allocation は済み。root map は未着手）。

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

最初に未決定としたもののうち、backend・low-level IR・calling convention・deopt の記録・JIT での moving GC は 8〜11 章のとおり決まった。命令セットは docs/bassan.html、GC は自前（7.1）、例外・環境・Fiber は 12 章のとおり。

残っているもの:

- liveness-based root map（7.3）と、JIT で値を VM register に書くのを減らす範囲
- 世代別 GC を入れるか（docs/heap2.md の H3。要るベンチが出てから）
- 捨てた機械語の回収（いまは解放しない。docs/jit.md 4.7）
- `--jit` を既定で入れるか
- arm64
- per-String の encoding と、本物の Regexp engine
- BASSAN を file に保存する形（要るかどうかから）

## 16. キャッチコピー

**garuby — Grand Ancestor Ruby**

A new Ruby implementation built on old, proven technologies.

Powered by JISSAN, BASSAN, KASSAN and TOSSAN.

