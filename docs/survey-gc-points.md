<!-- 2026-11-26: survey by a Claude subagent (web search + primary sources). 【確認】 checked in a primary source, 【記憶】 from memory, 【推測】 inference.  Page: ~/ruby/src/trials/2026-11-26-gc-point-survey/, https://claude.ai/artifact/V1EWuPN65BuLSoVd6B9YQg -->

**2026-11-26 の調べの記録。** ここから決めたことと、いまの姿は docs/gc.md。

# 割り当て時に GC するか、safepoint まで遅らせるか: 言語処理系の調査

## 結論

- **moving GC を持つ主要な処理系の多くは、割り当てでその場で GC します。** HotSpot、CoreCLR、V8、SpiderMonkey、OCaml、PyPy、CRuby がそうです。その代わり native code に root 登録を課し、JIT code には「割り当ての slow path は GC point で、stack map 付き」という扱いをしています。
- **「割り当てでは GC しない」を設計の柱にしている precise moving の処理系は BEAM と Chez Scheme です。** Rust の gc-arena も同じ方針ですが、こちらは non-moving です。BEAM は収まらない割り当てを heap fragment に逃がし、GC を `test_heap` と BIF 復帰後まで遅らせます。Chez は割り当てで collect-request 割り込みを立て、非 leaf call ごとに減る event counter の点検で処理します。
- **CPython 3.12、Lua 5.4、JSC の `DeferGC` も「割り当てでは予約だけ、実行は後」型です。** ただしどれも non-moving なので、理由は moving 安全ではありません。live 範囲の確定、再入の回避、初期化が終わるまでの保護です。
- **moving GC と「遅延」の組み合わせの多くは、遅らせるのは major/incremental な仕事や非同期 callback だけです。** nursery が満杯になったときの minor GC は割り当てでその場に走ります（SpiderMonkey、OCaml、PyPy、V8）。

凡例: 【確認】今回一次資料で確かめた、【記憶】資料を開かず記憶に頼った、【推測】私の推論。

## 要約表

