# mbe

MBE 系ボコーダ（IMBE / AMBE / AMBE+ / AMBE+2）の復号ライブラリ（符号器も一部）。クリーンルーム実装で、依存は無い（純粋な Rust。wasm32 でも組める）。
ライセンスは MIT（`LICENSE`）。取り込んだ表の許諾表示（mbelib の ISC、ambe2-c の MIT）は表のファイルの先頭にある。出自は `PROVENANCE.md`。

```toml
[dependencies]
mbe = { git = "https://github.com/enactive-systems/mbe-rs", rev = "<コミット>" }
```

このリポジトリには、ライブラリと単体のテスト・道具だけを入れている。
C 実装（ambe2-c の decoder/ を包んだ ambe-plus）と blip25-vocoder を外から動かして突き合わせるテスト・道具
（下の文中の `*_vs_*`・`ambeplus_trace_wav`・`halfrate_trace_wav`・`encoder_wav` など）と、比べ合わせに使った録音のトレースは、
作者の解析用のワークスペースに残してある。表の測定値はそこで取ったもの。
`PROVENANCE.md` のパス（`crates/mbe/…`・`crates/ambe-plus/…`・`scripts/…`・`docs/…`）は、そのワークスペースでの配置を指す。

## 対象

| 方式 | 根拠 | 状態 |
|---|---|---|
| AMBE+2 3600x2450（DMR / NXDN / P25 Phase 2 / T102） | TIA-102.BABA-1 | 第1期: 復号器。第2期 B1: 合成の高速化（4.8µs/フレーム）、B2: 軟判定の繰り返しの規則。t102 の音声経路を blip25 から切り替え済み（長い欠落の即時消音 `Decoder::decode_mute` を追加） |
| IMBE 7200x4400（P25 Phase 1） | TIA-102.BABA | 第2期 C: 復号器（誤り訂正・欄・パラメータ・繰り返し/消音）。blip25 とパラメータ・FEC が一致 |
| AMBE 3600x2400（D-Star） | 実チップの測定値 + mbelib の事実 + ambe2-c の AMBE+ の層（72 ビットの並びは実チップの出力から導出） | 第2期 D: 誤り訂正（ĉ0・ĉ1 とも拡張 Golay(24,12)）・欄・パラメータ・通しの復号器、RATET 0・31（2000 bps）の入口。実チップの音量と差 +0.55 ± 1.58dB・L は 120/120 一致 |
| AMBE+ 4000（RATET 26、T79） | 公開規格なし（ambe2-c の AMBE+ の層 + BABA-1 §4.4・BABA §8・§11） | 第2期 A1・A2: 誤り訂正・欄・パラメータ・前半・後半の合成・通しの復号器（既定の利得の読みは聞き比べで決める） |

第1期の範囲は共通の層（`fec`・`enhance`・`synth`）と半速度の `halfrate::params`と AMBE+2。第2期で AMBE+ 4000・IMBE・D-STAR（AMBE 2400、AMBE+ 2000）を足した。符号器は第 3 期 課題 E（AMBE+2・IMBE）と課題 S（D-STAR）。

## 情報源の決まり（設計書 §4 の要約）

- 使ってよい: TIA-102.BABA / BABA-1（節番号で参照）、期限切れの DVSI 特許・MBE の論文、実チップの入出力の測定値（数値の事実のみ）、このリポジトリ自身の解析。
- 事実の確認にだけ読む: mbelib（ISC）。表は ISC の表示付きで取り込む。
- 読んではいけない: `b25_*.c`、`blip25-vocoder` のソース、MD-380 のファーム、DVSI の DLL、GPL のコード。
- 規格の PDF・抜き出したテキスト・図はコミットしない。

## 参照素材の準備

```bash
scripts/setup-refs.sh   # captures/mbe_ref/ へ規格のテキストと mbelib を用意（git 管理外）
```

表の検算（規格の付属書との一致）:

```bash
MBE_SPEC_DIR=captures/mbe_ref/spec cargo test -- --ignored
```

