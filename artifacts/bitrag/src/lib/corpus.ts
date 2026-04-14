export interface CorpusFragment {
  id: string;
  text: string;
  tags: string[];
}

export const CORPUS: CorpusFragment[] = [
  // 西遊記 themes
  { id: "c001", text: "悟空は筋斗雲に乗り、一瞬で十万八千里を飛んだ。", tags: ["西遊記", "旅", "力", "自由"] },
  { id: "c002", text: "三蔵法師は静かに経を唱え、妖怪を前にしても揺らがなかった。", tags: ["西遊記", "信仰", "旅", "静寂"] },
  { id: "c003", text: "妖怪の群れが山を囲んだとき、悟空は金箍棒を構えた。", tags: ["西遊記", "戦い", "力", "孤独"] },
  { id: "c004", text: "天竺への道は長く、砂漠と山が幾重にも続いていた。", tags: ["西遊記", "旅", "困難", "遠さ"] },
  { id: "c005", text: "沙悟浄は河の底で長い年月を待ち続けた。", tags: ["西遊記", "孤独", "待つ", "時間"] },
  { id: "c006", text: "豚八戒は欲望に負け、いつも腹を空かせていた。", tags: ["西遊記", "欲望", "笑い", "弱さ"] },
  { id: "c007", text: "如来の掌の上で、悟空はどれだけ飛んでも逃げられなかった。", tags: ["西遊記", "限界", "力", "束縛"] },
  { id: "c008", text: "紫霞は悟空を愛したが、その愛は石の中に封じられた。", tags: ["西遊記", "愛", "悲しみ", "失恋"] },
  // 後悔 / 失恋 themes
  { id: "c009", text: "あの言葉を言わなければよかったと、夜になると思う。", tags: ["後悔", "夜", "言葉", "心"] },
  { id: "c010", text: "振り返るたびに、あの別れ道が見える。", tags: ["後悔", "記憶", "別れ", "失恋"] },
  { id: "c011", text: "君の笑顔がまだ消えない。消えてしまえばいいのに。", tags: ["失恋", "記憶", "痛み", "愛"] },
  { id: "c012", text: "メッセージを送りかけて、また消した。何度目だろう。", tags: ["失恋", "後悔", "沈黙", "孤独"] },
  { id: "c013", text: "春になるたびに、あの日の桜を思い出す。", tags: ["失恋", "記憶", "季節", "悲しみ"] },
  { id: "c014", text: "すべてが終わったのに、まだ君の番号を消せない。", tags: ["失恋", "後悔", "執着", "孤独"] },
  { id: "c015", text: "あの時に戻れるなら、もう少し優しくしたかった。", tags: ["後悔", "時間", "愛", "やり直し"] },
  { id: "c016", text: "「さようなら」と言った声が、今もどこかで鳴っている。", tags: ["失恋", "別れ", "記憶", "悲しみ"] },
  // Nature/Philosophy  
  { id: "c017", text: "川は流れ続ける。止まることを知らない。", tags: ["自然", "時間", "哲学", "永遠"] },
  { id: "c018", text: "山は何も言わないが、すべてを見ている。", tags: ["自然", "静寂", "哲学", "孤独"] },
  { id: "c019", text: "月は欠けてはまた満ちる。人の心も同じかもしれない。", tags: ["自然", "心", "希望", "時間"] },
  { id: "c020", text: "風が吹いても、根は深く地に張っていた。", tags: ["自然", "強さ", "哲学", "耐える"] },
  { id: "c021", text: "夜が明けるまで、ただ星を数えていた。", tags: ["夜", "孤独", "待つ", "静寂"] },
  { id: "c022", text: "雨は等しく大地を濡らす。誰かを選ばない。", tags: ["自然", "哲学", "平等", "悲しみ"] },
  { id: "c023", text: "散った花びらは土に還り、やがてまた花になる。", tags: ["自然", "死", "再生", "希望"] },
  // 力 / 戦い / 孤独
  { id: "c024", text: "剣は錆びても、意志は錆びない。", tags: ["力", "意志", "哲学", "戦い"] },
  { id: "c025", text: "誰もいない戦場で、彼はひとり立ち上がった。", tags: ["孤独", "戦い", "力", "意志"] },
  { id: "c026", text: "強くなりたいと願うとき、人は最も弱い。", tags: ["弱さ", "力", "哲学", "心"] },
  { id: "c027", text: "仲間を失ってから、勝利の意味がわからなくなった。", tags: ["孤独", "後悔", "戦い", "悲しみ"] },
  // Love / 愛
  { id: "c028", text: "愛とは、相手のいない部屋でも感じるものだ。", tags: ["愛", "孤独", "失恋", "心"] },
  { id: "c029", text: "初めて君の名前を呼んだ夜のことを、忘れられない。", tags: ["愛", "記憶", "夜", "失恋"] },
  { id: "c030", text: "言葉にできない気持ちが、胸の奥で積もっていく。", tags: ["愛", "沈黙", "心", "後悔"] },
  // 時間 / 夢
  { id: "c031", text: "夢の中では、まだあの頃に戻れる。", tags: ["夢", "記憶", "時間", "後悔"] },
  { id: "c032", text: "時間は戻らない。でも記憶は消えない。", tags: ["時間", "記憶", "後悔", "哲学"] },
  { id: "c033", text: "砂時計の最後の一粒が落ちた瞬間、彼は目を閉じた。", tags: ["時間", "終わり", "静寂", "死"] },
  // 自由 / 束縛
  { id: "c034", text: "鳥は籠から出ても、空の広さに怯えることがある。", tags: ["自由", "恐れ", "哲学", "孤独"] },
  { id: "c035", text: "縛られているのは体ではなく、自分の考えだったのかもしれない。", tags: ["束縛", "哲学", "心", "自由"] },
  { id: "c036", text: "旅に出たのは逃げるためではなく、帰る場所を見つけるためだった。", tags: ["旅", "自由", "哲学", "希望"] },
  // Extra vivid lines
  { id: "c037", text: "彼女の手の温もりが、まだ掌に残っている気がする。", tags: ["失恋", "愛", "記憶", "痛み"] },
  { id: "c038", text: "何度も書いて消した手紙は、結局送られないまま燃えた。", tags: ["後悔", "愛", "沈黙", "失恋"] },
  { id: "c039", text: "悟空でさえ、愛した者の死の前では無力だった。", tags: ["西遊記", "愛", "死", "悲しみ", "力"] },
  { id: "c040", text: "空白のページに、言葉の代わりに涙が落ちた。", tags: ["悲しみ", "沈黙", "心", "失恋"] },
];