| 処理系 | GC は moving か | 割り当てがその場で GC するか | JIT の slow path | GC を遅らせる・禁止する仕組み | 主な根拠 |
|---|---|---|---|---|---|
| CRuby | 通常は non-moving。compaction は保守的に参照された object を pin【記憶】 | する: `newobj_slowpath`→`garbage_collect`、`heap_prepare`→`gc_start`【確認】 | YJIT は `jit_prepare_call_with_gc` で SP/PC を保存してから C を呼ぶ【確認】 | `GC.disable`（`dont_gc`）【確認】 | gc/default/default.c, yjit/src/codegen.rs |
| mruby | non-moving【確認】 | する: `mrb_obj_alloc_core` が `mrb_incremental_gc` や `mrb_full_gc` を呼ぶ【確認】 | JIT なし | `gc->disabled`、`iterating`。C の local は GC arena で守る【確認】 | src/gc.c |
| Lua 5.4 | non-moving | 平常時はしない: `luaC_newobj` は GC を呼ばない。`checkGC` は NEWTABLE/CONCAT/CLOSURE と API の後だけ。例外は malloc 失敗時の emergency full GC【確認】 | JIT なし | `gcstopem` で emergency GC を止める【確認】 | lvm.c, lgc.h, lgc.c, lmem.c |
| LuaJIT | non-moving | しない: `lj_gc_check` は明示した呼び出し点だけ【確認】 | trace 先頭と LOOP に guard として GC check【確認】 | — | lj_gc.h, lj_asm.c |
| CPython ≥3.12 | non-moving | しない: 割り当ては `_Py_ScheduleGC` で eval breaker の bit を立てるだけ【確認】 | （JIT は対象外） | `gc.disable`、`PyErr_CheckSignals` が GC の機会になる【確認】 | Python/gc.c, What's New 3.12 |
| PyPy/RPython | moving（nursery から old へ 1 回だけ）【確認】 | する: GC malloc は "might collect"。root は shadowstack【確認】 | `CALL_MALLOC_NURSERY` の slow path。jitframe と `jf_gcmap` で ref を記録【確認・断片】 | `@rgc.no_collect`、`_gctransformer_hint_cannot_collect_`【確認】 | RPython GC docs, rgc.py |
| V8 | moving | する: runtime の割り当てが失敗すると `CollectGarbage` を直接呼ぶ【確認】 | 割り当ては runtime 呼び出しで、safepoint table を持つ【記憶】 | `DisallowGarbageCollection`（debug assert）、gcmole【確認】 | heap-allocator.cc, assert-scope.h |
| SpiderMonkey | moving（nursery、compacting） | `CanGC` なら nursery 満杯で minor GC をその場で行う。major GC は `requestMajorGC` で割り込みを立て、次の CanGC 割り当てか割り込み点で実行【確認】 | inline の nursery 割り当てと callVM。Ion は safepoint に GC register を記録【記憶】 | `AllowGC::NoGC` は nullptr を返し、呼び出し側が CanGC で再試行【確認】。`AutoAssertNoGC`、hazard analysis【確認・一部】 | gc/Allocator.cpp, GC.cpp |
| JavaScriptCore | non-moving（Riptide）【確認】 | する: slow path が `collectIfNecessaryOrDefer`【確認】 | stack は保守的走査なので JIT は root 不要【確認】 | `DeferGC`（scope を抜けるときに GC）、`DeferGCForAWhile`（抜けても GC しない）、`AssertNoGC`【確認】 | DeferGCInlines.h, HeapInlines.h, Heap.cpp |
| HotSpot | moving | する: "Allocation of an oop can always invoke a safepoint"。G1 は VM op を VMThread が safepoint で実行【確認】 | C2 の slow path は `OptoRuntime::new_instance_C`。結果の oop は TLS で返す【確認】。参照は spill して oop map に記録【記憶】 | `NoSafepointVerifier`、GCLocker（JNI critical）【記憶】 | memAllocator.cpp, runtime.cpp |
| CoreCLR | moving | する: "Any time a new object is allocated, a GC may occur"【確認】 | GC info に register と stack を記録。partially/fully interruptible【確認】 | GC_NOTRIGGER 契約、GC_FORBID、`GCPROTECT_BEGIN`【確認】 | clr-code-guide.md, botr |
| Go | heap は non-moving。stack は copy で動く【記憶】 | する: `mallocgc` が `gcStart` と GC assist を呼ぶ【確認】 | 非同期 preemption では最内 frame を保守的に走査【確認】 | `acquirem`（`mp.mallocing`）【確認】 | malloc.go, proposal 24543 |
| OCaml | minor は moving | する: C からの割り当てでも minor GC をその場で行う。遅らせるのは signal や finaliser などの callback だけ【確認】 | `caml_call_gc` が全 register を `gc_regs` に保存。frame descriptor【確認】 | 5.x は loop と関数入口に poll を挿入（polling.ml）【確認】 | minor_gc.c, amd64.S, manual |
| BEAM | moving（copying 世代別）【確認】 | しない: `test_heap`/`allocate` 命令で Live 数を渡す。BIF は heap fragment に割り当て、GC は後で【確認】 | JIT も同じ命令体系（BeamAsm）【記憶】 | 遅延が基本設計 | GarbageCollection.md, erl_gc.c |
| Chez Scheme | moving（copying 世代別）【記憶】 | しない: collect-request 割り込みを立てるだけで、非 leaf call ごとに減る counter の点検で処理【確認】 | （native compiler） | `critical-section`、`disable-interrupts`、`collect-request-handler`【確認】 | CSUG smgmt |
| gc-arena（Rust） | non-moving【確認】 | しない: collect は `mutate` の外だけ【確認】 | — | 設計そのもの | README |
| GraalVM/Truffle | — | 今回は資料を確認できず。`@Uninterruptible` があることは記憶【記憶】 | — | — | （確認できず） |

