//! AMBE 3600x2400（D-STAR の音声。AMBE-3000R の 2400 bps の音声 + 1200 bps の誤り訂正）と AMBE+ 2000 bps（RATET 31）。
//!
//! 公開の規格は無い（JARL の D-STAR 規格は 72 ビットの音声フレームの中身を定めていない）。出自は PROVENANCE の第 2 期 課題 D:
//! - 72 ビットの並び・誤り訂正・白色化: mbelib（ISC）の事実（c0 = 拡張 Golay、c1 = c0 のデータから作る PN を掛けた Golay、
//!   残りは保護なし）を手掛かりに、**実チップが符号化したフレームから導いた**（`fec` の doc）。mbelib と違い c1 も拡張 Golay(24,12) で、
//!   PN は 24 ビットすべてに掛かる。
//! - 欄の位置・フレームの種類・トーン: ambe2-c の AMBE+ の層（`ambeplus.c` の `L2400`・`L2000`・`ap_tone`、MIT）。
//! - パラメータ: 実チップ（AMBE-3000）を外から測った定数（ピッチの則・高調波の本数・予測係数 0.8。greyfoxsolid/vocoder の
//!   `NOTICE.md` に書かれた数値）、mbelib の表（ISC）、対数振幅の手順は TIA-102.BABA-1 §4.4（`halfrate::params` と共有）。
//!   利得は絶対値で読む（ambe2-c の AMBE-3000R で測った表。実チップが復号したフレームごとの音量に合う方。`params` の doc）。
//!
//! 層: `fec`（72 → 48 ビット）→ `frame`（欄・種類）→ `params`（MBE パラメータ）→ `decoder`（通し）。

pub mod decoder;
pub mod encoder;
pub mod fec;
pub mod frame;
pub mod params;
pub mod quantize;