表の再生成: `python3 tools/gen_tables.py captures/mbe_ref/mbelib src/tables/halfrate.rs`、
AMBE+ 4000 は `python3 tools/gen_tables_ambeplus.py captures/mbe_ref/mbelib <ambe2-c の decoder/> src/tables/ambeplus.rs`

## blip25 との比較（T102 のフィクスチャ）

```bash
cargo test --test halfrate_vs_blip25 -- --nocapture
cargo run --example halfrate_trace_wav -- tests/data/t102_voice_short.trace <mbe.wav> <blip25.wav>
```

`halfrate_trace_wav` は 8kHz mono 16bit の WAV を 2 本書き、帯ごとの対数スペクトル距離・低域のパワー・扱いの内訳を標準エラーへ出す。
2026-11-21 の測定（6.4 秒、320 フレーム。最終レビューの修正の後。詳細は PROVENANCE.md の課題 10 と「最終レビューの修正」）:

| 量 | 値 | 合格線（暫定） |
|---|---|---|
| 誤り訂正の info の一致 | 317/320（差は軟判定と硬判定の違い） | ≥ 99% |
| 有効なフレーム（blip25 の最大 − 40dB 以上） | 224 | ≥ 100 |
| フレームのレベルの相関（ラグ −1 / 0 / +1） | 0.8847 / 0.9926 / 0.8510 | ラグ 0 ≥ 0.9、かつラグ ±1 より大きい |
| 平均のレベルの差（mbe − blip25） | −0.09dB | 絶対値 ≤ 3.0dB |
| 長時間の平均スペクトルの差（100–3800Hz の 500Hz ごと） | −1.45〜+1.44dB | 各帯 ±3dB 以内 |
| 対数スペクトル距離の中央値（100–3800Hz） | 6.40dB | なし（出すだけ） |
| 扱い | Normal 317 / Repeat 3 / Mute 0 | — |
| 書き起こしの文字数（yap） | mbe 25 / blip25 25 | なし（記録だけ） |

既知の差: 第 1 高調波が無声のフレームで、100Hz 未満が blip25 より高い（0〜94Hz のビンで 9〜17dB）。雑音列の DC の漏れは
最終レビューの修正で取った（§11.2 は雑音列の平均を任意とするので、窓を掛ける前に生成式の平均 26562 を引く）。残りは第 1 帯の雑音そのもの
（低いピッチでは第 1 帯の下端が 100Hz 未満）で、blip25 がこの帯の低い側を小さくしている。

上の表は第 1 期（硬判定）の値。第 2 期 B2 でトレースに軟値（1 語 72 個の量子化 LLR）を足し、比較は軟判定どうしにした:
info の一致 320/320、相関 0.9935、平均の差 −0.19dB、扱い Normal 316 / Repeat 4 / Mute 0（blip25 も同じ）。

軟判定の結果には、§5.6 の閾値を上げた `RepeatRule::SOFT`（ε0 ≥ 6、または ε0 ≥ 3 かつ εT ≥ 8）を既定で掛ける
（BPSK 3dB で正しく通る語 79.6% → 94.0%、誤って通る語 1.13% → 2.22%。規格どおりは `Decoder::with_rules(RepeatRule::STANDARD, RepeatRule::STANDARD)`）。
測定は `cargo run --release --example halfrate_fec_rules`。詳細は PROVENANCE.md 第 2 期 B2。

速度（第 2 期 B1、release）: 通しで 4.8µs/フレーム（blip25 11.6µs）。`cargo run --release --example bench_halfrate`。

## D-STAR（AMBE 3600x2400）

```rust
let mut dec = mbe::dstar::decoder::Decoder::new();   // 2400 bps、利得は絶対値、チップのピッチ・L の則、AMBE-1000 のトーン
let out = dec.decode_bytes(&frame9);                 // 9 バイト（空中の順、バイトの LSB が先）→ 160 サンプル
let out = dec.decode_soft(&llr72);                   // 軟判定（空中のビットの順、正 = 1）
let out = dec.decode_serial(&speech48);              // 誤り訂正なしの直列 48 ビット
let out = dec.decode_r0(&frame6);                    // RATET 0（2400 bps、FEC なし）の 6 バイト
let mut d2 = mbe::dstar::decoder::Decoder::new_2000();
let out = d2.decode_r31(&frame5);                    // RATET 31（2000 bps）の 5 バイト
out.fields; out.params; out.fec;                     // 欄 b0..b8・MBE パラメータ・ε0/ε1 と訂正不能
```