## 処理系ごとの根拠

### CRuby（+YJIT）
- **割り当て**【確認】: `rb_gc_impl_new_obj` は `during_gc` でも `ruby_gc_stressful` でもない場合だけ fast path を通る。
  - `newobj_slowpath` は `garbage_collect(objspace, GPR_FLAG_NEWOBJ)` を呼ぶ。
  - `heap_prepare` は `gc_continue` と `gc_start(objspace, GPR_FLAG_NEWOBJ)` を呼ぶ。
  - `newobj_refill` は incremental marking 中に `gc_continue` を呼ぶ。
  - 割り当ては incremental な仕事を進め、新しい GC も始めます。
- **JIT**【確認】: YJIT の `jit_prepare_call_with_gc` の doc は "Should be used before calling a routine that could: allocate (GC)…" で、`gen_save_sp` には "protect objects from GC" という comment があります。VM stack 上の値は SP を保存して GC に見せます。
- **【記憶】** machine stack は保守的に走査され、compaction では stack から参照された object を pin します。C/JIT が register に VALUE を持ったまま割り当てられるのは、この保守的走査と pin のおかげです。precise な Cheney GC ではこの逃げ道は使えません。
- **抑止**: `GC.disable` / `dont_gc`【確認】。

### mruby【確認】
- `mrb_obj_alloc_core` の流れ:
  - `gc_debt > 0` なら `mrb_incremental_gc` を呼ぶ。
  - free slot が無ければ `mrb_full_gc` を呼ぶ。
  - それでも空なら `add_heap` で heap を足す。
  - malloc 側でも `mrb_realloc_simple` が `malloc_threshold` を超えると incremental GC を呼ぶ。
- GC は non-moving の tri-color mark&sweep。C の local は GC arena（`mrb_gc_protect` など）で生かします。ただし非 moving なので「生かす」だけで、移動後の更新は不要です。

### Lua 5.4【確認】
- `luaC_newobjdt` は object をつなぐだけで GC を呼びません。
- `checkGC(L,c)` は `luaC_condGC(L, (savepc(L), L->top.p = (c)), updatetrap(ci))` です。comment は "'c' is the limit of live values in the stack" で、**GC の前に live register の上限を確定させる**ための点です。
- lvm.c で `checkGC` を置いているのは OP_NEWTABLE、OP_CONCAT、OP_CLOSURE だけです。
- 割り当て時に GC するのは `lmem.c` の `tryagain` だけです（malloc 失敗時の `luaC_fullgc(L,1)`。条件は `cantryagain` = `completestate && !gcstopem`）。
- **伸びの上限**: `GCdebt` が正になった後、最初の明示点で `luaC_step` が走ります。間隔は「割り当てを伴う命令 1 個分」なので伸びは小さい【推測】。
- Lua は「割り当て = 予約、点検は割り当てる命令の直後」という型の明確な例です。ただし non-moving です。

### LuaJIT【確認・一部】
- `lj_gc_check(L)` は `gc.total >= gc.threshold` なら `lj_gc_step` を呼ぶ macro で、`lj_mem_new` からは呼ばれません。
- JIT では、割り当て命令（`asm_snew`、`asm_tnew`、`asm_tdup`）が `gcsteps` を数えます。`asm_gc_check` は LOOP と trace 先頭に guard として置かれ、snapshot を用意してから呼ばれます。
- trace 中に新しく割り当てた値が GC にどう見えるかの細部は確認できていません。non-moving なので register の値が動く問題はありません。