export type OpType = "OR" | "XOR" | "AND" | "SUB";

export const ALL_TAGS = Array.from(new Set(CORPUS.flatMap(f => f.tags))).sort();

export function textToGrams(text: string, n = 2): string[] {
  const chars = Array.from(text.replace(/\s/g, ""));
  const grams: string[] = [];
  for (let i = 0; i <= chars.length - n; i++) {
    grams.push(chars.slice(i, i + n).join(""));
  }
  if (grams.length === 0) return chars;
  return grams;
}

export function buildTagSet(concept: string): Set<string> {
  const s = new Set<string>();
  const lower = concept.toLowerCase();
  for (const tag of ALL_TAGS) {
    if (concept.includes(tag) || tag.includes(concept) || lower.includes(tag)) {
      s.add(tag);
    }
  }
  if (s.size === 0) {
    // fallback: add tags that share any character with the concept
    const chars = new Set(Array.from(concept));
    for (const tag of ALL_TAGS) {
      for (const c of Array.from(tag)) {
        if (chars.has(c)) { s.add(tag); break; }
      }
    }
  }
  return s;
}

export function applyOp(a: Set<string>, b: Set<string>, op: OpType): Set<string> {
  const result = new Set<string>();
  switch (op) {
    case "OR":
      for (const x of a) result.add(x);
      for (const x of b) result.add(x);
      break;
    case "AND":
      for (const x of a) if (b.has(x)) result.add(x);
      break;
    case "XOR":
      for (const x of a) if (!b.has(x)) result.add(x);
      for (const x of b) if (!a.has(x)) result.add(x);
      break;
    case "SUB":
      for (const x of a) if (!b.has(x)) result.add(x);
      break;
  }
  return result;
}

export interface ScoredFragment {
  fragment: CorpusFragment;
  score: number;
  matchedTags: string[];
}

export function idfScore(tag: string): number {
  const N = CORPUS.length;
  const df = CORPUS.filter(f => f.tags.includes(tag)).length;
  if (df === 0) return 0;
  return Math.log((N + 1) / (df + 1)) + 1;
}

export function retrieveTopK(tagSet: Set<string>, k = 8): ScoredFragment[] {
  const scored: ScoredFragment[] = CORPUS.map(frag => {
    const matched = frag.tags.filter(t => tagSet.has(t));
    const score = matched.reduce((sum, t) => sum + idfScore(t), 0);
    return { fragment: frag, score, matchedTags: matched };
  });
  return scored
    .filter(s => s.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, k);
}

export function applyFiction(tagSet: Set<string>, intensity: number): Set<string> {
  const result = new Set<string>(tagSet);
  const allTagArr = ALL_TAGS.filter(t => !tagSet.has(t));
  const numAdd = Math.floor(intensity * 3);
  const numRemove = Math.floor(intensity * 2);
  for (let i = 0; i < numAdd && i < allTagArr.length; i++) {
    const idx = (i * 7 + 13) % allTagArr.length;
    result.add(allTagArr[idx]);
  }
  const arr = Array.from(result);
  for (let i = 0; i < numRemove && arr.length > 1; i++) {
    const idx = (i * 5 + 3) % arr.length;
    result.delete(arr[idx]);
  }
  return result;
}

export function generateText(topK: ScoredFragment[], count = 5): string[] {
  const used = new Set<string>();
  const result: string[] = [];
  for (const s of topK) {
    if (result.length >= count) break;
    if (!used.has(s.fragment.id)) {
      result.push(s.fragment.text);
      used.add(s.fragment.id);
    }
  }
  return result;
}