- 72 ビットの並び・白色化は公式資料に無いので、実チップ（DVSI AMBE-3000）が符号化したフレームから導いた（`src/dstar/fec.rs` の doc と PROVENANCE）。
  mbelib と違い ĉ1 も拡張 Golay(24,12) で、PN は 24 ビット全部に掛かる。
- 利得は絶対値（ambe2-c の `AP_GAIN64`）で読む。mbelib の差分の読みは `GainMode::Differential` で選べる（実チップの音量には合わない）。
- 2000 bps（RATET 31）は 40 ビットを 2400 bps の並びへ広げて（`frame::spread_2000`）読む。広げ方と RATET 0・31 のチャネルの並びは、
  ambe-plus の 2400 系の入口をヘッダの宣言だけ見てブラックボックスとして呼び、入出力から決めた（`tests/dstar_vs_ambeplus.rs`）。

実チップとの比べ合わせ（greyfoxsolid/vocoder の `test/refframes` のデータ。GPL のリポジトリ同梱なのでコミットしない）:

```bash
MBE_DSTAR_REF=<.../vocoder/test/refframes> cargo test --release --test dstar_vs_chip -- --ignored --nocapture
cargo test --test dstar_vs_ambeplus            # ambe-plus（ブラックボックス）と RATET 0・31 の並びを照合（素材不要）
cargo run --release --example dstar_r31_probe -- 16   # 2000 bps の広げ方を 1 ビットずつ表にする
cargo run --release --example dstar_levels -- <x.ambe> <out.tsv> [gain=abs|diff|apdiff] [uv=1.0] [wav=out.wav]
```

表の再生成: `python3 tools/gen_tables_dstar.py captures/mbe_ref/mbelib <ambe2-c の decoder/> src/tables/dstar.rs`

## AMBE+ 4000（RATET 26、T79）

```rust
let mut dec = mbe::ambeplus::decoder::Decoder::new(mbe::ambeplus::params::GainMode::Absolute);
let out = dec.decode_bytes(&frame16);   // 16 バイト（MSB 先頭。ambe-plus の decode_r26 と同じ）→ 160 サンプル
out.fields;                             // 80 ビットの生の欄（b0..b4・高次係数・補間・第 2 層）
out.params;                             // FrameParams { memory, first_half, second_half }（補正は記憶に入らない）
out.fec;                                // 訂正したチャネルビット数（旧 t79 の decode4000 の dist と同じ量）
```

入口は `decode_bytes`・`decode_bits`（硬判定）・`decode_soft`（128 個の LLR）・`decode_lost`。利得は `GainMode::Absolute`（AP_GAIN64/2048）と
`Differential`（AP_GAIN64/4096 + 0.5 γ(−1)）の 2 つ（既定は聞き比べで決める）。`out.synthesized` は合成に使った [前半, 後半] の値（強調の後）。

合成は 1 フレーム 160 サンプルを前半・後半 80 サンプルずつ別の値で作る（`Synth::synthesize_halves`。BABA §11 を歩み 80 へ一般化し、
歩み 160 の `Synth::synthesize` の出力はビット単位で変えていない）。無効なフレーム（訂正数 > 3・消失）は前のフレームの後半の値で 3 回繰り返し、
4 回目は後半で 0 へ落としてから快適雑音（ambe-plus の `decode_r26_erased` を外から測った形と同じ）。

```rust
let mut s = mbe::synth::Synth::new();
let pcm = s.synthesize_halves(&first, &second);  // [f32; 160]（0..80: 前 → first、80..160: first → second）
let half = s.synthesize_half(&p);                // [f32; 80]（歩み 80 を 1 回）
```

`crates/ambe-plus`（ブラックボックス）との比較。トレースは通話の中身なのでコミットしない:

```bash
cargo run --release -p t79 --example dump_r26_trace -- 録音 A 280000 --out <trace>
MBE_T79_TRACE=<trace> cargo test --release --test ambeplus_vs_ambeplus_c -- --ignored --nocapture
cargo run --release --example ambeplus_trace_wav -- <trace> <出力の接頭辞>   # mbe 絶対値・差分・ambe-plus の WAV
cargo run --release --example ambeplus_probe                                  # 単位の読み（Q11・無声の大きさ）を決めた外からの測定
cargo run --release --example ambeplus_readings -- trace <trace>...           # 前半の読みの候補の比較（ほかのサブコマンドは PROVENANCE）
```

2026-11-21 の測定（A2 の後。波 1 / 波 2・位相 3、1948 / 1586 フレーム。全 = ambe-plus の最大 − 40dB 以上 842 / 612、
有効 = そのうち 3 枚続けて訂正数 ≤ 3 の 746 / 226。詳細は PROVENANCE.md 第 2 期 A2）:

| 量 | 絶対値 全 | 絶対値 有効 | 差分 全 | 差分 有効 |
|---|---|---|---|---|
| レベルの相関（ラグ 0） | 0.995 / 0.987 | 0.995 / 0.993 | 0.947 / 0.885 | 0.944 / 0.906 |
| 平均の差（mbe − ambe-plus） | −0.50 / −0.50dB | −0.45 / −0.40dB | −0.93 / −1.39dB | −0.82 / −0.90dB |
| 長時間の平均スペクトルの差 100–3000Hz | −1.5〜0.0dB | −1.1〜−0.2dB | −3.8〜−1.2dB | −3.3〜−1.1dB |
| 同 3000–3800Hz | −2.8〜−5.6dB | −2.8〜−3.8dB | −4.1〜−6.5dB | |
| 書き起こしの文字数（yap、ambe-plus 75 / 31 字） | 70 / 26 字 | | 67 / 23 字 | |

合格線は利得の絶対値の読みにだけ置いた（ambe-plus は正解ではない。設計 §8）。3000–3800Hz の差は動きのあるときだけ出るパラメータの差で、原因は未特定
（PROVENANCE.md 第 2 期 A2）。WAV は scratchpad に `<トレース>_a2_{mbe_abs,mbe_diff,ambe_plus}.wav`。

## IMBE 7200x4400（P25 Phase 1、TIA-102.BABA）

```rust
let mut dec = mbe::imbe::decoder::Decoder::new();
let out = dec.decode_dibits(&dibits72);   // 72 ダイビット（ビット 1 が先）→ 160 サンプル。decode_bits（144 ビット）・decode_soft（144 LLR）・decode_vectors も
out.frame;                                // ImbeFrame::Voice(VoiceFields { l, b: b0..b_{L+2} }) / Invalid { b0 } / Lost
out.params;                               // MbeParams（強調・平滑の後）。gamma は G̃1
out.action; out.e_r; out.e_t;             // 繰り返し・消音（§7.7・7.8）と誤り推定（式 95・96）
```

表は `python3 tools/gen_tables_imbe.py captures/mbe_ref/mbelib src/tables/imbe.rs`（mbelib の付属書 F の誤り 1 か所を規格の値へ直す）。
blip25 との比較: `cargo test --test imbe_vs_blip25`、帯ごとの差は `--example imbe_vs_blip25_bands`、誤りを入れた列は `--example imbe_vs_blip25_errors`、
軟判定の規則の測定は `--example imbe_fec_rules`、mbelib との突き合わせは `--example imbe_mbelib_check`（ハーネスの作り方は例の doc）。
⚠IMBE 7100x4400 は規格の裏付けが無いので入れていない。

## 符号器（第 3 期 課題 E）

AMBE+2 3600x2450（半速度）と IMBE 7200x4400（全速度）の符号器。分析は BABA §5（ピッチ推定・精密化・有声/無声・スペクトル振幅）を両方で共有し、
量子化は BABA §6（全速度）と BABA-1 §4（半速度）。予測の記憶は復号器と同じ `params::ParamDecoder` で持つので、誤りの無い伝送路では復号器の記憶とビット単位で同じ。
分析は前向きのピッチ追跡のため入力より 3 フレーム（480 サンプル）遅れる。無音・トーンのフレームは出さない。