### CPython 3.12 以降【確認】
- `_PyObject_GC_Link` は `generations[0].count++` し、閾値を超えたら `_Py_ScheduleGC` で `_PY_GC_SCHEDULED_BIT` を立てるだけです。実際の GC は `_Py_RunGC` が eval breaker から呼びます。
- What's New 3.12: "The Garbage Collector now runs only on the eval breaker mechanism of the Python bytecode evaluation loop instead of object allocations. The GC can also run when PyErr_CheckSignals() is called so C extensions that need to run for a long time … have a chance to execute the GC periodically." (gh-97922)
- 変更の理由は issue 本文を取れず未確認です。【推測】割り当ての途中で GC が走り、finalizer や `__del__`、weakref callback から任意の Python code が再入する問題の回避だと思います。refcount と non-moving なので、移動の安全は理由ではありません。
- **伸びの上限**: 次の eval breaker 点検まで。長く走る C 拡張では `PyErr_CheckSignals` を呼ばない限り上限がありません。

### PyPy / RPython【確認・一部】
- GC は moving で、"objects may only move once (from the nursery to the old stage)"。root は shadowstack で、"An operation might collect if it is a GC allocation, a call to a function that might collect…"。`CollectAnalyzer` が call graph 上で「collect しうるか」を計算します。
- 禁止の手段は `@rgc.no_collect`（`_gc_no_collect_` を付ける）と `_gctransformer_hint_cannot_collect_` です。
- JIT は jitframe を heap に置き、`jf_gcmap` が ref の入った slot を示します。malloc slow path のために frame に register 退避領域があります（commit log より）。現行の x86 backend の退避手順そのものは未確認です。

### V8
- **【確認】** `HeapAllocator::AllocateRawSlowPath` から `RetryCustomAllocate*` を経て `CollectGarbageAndRetryAllocation` に進み、main thread では `heap_->CollectGarbage` を直接呼びます。最後の手段は `CollectAllAvailableGarbage` です。
- **【確認】** `DisallowGarbageCollection` の comment は "Scope to document where we do not expect garbage collections. It differs from DisallowHeapAllocation by also forbidding safepoints." で、debug build 専用の assert です。静的解析の gcmole もあります。
- **【記憶】** runtime の C++ は `Handle`/`HandleScope` で root します。生成 code は inline bump 割り当てで、slow path は builtin/runtime 呼び出しになり、その呼び出し点が safepoint table を持ちます。Turbofan では call をまたぐ値を spill し、safepoint table に tagged stack slot を記録します。register bitmask の欄もあるので register を全く記録しないとは言い切れません。

### SpiderMonkey【確認・一部】
- `NewCell<T, AllowGC allowGC = CanGC>` が割り当ての入口です。
- `RetryNurseryAlloc` は nursery が満杯なら `cx->runtime()->gc.minorGC(reason)` をその場で呼びます。comment によれば、NoGC の割り当てが失敗した場合は nullptr を返し、呼び出し側が CanGC で再試行します。
- tenured 割り当ての `CanGC` 経路では `MajorGCIfRequested`（割り込みが立っていれば `gcIfRequested`）を呼びます。
- 割り当て後の `maybeTriggerGCAfterAlloc` から `triggerZoneGC`、`requestMajorGC` と進み、`requestInterrupt(InterruptReason::MajorGC)` を立てるだけです。**major GC は予約され、次の CanGC 割り当てか割り込み点で実行されます。** 理由を述べた comment は無く、これは code からの推論です。
- hazard analysis の文書は "the object pointed to by ed.obj is moved…"、つまり moving なので、root していない pointer を GC 可能な call をまたいで持てば bug になる、と説明しています。
- **【記憶】** JIT は inline の nursery 割り当て → OOL の callVM という形です。Ion の `LSafepoint` は GC 対象の register（gcRegs）と slot を記録し、callVM で live register を push します。

