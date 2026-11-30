//! D-STAR（AMBE 3600x2400）の符号器: PCM（160 サンプル）→ 分析（BABA §5、`crate::analysis`。半速度・全速度と共有）
//! → 量子化（[`super::quantize`]）→ 欄の並べ（`frame::pack`）→ 誤り訂正・白色化・インタリーブ（`fec::encode_bytes`）→ 9 バイト。
//!
//! 予測の記憶は復号器と同じ `params::ParamDecoder` に量子化した欄を通して持つ（誤りの無い伝送路では復号器の Λ̃l(−1)・L̃(−1) と
//! ビット単位で同じ値。BABA-1 §4.3 の「符号器は復号器を真似る」を D-STAR に当てたもの）。
//!
//! 遅延: 分析は入力より [`crate::analysis::LOOKAHEAD`] = 480 サンプル（3 フレーム）遅れる。最初の 3 フレームは入力の前の無音を符号化する。
//!
//! 本実装は背景雑音（b0 = 124）・消失・トーンのフレームを出さない（入力が無音でも音声フレームとして符号化する）。

use super::fec::{self, CHANNEL_BYTES, SPEECH_BITS};
use super::frame::{self, Fields, Frame};
use super::params::{ParamConfig, ParamDecoder};
use super::quantize::{self, Memory, Trace};
use crate::analysis::{Analysis, Analyzer, resample};
use crate::types::{FRAME_SAMPLES, MbeParams};

/// 1 フレームの符号化の結果。
#[derive(Clone, Debug)]
pub struct Encoded {
    /// 欄 b0..b8
    pub fields: Fields,
    /// 直列（優先度順）の 48 音声ビット
    pub speech: [u8; SPEECH_BITS],
    /// 空中の 9 バイト（`Decoder::decode_bytes` の入力と同じ並び）
    pub frame: [u8; CHANNEL_BYTES],
    /// 復号器が再構成するパラメータ（強調の前。`params::ParamDecoder::decode` の値）
    pub params: MbeParams,
    /// 量子化に渡した値（b0 の ω0・L の格子へ写した分析の値）
    pub target: MbeParams,
    /// 量子化の途中の値
    pub trace: Trace,
}

/// D-STAR の符号器。
#[derive(Clone, Debug)]
pub struct Encoder {
    analyzer: Analyzer,
    params: ParamDecoder,
    mem: Memory,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        Self {
            analyzer: Analyzer::new(),
            params: ParamDecoder::new(ParamConfig::default()),
            mem: Memory::new(),
        }
    }

    /// 初期状態へ戻す（送信の始め。DV3000 の PKT_RESET に当たる）。
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// 符号の遅れ（フレーム数）。
    pub const LATENCY_FRAMES: usize = crate::analysis::LOOKAHEAD.div_ceil(FRAME_SAMPLES);

    /// 160 サンプルを符号化する（分析は 480 サンプル前を中心とするフレーム）。
    pub fn encode(&mut self, pcm: &[i16; FRAME_SAMPLES]) -> (Encoded, Analysis) {
        let a = self.analyzer.push(pcm);
        let e = self.encode_params(&a.to_params());
        (e, a)
    }

    /// 160 サンプル → 9 バイト（`encode` の空中のフレームだけ）。
    pub fn encode_bytes(&mut self, pcm: &[i16; FRAME_SAMPLES]) -> [u8; CHANNEL_BYTES] {
        self.encode(pcm).0.frame
    }

    /// MBE パラメータ（`w0`・`l`・`voiced`・`m` を使う。単位は BABA §5.3 の M̂l）を量子化して符号化する。
    /// 分析を通さずにパラメータから直接ビット列を作る入口（解析・試験用）。予測の記憶は進む。
    pub fn encode_params(&mut self, p: &MbeParams) -> Encoded {
        let b0 = quantize::b0_of(p.w0);
        let target = resample(p, quantize::w0_of(b0), quantize::l_of(b0));
        let (fields, trace) = quantize::quantize(b0, &target, &self.mem);
        let params = self.params.decode(&fields, false);
        self.mem.update(&params);
        let speech = frame::pack(&Frame::Voice(fields));
        let frame = fec::encode_bytes(&speech);
        Encoded {
            fields,
            speech,
            frame,
            params,
            target,
            trace,
        }
    }
}
