# tren scheduler タスク連鎖サマリ (Task #1 → #17)

bitRAG プロジェクトの「ジョブスケジューラ周辺」で 2026-04-24 に流れた
17 本のタスクを、**前のタスクが何を残し、次のタスクが何を解いたか** という
思考の連鎖で 1 本につないだ記録です。各セクションは

> 観測 → 思考 → 決定 → 成果 → 次に残った課題

の順で書いています。`#N` は project task ref、`MERGED` 以外は状態を併記。

---

## 連鎖の俯瞰図

```
#1 (tren 初実装)
 ├─ #2  自動終了
 ├─ #3  README 整備 ──┬─ #5 stale 回収 ─── #8 自動 GC ─── #12 (PENDING)
 │                    │                    │           ╲
 │                    │                    │            #13 (PENDING)
 │                    ├─ #6 旧アーティファクト掃除
 │                    └─ #7 スモーク統合テスト ── #9 qsub 暗黙 qwait
 │                                                   ├─ #16 (PROPOSED)
 │                                                   └─ #17 (PROPOSED)
 └─ #4  自動テスト追加 (CANCELLED — #7 に吸収)

#10 E225 compact-sig sweep の summary.md (tren とは独立)

#11 tren を ~/UTILITY/tren へ移設・並行起動 race 修正
 ├─ #14 旧 artifacts/bitrag/scheduler の整理 (PENDING)
 └─ #15 死んでいる bitrag-sched workflow の整理 (PENDING)
```

---

## #1 — tren を「sparse binary tree wrapper」として作り直す  〔MERGED〕

- **観測**: 旧スケジューラは中央デーモン (Unix domain socket `scheduler.sock` /
  `scheduler.serial`) 前提で、複数プロジェクトで同時に走らせるとロックが奪い合いになる。
- **思考**: 「常駐デーモンを 1 個」ではなく「PWD ごとに UDP wrapper が貼り付く」
  構造に倒せば、競合は cwd の中だけに局所化できる。ジョブ ID は二進ヒープ
  (root=1, 子=2N/2N+1) にして bit 操作で親子兄弟を計算する。
- **決定**: `artifacts/bitrag/scheduler/` に Cargo crate として再実装。
  `tren-wrapper`/`qsub`/`qstat`/`qwait`/`qdel`/`qbind`/`qmap`/`qworkdir`/
  `qowner`/`qclone`/`qrun`/`qwait-mark`/`qlog`/`bench_idtree` の 14 バイナリと
  ライブラリ `tren::*` を提供。ノードは `tree/<bit_addr>/` に
  `cmd / state / pid / log / exit_code / deps` を置く。
- **成果**: `qsub echo hello` 一発で `.tren-<uuid>/` が生まれて wrapper が起動する
  PWD-local アーキテクチャが動くところまで到達。
- **次に残った課題**: wrapper が居座り続ける / stale 化したときの掃除方針 / ドキュメント。

## #2 — ジョブが終わるたびに wrapper を自動終了させる  〔MERGED〕

- **観測**: #1 直後の wrapper は `SIGTERM` を受けるまで居座り続ける。
  CI のような「叩いて終わるだけ」のユースケースで goroutine リークに似た状態になる。
- **思考**: ただし「即終了」にすると次の `qsub` がまた wrapper を立て直して
  cold-start コストを払う。**アイドル期間ベース** で消す方が現実的。
- **決定**: `tren-wrapper` に idle-timeout 機構を入れ、最後の活動から一定時間
  リクエストが来なければ自分で QUIT する。