### JavaScriptCore【確認】
- `LocalAllocator::allocateSlowCase(…, GCDeferralContext*, …)` が `heap.collectIfNecessaryOrDefer(deferralContext)` を呼びます。
- `collectIfNecessaryOrDefer` は、deferral context があれば flag を立て、`DeferGC` 中なら `m_didDeferGCWork` を立て、どちらでもなければ `collectAsync()` と `stopIfNecessary()` を呼びます。
- `~DeferGC` は `decrementDeferralDepthAndGCIfNeeded` を呼び、溜めていた GC をその場で実行します。`~DeferGCForAWhile` は depth を減らすだけで GC しません。
- Riptide は "Our collector does not move objects" で、stack を保守的に走査します（"all of the C++, assembly, and JIT … code … can store heap pointers in local variables without any hassles"）。
- したがって `DeferGC` の目的は moving 安全ではなく、初期化前の cell を GC に見せないことや再入の回避です【推測】。

### HotSpot【確認・一部】
- memAllocator.cpp の comment: "Allocation of an oop can always invoke a safepoint."。
- G1 の `attempt_allocation_slow` → `do_collection_pause` では、collection は VM operation として VMThread が safepoint で実行します（`satisfy_failed_allocation` に `assert_at_safepoint_on_vm_thread`）。
- C2 の slow path `OptoRuntime::new_instance_C` には "we can block on exit from this routine and a GC can trash the oop in C's return register… fetch the oop from TLS after any possible GC" という comment があります。戻り値の register さえ GC をまたいで信用しない作りです。
- **【記憶】** VM 内の C++ は `Handle`/`HandleMark` で root します。C2 は call 点で全 register を caller-saved として扱って spill し、oop map は stack slot を記録します。抑止は `NoSafepointVerifier`（debug）と GCLocker（JNI critical）です。

### CoreCLR【確認】
- clr-code-guide: "Any time a new object is allocated, a GC may occur." と "You must explicitly tell the GC about them"（`GCPROTECT_BEGIN`）。
- 契約は GC_TRIGGERS / GC_NOTRIGGER です。GC_NOTRIGGER の関数は managed memory を割り当てられません。GC_FORBID は "no GC will occur on any thread" を保証します。
- cooperative mode では "a GC will only occur when your thread triggers an object allocation" です。
- botr: allocation context を使い切ると `try_allocate_more_space` が `GarbageCollectGeneration` を呼びます。
- JIT code は partially interruptible（call 点と GC poll だけ、return address を hijack）か fully interruptible（全命令が safe point）で、GC info が register と stack の live 参照を記述します。

### Go【確認・一部】
- `mallocgc` は `deductAssistCredit`（GC assist）を行い、`gcTrigger{kind: gcTriggerHeap}.test()` なら `gcStart` を呼びます。冒頭で `acquirem` し、comment は "Set mp.mallocing to keep from being preempted by GC" です。
- 非同期 preemption の proposal は "conservative GC techniques to find pointers in the inner-most stack frame" を採りました。
- **【記憶】** heap は non-moving ですが stack は copy で動きます。stack の移動は関数入口の morestack 点検（と GC 時の縮小）でだけ起きます。「動かすのは決まった点だけ」の一例です。

### OCaml【確認】
- `caml_alloc_small_dispatch`: "In the case of allocations performed from OCaml, execute asynchronous callbacks" / "from C, only perform non-delayable actions"。minor heap が足りなければ `caml_poll_gc_work` を呼びます。**minor GC（moving）は C からの割り当てでもその場で走り、遅らせるのは callback だけです。**
- manual: "The next allocation can trigger a garbage collection"（CAMLparam/CAMLlocal の規則）。4.10 以降は "allocation functions are guaranteed not to run any OCaml code … delayed to a later safe point"。
- native code は `young_ptr` を減らして `young_limit` と比較し、超えたら `caml_call_gc` に飛びます。`SAVE_ALL_REGS` が全 register を `gc_regs` bucket に保存してから `caml_garbage_collection` を呼びます。frame descriptor と合わせて **register 上の値も GC が見て更新します（spill 不要の方式）**。GC が保存値を書き換えることは asm 中の記述からは確認できず、ここは推測です。
- 5.x の `asmcomp/polling.ml` は loop と関数入口に Poll を挿入し、割り当てを含む loop には挿入しません。割り当ては poll を兼ねます。

