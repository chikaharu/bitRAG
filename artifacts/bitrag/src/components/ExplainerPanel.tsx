import { useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";

interface Section {
  title: string;
  content: React.ReactNode;
}

function AccordionItem({ title, content }: Section) {
  const [open, setOpen] = useState(false);
  return (
    <div className="border-b border-border last:border-0">
      <button
        className="w-full flex items-center justify-between px-4 py-3 text-left hover:bg-muted/30 transition-colors"
        onClick={() => setOpen(v => !v)}
        data-testid={`explainer-${title}`}
      >
        <span className="text-sm font-medium text-foreground">{title}</span>
        {open ? <ChevronDown size={14} className="text-muted-foreground flex-shrink-0" /> : <ChevronRight size={14} className="text-muted-foreground flex-shrink-0" />}
      </button>
      {open && (
        <div className="px-4 pb-3 text-sm text-muted-foreground space-y-2 animate-in fade-in duration-200">
          {content}
        </div>
      )}
    </div>
  );
}

export function ExplainerPanel() {
  return (
    <div className="rounded-xl border border-border bg-card overflow-hidden" data-testid="explainer-panel">
      <div className="px-4 py-3 bg-muted/30 border-b border-border">
        <h3 className="text-sm font-bold text-foreground">bitRAG — 仕組みの説明</h3>
        <p className="text-xs text-muted-foreground mt-0.5">芥川龍之介作品集（青空文庫）をコーパスとした、ニューラルネット不要の意味空間構築</p>
      </div>

      <AccordionItem
        title="1. 意味のビット表現"
        content={
          <div className="space-y-1.5">
            <p>各コンセプトは<strong>タグセット</strong>（意味属性の集合）に変換されます。</p>
            <p>タグセットはコーパス全体のタグ辞書をインデックスとした<strong>スパースビットベクトル</strong>として表現されます。</p>
            <div className="font-mono text-xs bg-muted rounded p-2 space-y-1">
              <div className="text-purple-600 dark:text-purple-400">「西遊記」→ &#123;西遊記, 旅, 力, 孤独, ...&#125;</div>
              <div className="text-slate-500">ビット: 10010100110010...</div>
            </div>
          </div>
        }
      />

      <AccordionItem
        title="2. bit演算による意味合成"
        content={
          <div className="space-y-2">
            <p>複数のコンセプトをbit演算で組み合わせて<strong>仮想意味空間</strong>を作ります：</p>
            <div className="space-y-1.5 font-mono text-xs">
              <div className="flex gap-2 items-start">
                <span className="bg-purple-100 dark:bg-purple-900/40 text-purple-700 dark:text-purple-300 px-1.5 rounded font-bold">OR  A∪B</span>
                <span>両方の意味を統合（最も広い空間）</span>
              </div>
              <div className="flex gap-2 items-start">
                <span className="bg-emerald-100 dark:bg-emerald-900/40 text-emerald-700 dark:text-emerald-300 px-1.5 rounded font-bold">AND A∩B</span>
                <span>共通の意味のみ抽出（最も狭い）</span>
              </div>
              <div className="flex gap-2 items-start">
                <span className="bg-orange-100 dark:bg-orange-900/40 text-orange-700 dark:text-orange-300 px-1.5 rounded font-bold">XOR A△B</span>
                <span>共通しない部分のみ（差異を強調）</span>
              </div>
              <div className="flex gap-2 items-start">
                <span className="bg-rose-100 dark:bg-rose-900/40 text-rose-700 dark:text-rose-300 px-1.5 rounded font-bold">SUB A\B</span>
                <span>AからBの意味を除去</span>
              </div>
            </div>
          </div>
        }
      />

      <AccordionItem
        title="3. 虚構 (fiction) レイヤー"
        content={
          <div className="space-y-1.5">
            <p>構造：<strong className="font-mono">虚構 × データ × データ × 虚構</strong></p>
            <p><strong>前の虚構</strong>：入力コンセプトにランダムな意味ノイズを加える（創造的なずれ）。</p>
            <p><strong>後の虚構</strong>：演算結果にさらにノイズを加えて最終的な検索空間を変形する。</p>
            <p className="text-xs">強度が高いほど、元の意味から遠ざかった予想外のテキストが生成されます。</p>
          </div>
        }
      />

      <AccordionItem
        title="4. IDF重み付きTop-k検索"
        content={
          <div className="space-y-1.5">
            <p>合成された意味空間のタグセットで<strong>コーパスを検索</strong>します。</p>
            <p>各フラグメントのスコア = マッチしたタグのIDF重みの合計：</p>
            <div className="font-mono text-xs bg-muted rounded p-2">
              IDF(t) = log((N+1)/(df+1)) + 1
            </div>
            <p className="text-xs">Nは文書総数、dfはタグtを含む文書数。珍しいタグほど高スコア。</p>
          </div>
        }
      />

      <AccordionItem
        title="5. テキスト生成（デコード）"
        content={
          <div className="space-y-1.5">
            <p>Top-k位のフラグメントをそのまま出力します。</p>
            <p>ニューラル生成ではなく<strong>検索＋組み合わせ</strong>による「意味の再構成」です。</p>
            <p className="text-xs">異なる演算や虚構強度で、同じコンセプトから全く異なるテキストが生まれます。</p>
          </div>
        }
      />
    </div>
  );
}