```rust
let mut enc = mbe::halfrate::encoder::Encoder::new();   // AMBE+2 3600x2450
let (e, analysis) = enc.encode(&pcm160);               // [i16; 160] → 3 フレーム前の分析と符号
e.fields;   // b0..b8          e.info;    // û0..û3（t102 などの空中の並べ替えへ）
e.vectors;  // c0..c3（変調の後。§5.4 のインタリーブは呼び出し側）
e.params;   // 復号器が再構成する MbeParams（強調の前）
let mut enc = mbe::imbe::encoder::Encoder::new();       // IMBE 7200x4400
let (e, _) = enc.encode(&pcm160);
e.bits;     // 送る順の 144 ビット（e.info: û0..û7、e.vectors: c0..c7、e.fields: b0..b_{L+2}）
enc.encode_params(&params);   // 分析を通さず MbeParams から直接（解析用。どちらの符号器にもある）
let mut an = mbe::analysis::Analyzer::new();           // 分析だけ（ω̂0・L̂・v̂k・M̂l）
```

測定: `cargo run --release --example encoder_wav -- in.wav out`（8kHz mono 16bit。mbe と blip25 で復号した WAV と音量の相関・LSD）、
`--example encoder_vs_blip25`（blip25 の符号器と欄を比べる）。T102 の通話を符号化して復号すると音量の相関 0.987〜0.994・平均の差 −0.8〜+0.1dB
（`tests/encoder_speech.rs`）。TTS の書き起こしは原音と一致（半速度・全速度とも）。符号化は 1 フレーム約 120µs。
出自・誤植・自由度の選択は `PROVENANCE.md` の第 3 期 課題 E。

### D-STAR（AMBE 3600x2400、第 3 期 課題 S）

```rust
let mut enc = mbe::dstar::encoder::Encoder::new();     // 2400 bps、実チップのピッチ・L の則、絶対値の利得
let frame9 = enc.encode_bytes(&pcm160);                 // [i16; 160] → 9 バイト（空中の順。Decoder::decode_bytes の入力と同じ）
let (e, analysis) = enc.encode(&pcm160);                // e.fields（b0..b8）・e.speech（48 ビット）・e.frame・e.params
enc.reset();                                            // 送信の始め
mbe::dstar::encoder::Encoder::LATENCY_FRAMES;           // 3（分析の先読み）
```

分析は上の符号器と共有し、量子化（`dstar::quantize`）は D-STAR の復号器（`dstar::params`）の逆。誤り訂正・白色化・インタリーブは
既存の `dstar::fec::encode_bytes`。背景雑音・トーンのフレームは出さない。2400 bps だけ（RATET 31 の量子化は無い）。

測定（2026-11-30、`cargo run --release --example dstar_encoder_wav -- enc in.wav out`、espeak-ng の日本語・英語の TTS を 8kHz に、
mbelib-neo 2.6.8 の符号器・復号器をヘッダの宣言だけ見てブラックボックスとして呼んだものと比べた。原音との音量の相関・平均の差・LSD の中央値）:

| 符号器 → 復号器 | 日本語 | 英語 |
|---|---|---|
| mbelib-neo → mbelib-neo | 0.944・−1.67dB・8.87dB | 0.960・−1.91dB・9.01dB |
| mbelib-neo → mbe | 0.932・−1.45dB・9.04dB | 0.954・−1.63dB・9.21dB |
| **mbe → mbe** | 0.924・−1.58dB・9.02dB | 0.947・−1.60dB・9.17dB |
| **mbe → mbelib-neo** | 0.939・−1.79dB・8.83dB | 0.957・−1.81dB・8.95dB |

実チップのフレームとの欄の比較（`dstar_encoder_wav tandem <x.ambe>`: 実チップが符号化した `.ambe` を mbe で復号し、本符号器で符号化し直す。
greyfoxsolid/vocoder の `test/refframes` のデータ、コミットしない）は PROVENANCE の課題 S。