### Erlang BEAM【確認】
- GarbageCollection.md: "Erlang has a copying semi-space garbage collector"。GC は "may happen immediately in the test_heap instruction, or it can be delayed until a later time"。`binary_to_term/1` などの BIF は "create a heap-fragment for the term and then schedule a garbage collection for later"。
- `erts_garbage_collect(Process*, Uint need, Eterm* objv, int nobj)` は live な X register を `objv/nobj` で root として渡します。BIF の後は `erts_gc_after_bif_call_lhf` を呼びます。
- 命令は `test_heap Need Live` や `allocate_heap … Live` の形で、generators.tab に `/* Live */` があります。
- **伸びの上限**: heap fragment は次の GC 点まで溜まります。process ごとの heap なので影響は局所的です【推測】。

### Chez Scheme【確認】
- collect-request 割り込みは "occurs after approximately n bytes of storage have been allocated"（collect-trip-bytes）。"the storage manager determines whether to request a collection only once per large chunk allocated"。
- 割り込みの counter は "decremented approximately once for each call to a nonleaf procedure" で、0 になると要求を処理します。
- "some time may elapse between when a collection is requested … and when the collect request is honored, especially if interrupts are temporarily disabled"。`critical-section` は割り込みごと GC を止めます。
- **伸びの上限**: およそ collect-trip-bytes に「次の非 leaf call まで」の割り当てを足した分。割り込みを禁止している間は無制限です。

### gc-arena（Rust）【確認】
- "Either Arena::mutate is executing or Arena::collect is executing, but never both"。pointer は `'gc` lifetime で branding されます。
- 欠点として "Arena::mutate must return for collection to be performed" を挙げ、rooted `Gc` で補えるとしています。non-moving です。Ruffle の ActionScript VM が使っています。

### GraalVM/Truffle
今回は一次資料を確認できなかったので、表からも主張を外しました。Truffle 言語は HotSpot や Native Image の safepoint と GC にそのまま乗ります（Native Image には `@Uninterruptible` がある）【記憶】。

### 論文
- Agesen, *GC Points in a Threaded Environment*, Sun Labs TR-98-70 (1998)。thread を GC point まで進める手段として polling と code patching を比較しています。要旨しか読めていません。
- *Stop and Go: Understanding Yieldpoint Behavior*, ISMM 2015。Java では yieldpoint が毎秒約 1 億回実行され、実際に taken になるのは約 1/20000 と報告しています。著者名は検索結果で確認できませんでした（記憶では Lin・Blackburn ほか）。
- 「割り当てでは GC せず safepoint に回す」こと自体を正面から論じた論文は見つけられていません。

## まとめ: 遅らせているのは誰で、なぜか

**明示した点まで遅らせている処理系（事実）**
- moving で、割り当て全般を遅らせる: BEAM、Chez。
- non-moving で遅らせる: CPython 3.12、Lua 5.4（emergency を除く）、LuaJIT、gc-arena。
- 一部だけ遅らせる: SpiderMonkey の major GC、JSC の `DeferGC` scope、OCaml の callback。

**遅らせる理由（資料で見えたものと推測）**
1. **live 範囲を確定させるため**: Lua の `L->top = c`、BEAM の `Live`。interpreter が GC の直前に「どの register が生きているか」を宣言します。SSA register VM でも同じ需要があります【推測】。
2. **割り当て中の再入を避けるため**: CPython、OCaml の callback 遅延【推測を含む】。
3. **native code の root 負担を消すため**: BEAM の BIF と gc-arena。後者は README に明記されています。