- **成果**: 短命スクリプトでは wrapper が自然消滅するように。
- **次に残った課題**: 強制 kill された wrapper の workdir が残る (= stale 問題、後の #5 へ)。

## #3 — qsub/qstat/qwait の README を書く  〔MERGED〕

- **観測**: bin が 14 個あるのにユーザー向けドキュメントが「1 行コメント」しかない。
- **思考**: README に「アーキテクチャ → bit_addr の意味 → ファイル配置 → 各コマンド
  の最小例 → 落とし穴」の順で並べれば、新規ユーザーが事故らずに済む。
- **決定**: `artifacts/bitrag/scheduler/README.md` を 266 行で新設。`lib.rs`
  冒頭の file-layout コメントもこれに合わせて refresh。
- **成果**: PWD-local アーキテクチャの不変条件が文書として固まった。
- **次に残った課題**: 中身があれば次は **テスト** が要る (= #4/#7)、ディスクに残る `.tren-*` の処理 (= #5)。

## #4 — tren の中核ロジックに自動テストを足す  〔CANCELLED〕

- **観測**: 単体テスト (lib のユニットテスト) のみを想定して切ったタスク。
- **思考**: しかし scheduler の本質は「複数プロセス × UDP × ファイルシステム」で、
  単体テストよりも **統合スモーク** の方が現実の事故を捉える。
- **決定**: タスクごとキャンセルし、目的を **#7 (qsub/qwait の統合スモーク)** に集約。
- **成果**: スコープを誤らずに済んだ (= 何もしなかったが、これは正しい意思決定)。

## #5 — stale `.tren-<uuid>/` ディレクトリの自動回収  〔MERGED〕

- **観測**: `kill -9 tren-wrapper` 後の workdir が消えずに残り、
  次の `qsub` が「死んだ wrapper の port」を読みに行って固まることがあった。
- **思考**: 「pid ファイルの中身に対して `kill(pid, 0)` を投げる」だけで
  alive/stale が判定できる。`find_workdir` を **alive 優先** にすれば、
  同階層に stale が並んでいても新しい submit は健全な方に流れる。
- **決定**: `find_workdir` を alive-first に書き換え、`ensure_workdir` は
  fallback の stale を unlink して再 spawn。`qworkdir --gc` も追加。
- **成果**: stale が新しい submit を吸い込む事故が消えた。
- **次に残った課題**: `qworkdir --gc` を **手で叩かないと** ディスクは食ったまま (= #8)。

## #6 — 旧 `scheduler.sock` / `scheduler.serial` を物理削除  〔MERGED〕

- **観測**: 旧 daemon-era の Unix domain socket / シリアルファイルがリポジトリに
  残っていて、`grep` で当たって新規読者を混乱させていた。
- **思考**: 新 arch は **UDP only** なので、これらは未来永劫に発生しない。
  残しておく意味がゼロ。
- **決定**: 物理削除 + .gitignore 整理。
- **成果**: 「旧世代の幽霊」が消えた。

## #7 — qsub/qwait のスモーク統合テストを追加  〔MERGED〕

- **観測**: #4 で諦めた「内部だけのテスト」に対し、本当に欲しいのは
  「実 wrapper を立てて submit → wait まで通すテスト」。
- **思考**: `tests/smoke.rs` を **Sandbox RAII** で組めば、
  毎テスト独立した temp dir に wrapper を spawn → drop で QUIT して掃除、が
  pytest fixture 並みに書ける。`CARGO_BIN_EXE_*` で wrapper パスを解決すれば
  Cargo が自動で渡してくれる。
- **決定**: `tests/smoke.rs` 新設。**basic submit+wait** と **--after dependency**
  の 2 ケースをカバー。
- **成果**: tren の挙動回帰が CI で守れるようになった。
- **次に残った課題**: 失敗パスのテスト (後で #9 で追加)、wrapper 並行起動 race のテスト (後で #11 で追加)。

## #8 — Auto-clean stale workdirs in the background  〔MERGED〕

- **観測**: #5 で **判定ロジック** はあるが、ユーザーが `qworkdir --gc` を叩かないと
  ディスクは食い続けたまま。
- **思考**: wrapper にバックグラウンドスレッドを 1 本生やして
  「自分の親ディレクトリの兄弟 `.tren-*` のうち pid 死んでるやつ」を
  定期掃除すれば、ユーザー操作ゼロで stale が消える。
  デフォルト 120s 間隔、`TREN_AUTOGC_INTERVAL_SECS` で上書き、`TREN_AUTOGC=0` で opt-out。
- **決定**: `tren-wrapper` に `autogc_loop` スレッド追加。
  - 自分の workdir はスキップ
  - `port` と `pid` の両方が揃った dir だけ触る (手作りされた `.tren-foo` を保護)
  - sleep を 250ms に刻んで `SHUTDOWN` 伝播を速くする
- **成果**: 実機検証で stale 2 個を pre-seed → 数秒以内に両方掃除、`TREN_AUTOGC=0` で正しく opt-out。
- **次に残った課題**: 「いつ何個掃除されたか」が見えない (= #12)、wrapper 自身が
  異常終了した場合に **自分の workdir** を残す問題は別 (= #13)。

## #9 — qsub に暗黙 qwait を組み込む  〔MERGED〕

- **観測**: `qsub echo hi` した直後に `qstat` を打つと state が `RUNNING` 表示で、
  shell 経験者の期待 (= 普通のコマンドはブロックする) と食い違う。
- **思考**: opt-out フラグを増やすと API が散らかる。**qsub は常にブロック** にして、
  fire-and-forget は素直に `qsub echo hi &` で書かせるのが Unix らしい。
- **決定**:
  - `lib.rs` に共有ヘルパー `wait_for_addrs(workdir, port, targets, any_mode, label)` を抽出。
    UDP `SUB` + 500ms ファイルポーリングのフォールバックを 1 箇所に集約し、
    10s ごとの進捗 `[label] X/Y done at Ns` を **1 度だけ** print (旧 qwait は
    同じ秒で 2 回出ることがあった)。
  - `qsub` は SUBMIT 成功直後に `wait_for_addrs` を AND モード単目的で呼び、
    終わったら `[qsub] exit=N` を stderr に出して同じ N で終了。
  - `qwait` も同じヘルパーに統合 (CLI とログ文言は bit-for-bit 維持)。
  - smoke に **失敗ケース** (`qsub false` → rc=1, stderr に `[qsub] exit=1`) を追加。
- **成果**: `qsub` が「普通のコマンド」になった。スクリプト化が直感的に。
- **次に残った課題**: `qmap`/`qbind`/`qclone` も同様にブロックすべき (= #16)、
  `[qsub] exit=N` が 137/SIGINT/etc を 1 にまとめてしまう (= #17)。

---

## #10 — E225 (compact-sig sweep) の summary.md 完結  〔MERGED〕

- **流れの中での位置**: tren とは独立した実験タスク。E225 で `SIG_BITS = 8MB`
  の 512/1024 補完だけが残っていたので、走らせて summary を書いて閉じた。
- **観測**: 既に大半の SIG_BITS 設定で結果は出揃っており、欠落は 8MB の
  512 / 1024 のみ。
- **思考**: 欠けたセルだけ追走 → 既存テーブルに合流 → 1 ページの結論で締める。
- **決定**: 不足分を実行し、`E225/summary.md` を生成。
- **成果**: E225 系が「もう触らなくていい」状態に。

## #11 — tren を `~/UTILITY/tren/` へ移設・並行起動 race 修正  〔MERGED〕

- **観測**:
  1. tren は他プロジェクトからも欲しい共有ユーティリティだが、
     `artifacts/bitrag/scheduler/` に住んでいて bitrag の付属物に見える。
  2. 同じ cwd で `tren-wrapper` を 2 個ほぼ同時に立てると
     `.tren-<token_A>/` と `.tren-<token_B>/` が **両方** 生成される race があった
     (pid が違うと `fresh_token` が必ず違う値を返すため)。
- **思考**:
  - 場所: `~/UTILITY/tren/` に独立 crate として切り出し、pnpm monorepo の外に置く。
  - レイアウト: バイナリは要件どおり `bin/<name>.rs` 直下、ライブラリは `src/lib.rs` のみ。
  - ドキュメント: 既存 README を **README (起動手順) / USAGE (各コマンド) / technicalNote (内部設計・揺らぎ記録)** の 3 本に分割。
  - race 対策: `<cwd>/.tren.lock` を `OpenOptions::create_new(true)` で
    POSIX `O_CREAT|O_EXCL` 取得。負け側はロック中の PID を `kill(pid,0)` で生死判定し
    alive なら即 exit 0、dead なら unlink → 最大 3 回リトライ。
    workdir 公開後 (= port ファイル書き終え) で自分の PID と一致するときだけ unlink。
- **決定**: 上記をすべて実装。リグレッションとして
  `tests/concurrent_wrapper_spawn.rs` を追加し、n=2 / n=8 wrapper 並列起動で
  `.tren-*` がちょうど 1 個になることを assert。
- **成果**:
  - `cargo build --release` clean、`cargo test --release` 4/4 緑
    (smoke 2 件 + concurrent 2 件)。
  - `source ~/UTILITY/tren/env.sh` で任意 dir から `qsub` が動く手動確認も完了。
  - `technicalNote.md` §5 に **バージョン揺らぎ 5 種** を記録:
    旧 `._qsched<NN>-` prefix 残骸、存在しない `bitrag-sched` バイナリを呼ぶ workflow、
    旧 crate version=0.1.0 のまま、README に出ない bin 群、`scheduler.sock`/`scheduler.serial` の幽霊。
- **次に残った課題**: 旧 `artifacts/bitrag/scheduler/` の重複 (= #14)、死んでいる workflow (= #15)。

---

## 待機中・提案中の続きタスク

| ref  | 状態      | 親 | 何を解くか |
|------|-----------|----|-----------|
| #12  | PENDING (BLOCKED BY CONCURRENCY_LIMIT) | #8  | `qstat` に「直近で auto-gc が掃除した workdir」を表示する。掃除が裏で起きたことが見えない問題への対処。 |
| #13  | PENDING (同上) | #8  | wrapper が **異常終了経路** (panic / `SIGKILL` 直前) でも自分の workdir を確実に消す。`SIGTERM` パスは既に消すが、それ以外の出口を網羅。 |
| #14  | PENDING (同上) | #11 | 旧 `artifacts/bitrag/scheduler/` を削除 or `~/UTILITY/tren/` への薄いシム化。重複保守の解消。 |
| #15  | MERGED | #11 | 存在しない `bitrag-sched` バイナリを呼んで毎起動失敗している workflow を削除。`bitrag-sched: Job Scheduler` workflow は既に削除済みであることをワークフロー一覧で確認・クローズ。 |
| #16  | PROPOSED  | #9  | `qmap` / `qbind` / `qclone` も `qsub` 同様にデフォルトでブロックさせる。`qsub` だけ blocking で他が non-blocking という非対称を解消。 |
| #17  | PROPOSED  | #9  | `[qsub] exit=N` の N を **本物の終了コード** にする (今は DONE(N>0) も FAILED も 1 に潰している)。SIGKILL/SIGINT 等のシグナル要因も区別する。 |

---

## #15 — 死んでいた bitrag-sched workflow の削除確認  〔MERGED〕

- **観測**: Task #11 完了時点で `~/UTILITY/tren/` への移設と同時に旧 workflow 定義が除去されていた。
  `.replit` の `[workflows]` セクションには **エントリがゼロ**（内容は `[workflows]` の見出し行のみ）。
  ワークフロー一覧で確認した現存 workflow:
  ```
  artifacts/api-server: API Server
  artifacts/bitrag-operators: web
  artifacts/bitrag: web
  artifacts/cerebras-chat: web
  artifacts/mockup-sandbox: Component Preview Server
  ```
  `bitrag-sched: Job Scheduler` は一覧に存在しない。
- **思考**: 存在しないバイナリ `artifacts/bitrag/scheduler/target/release/bitrag-sched`
  を起動しようとする設定は既に除去済み。コード変更は不要。
- **決定**: 現状を証跡として記録しクローズ。
- **成果**: workflow クラッシュループが解消済みであることを確認。

---

## この連鎖から導ける 1 行教訓

> **「PWD-local + ロック + alive 判定 + 自動 GC + 暗黙 wait」** の 5 点セットが
> 揃った瞬間、ジョブスケジューラは「shell の延長」として違和感なく使えるようになる。
> 不足が 1 つでもあると、ユーザーは別ツールで手動補完するハメになり、
> その都度プロジェクトの隅に幽霊ファイルが溜まる。