**遅らせない処理系の払っている代価**
- 一律の root API: Handle、GCPROTECT、CAMLparam、Rooted と hazard analysis。
- 割り当て slow path を GC point にする stack map や gc_regs。
- 保守的走査（CRuby、JSC、Go の最内 frame）。
- moving の主要 JIT（HotSpot、V8、SpiderMonkey、CoreCLR、PyPy、OCaml）は全てこの方式です。

**Rust の SSA VM と Cheney GC への含意（推測）**
- **遅延を選ぶ場合の前例は BEAM と Chez です。** 必要なものは 3 つあります。
  - (a) to-space に入らない割り当ての逃げ先: BEAM の heap fragment のように nursery を chunk で継ぎ足せること。Cheney の from-space を複数 chunk で扱えるようにします。
  - (b) poll 点: 割り当てを含む命令の直後、loop の backedge、call の入口に置きます。OCaml の polling.ml と Chez の event counter が参考になります。
  - (c) 長時間走る builtin（巨大配列の map など）が途中で自発的に safepoint を呼ぶ API。CPython の `PyErr_CheckSignals` に当たります。
- (c) を怠ると、伸びは CPython の C 拡張や Chez の割り込み禁止中と同じく無制限になります。
- **ハイブリッドも考えられます。** SpiderMonkey 型の `NoGC` 割り当て（失敗したら呼び出し側が GC 可能な点で再試行する）を Rust の型で表す方法です。たとえば `&mut` を取る GC 可能 context と、借用中は GC できない no-GC token に分けます。これを使えば、builtin の大半を「割り当てでは GC しない」側に置き、OOM 寸前だけ明示点に戻れます。
- **他の VM と揃うかどうかについて。** 「割り当てで GC する」は JVM、CLR、V8 では標準です。ただしどれも JIT 側に stack map（または OCaml 式の全 register 保存）を持っています。JIT を作る段になれば、どちらを選んでも slow path を GC point にする仕組みはいずれ要ります。違いが出るのは主に **native builtin の書きやすさ** です。

## 出典
- Lua: [lvm.c](https://github.com/lua/lua/blob/v5.4.7/lvm.c)、[lgc.h](https://github.com/lua/lua/blob/v5.4.7/lgc.h)、[lgc.c](https://github.com/lua/lua/blob/v5.4.7/lgc.c)、[lmem.c](https://github.com/lua/lua/blob/v5.4.7/lmem.c)
- CRuby: [gc/default/default.c](https://github.com/ruby/ruby/blob/master/gc/default/default.c)、[yjit/src/codegen.rs](https://github.com/ruby/ruby/blob/master/yjit/src/codegen.rs)
- mruby: [src/gc.c](https://github.com/mruby/mruby/blob/master/src/gc.c)
- CPython: [Python/gc.c](https://github.com/python/cpython/blob/main/Python/gc.c)、[What's New 3.12](https://docs.python.org/3/whatsnew/3.12.html)、[gh-97922 commit](https://www.python.org/pipermail/python-checkins/2022-October/179329.html)
- JSC: [DeferGC.h](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/heap/DeferGC.h)、[DeferGCInlines.h](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/heap/DeferGCInlines.h)、[HeapInlines.h](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/heap/HeapInlines.h)、[LocalAllocator.cpp](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/heap/LocalAllocator.cpp)、[Heap.cpp](https://github.com/WebKit/WebKit/blob/main/Source/JavaScriptCore/heap/Heap.cpp)、[Riptide blog](https://webkit.org/blog/7122/introducing-riptide-webkits-retreating-wavefront-concurrent-garbage-collector/)
- SpiderMonkey: [gc/Allocator.h](https://github.com/mozilla-firefox/firefox/blob/main/js/src/gc/Allocator.h)、[gc/Allocator.cpp](https://github.com/mozilla-firefox/firefox/blob/main/js/src/gc/Allocator.cpp)、[gc/GC.cpp](https://github.com/mozilla-firefox/firefox/blob/main/js/src/gc/GC.cpp)、[Hazard Analysis](https://firefox-source-docs.mozilla.org/js/HazardAnalysis/index.html)
- V8: [heap-allocator.cc](https://github.com/v8/v8/blob/main/src/heap/heap-allocator.cc)、[assert-scope.h](https://github.com/v8/v8/blob/main/src/common/assert-scope.h)、[safepoint-table.h](https://chromium.googlesource.com/v8/v8.git/+/HEAD/src/codegen/safepoint-table.h)
- HotSpot: [memAllocator.cpp](https://github.com/openjdk/jdk/blob/master/src/hotspot/share/gc/shared/memAllocator.cpp)、[g1CollectedHeap.cpp](https://github.com/openjdk/jdk/blob/master/src/hotspot/share/gc/g1/g1CollectedHeap.cpp)、[opto/runtime.cpp](https://github.com/openjdk/jdk/blob/master/src/hotspot/share/opto/runtime.cpp)
- CoreCLR: [clr-code-guide.md](https://github.com/dotnet/runtime/blob/main/docs/coding-guidelines/clr-code-guide.md)、[botr/garbage-collection.md](https://github.com/dotnet/runtime/blob/main/docs/design/coreclr/botr/garbage-collection.md)、[botr/threading.md](https://github.com/dotnet/runtime/blob/main/docs/design/coreclr/botr/threading.md)
- Go: [malloc.go](https://github.com/golang/go/blob/master/src/runtime/malloc.go)、[proposal 24543](https://github.com/golang/proposal/blob/master/design/24543-non-cooperative-preemption.md)
- OCaml: [minor_gc.c](https://github.com/ocaml/ocaml/blob/trunk/runtime/minor_gc.c)、[amd64.S](https://github.com/ocaml/ocaml/blob/trunk/runtime/amd64.S)、[manual intfc](https://ocaml.org/manual/5.3/intfc.html)、[polling.ml](https://sources.debian.org/src/ocaml/5.4.0-3/asmcomp/polling.ml)、[polling_insertion test](https://sources.debian.org/src/ocaml/5.3.0-3/testsuite/tests/asmcomp/polling_insertion.ml)
- BEAM: [GarbageCollection.md](https://github.com/erlang/otp/blob/master/erts/emulator/internal_doc/GarbageCollection.md)、[erl_gc.c](https://github.com/erlang/otp/blob/master/erts/emulator/beam/erl_gc.c)、[generators.tab](https://github.com/erlang/otp/blob/master/erts/emulator/beam/emu/generators.tab)
- Chez: [CSUG 9.5 smgmt](https://cisco.github.io/ChezScheme/csug9.5/smgmt.html)、[CSUG 8 smgmt](https://scheme.com/csug8/smgmt.html)
- LuaJIT: [lj_gc.h](https://github.com/LuaJIT/LuaJIT/blob/v2.1/src/lj_gc.h)、[lj_asm.c](https://github.com/LuaJIT/LuaJIT/blob/v2.1/src/lj_asm.c)
- PyPy: [RPython GC docs](https://rpython.readthedocs.io/en/latest/garbage_collection.html)、[PyPy gc_info](https://doc.pypy.org/en/latest/gc_info.html)、[no_collect commit](https://www.python.org/pipermail/pypy-commit/2015-March/089540.html)、[jitframe-on-heap](https://www.python.org/pipermail/pypy-commit/2013-February/070713.html)、[gcmap.py](https://sources.debian.org/src/pypy3/7.3.20%2Bdfsg-3/rpython/jit/backend/llsupport/gcmap.py)
- gc-arena: [README](https://github.com/kyren/gc-arena)
- 論文: [Agesen TR-98-70](https://www.cs.tufts.edu/~nr/cs257/archive/ole-agesen/gc-points.pdf)、[Stop and Go (ISMM'15)](https://researchportalplus.anu.edu.au/en/publications/stop-and-go-understanding-yieldpoint-behavior/)
