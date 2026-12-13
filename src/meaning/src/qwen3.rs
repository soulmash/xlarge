//! Qwen3's decoder, the encoder of Qwen3-Embedding-0.6B (spec 148, part E).
//!
//! Written by hand from the model's configuration and its file, with
//! `candle-transformers` 0.11.0's `models/qwen3.rs` read beside it for the
//! shape of the attention, as `modernbert.rs` was written from its own. No
//! generation is here: one text is read once, without a key/value cache, and
//! the state of its last token is the embedding.
//!
//! What the embedding needs from the decoder: RMSNorm before each block and
//! after the last, rotary positions on the queries and keys, eight key/value
//! heads shared by sixteen query heads, SwiGLU in the feed-forward, and a
//! causal mask so a token sees only itself and the ones before it.

use candle_core::{D, DType, Device, Module, Result, Tensor};
use candle_nn::{
    Embedding, Linear, RmsNorm, VarBuilder, embedding, linear_no_bias, ops::softmax_last_dim,
    rms_norm,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub vocab_size: usize,
    pub hidden_size: usize,
    pub num_hidden_layers: usize,
    pub num_attention_heads: usize,
    pub num_key_value_heads: usize,
    pub head_dim: usize,
    pub intermediate_size: usize,
    pub max_position_embeddings: usize,
    pub rms_norm_eps: f64,
    pub rope_theta: f64,
    /// False in this model; a bias is not read, and a configuration that asks
    /// for one is refused rather than quietly answered without it.
    #[serde(default)]
    pub attention_bias: bool,
}

#[derive(Debug)]
struct Rotary {
    cos: Tensor,
    sin: Tensor,
}

impl Rotary {
    fn new(dtype: DType, config: &Config, device: &Device) -> Result<Self> {
        let dim = config.head_dim;
        let inv_freq: Vec<f32> = (0..dim)
            .step_by(2)
            .map(|i| 1f32 / config.rope_theta.powf(i as f64 / dim as f64) as f32)
            .collect();
        let inv_freq = Tensor::from_vec(inv_freq, (1, dim / 2), device)?;
        let positions = Tensor::arange(0u32, config.max_position_embeddings as u32, device)?
            .to_dtype(DType::F32)?
            .reshape((config.max_position_embeddings, 1))?;
        let freqs = positions.matmul(&inv_freq)?;
        Ok(Self {
            cos: freqs.cos()?.to_dtype(dtype)?,
            sin: freqs.sin()?.to_dtype(dtype)?,
        })
    }

    /// Rotate the query and key heads (`[batch, heads, len, head_dim]`), as
    /// `rotate_half` does: the two halves of a head each turn by the angle.
    fn apply(&self, q: &Tensor, k: &Tensor) -> Result<(Tensor, Tensor)> {
        let (_, _, len, _) = q.dims4()?;
        let cos = self.cos.narrow(0, 0, len)?;
        let sin = self.sin.narrow(0, 0, len)?;
        let q = candle_nn::rotary_emb::rope(&q.contiguous()?, &cos, &sin)?;
        let k = candle_nn::rotary_emb::rope(&k.contiguous()?, &cos, &sin)?;
        Ok((q, k))
    }
}

fn repeat_kv(xs: &Tensor, groups: usize) -> Result<Tensor> {
    if groups == 1 {
        return Ok(xs.clone());
    }
    let (batch, heads, len, dim) = xs.dims4()?;
    // Cat, not an expanded view: the reshape after a broadcast would copy
    // through a stride no matmul wants (candle-transformers does the same).
    Tensor::cat(&vec![xs; groups], 2)?.reshape((batch, heads * groups, len, dim))
}

fn causal_mask(len: usize, dtype: DType, device: &Device) -> Result<Tensor> {
    let mut values = Vec::with_capacity(len * len);
    for i in 0..len {
        for j in 0..len {
            values.push(if j <= i { 0f32 } else { f32::NEG_INFINITY });
        }
    }
    Tensor::from_vec(values, (1, 1, len, len), device)?.to_dtype(dtype)
}

struct Attention {
    q_proj: Linear,
    k_proj: Linear,
    v_proj: Linear,
    o_proj: Linear,
    q_norm: RmsNorm,
    k_norm: RmsNorm,
    heads: usize,
    kv_heads: usize,
    groups: usize,
    head_dim: usize,
    rotary: Arc<Rotary>,
}

impl Attention {
    fn load(config: &Config, rotary: Arc<Rotary>, vb: VarBuilder) -> Result<Self> {
        if config.attention_bias {
            candle_core::bail!("Qwen3 with an attention bias is not supported")
        }
        Ok(Self {
            q_proj: linear_no_bias(
                config.hidden_size,
                config.num_attention_heads * config.head_dim,
                vb.pp("q_proj"),
            )?,
            k_proj: linear_no_bias(
                config.hidden_size,
                config.num_key_value_heads * config.head_dim,
                vb.pp("k_proj"),
            )?,
            v_proj: linear_no_bias(
                config.hidden_size,
                config.num_key_value_heads * config.head_dim,
                vb.pp("v_proj"),
            )?,
            o_proj: linear_no_bias(
                config.num_attention_heads * config.head_dim,
                config.hidden_size,
                vb.pp("o_proj"),
            )?,
            q_norm: rms_norm(config.head_dim, config.rms_norm_eps, vb.pp("q_norm"))?,
            k_norm: rms_norm(config.head_dim, config.rms_norm_eps, vb.pp("k_norm"))?,
            heads: config.num_attention_heads,
            kv_heads: config.num_key_value_heads,
            groups: config.num_attention_heads / config.num_key_value_heads,
            head_dim: config.head_dim,
            rotary,
        })
    }

    fn forward(&self, xs: &Tensor) -> Result<Tensor> {
        let (batch, len, _) = xs.dims3()?;
        let q = self
            .q_proj
            .forward(xs)?
            .reshape((batch, len, self.heads, self.head_dim))?
            .transpose(1, 2)?;
        let k = self
            .k_proj
            .forward(xs)?
            .reshape((batch, len, self.kv_heads, self.head_dim))?
            .transpose(1, 2)?;
        let v = self
            .v_proj
            .forward(xs)?
            .reshape((batch, len, self.kv_heads, self.head_dim))?
            .transpose(1, 2)?;

        // One norm per head, over the head's own width.
        let q = self.q_norm.forward(&q.flatten(0, 2)?)?.reshape((
            batch,
            self.heads,
            len,
            self.head_dim,
        ))?;
        let k = self.k_norm.forward(&k.flatten(0, 2)?)?.reshape((
            batch,
            self.kv_heads,
            len,
            self.head_dim,
        ))?;

        let (q, k) = self.rotary.apply(&q, &k)?;
        let k = repeat_kv(&k, self.groups)?;
        let v = repeat_kv(&v, self.groups)?;

        let scale = 1.0 / (self.head_dim as f64).sqrt();
        let scores = (q.matmul(&k.transpose(D::Minus2, D::Minus1)?)? * scale)?;
        let scores = scores.broadcast_add(&causal_mask(len, scores.dtype(), xs.device())?)?;
        let weights = softmax_last_dim(&scores)?;
        let context = weights.matmul(&v)?;
        context
            .transpose(1, 2)?
            .reshape((batch, len, self.heads * self.head_dim))?
            .apply(&self.o_proj)
    }
}

struct Mlp {
    gate: Linear,
    up: Linear,
    down: Linear,
}

impl Mlp {
    fn load(config: &Config, vb: VarBuilder) -> Result<Self> {
        Ok(Self {
            gate: linear_no_bias(
                config.hidden_size,
                config.intermediate_size,
                vb.pp("gate_proj"),
            )?,
            up: linear_no_bias(
                config.hidden_size,
                config.intermediate_size,
                vb.pp("up_proj"),
            )?,
            down: linear_no_bias(
                config.intermediate_size,
                config.hidden_size,
                vb.pp("down_proj"),
            )?,
        })
    }
}

impl Module for Mlp {
    /// SwiGLU: the gate is read through SiLU and multiplies the up path.
    fn forward(&self, xs: &Tensor) -> Result<Tensor> {
        let gate = self.gate.forward(xs)?.silu()?;
        let up = self.up.forward(xs)?;
        (gate * up)?.apply(&self.down)
    }
}

struct Layer {
    input_norm: RmsNorm,
    post_norm: RmsNorm,
    attention: Attention,
    mlp: Mlp,
}

impl Layer {
    fn load(config: &Config, rotary: Arc<Rotary>, vb: VarBuilder) -> Result<Self> {
        Ok(Self {
            input_norm: rms_norm(
                config.hidden_size,
                config.rms_norm_eps,
                vb.pp("input_layernorm"),
            )?,
            post_norm: rms_norm(
                config.hidden_size,
                config.rms_norm_eps,
                vb.pp("post_attention_layernorm"),
            )?,
            attention: Attention::load(config, rotary, vb.pp("self_attn"))?,
            mlp: Mlp::load(config, vb.pp("mlp"))?,
        })
    }

    fn forward(&self, xs: &Tensor) -> Result<Tensor> {
        let attended = self.attention.forward(&xs.apply(&self.input_norm)?)?;
        let xs = (xs + attended)?;
        let fed = self.mlp.forward(&xs.apply(&self.post_norm)?)?;
        xs + fed
    }
}

pub struct Qwen3 {
    embeddings: Embedding,
    layers: Vec<Layer>,
    norm: RmsNorm,
}

impl Qwen3 {
    pub fn load(vb: VarBuilder, config: &Config) -> Result<Self> {
        let embeddings = embedding(config.vocab_size, config.hidden_size, vb.pp("embed_tokens"))?;
        let rotary = Arc::new(Rotary::new(vb.dtype(), config, vb.device())?);
        let mut layers = Vec::with_capacity(config.num_hidden_layers);
        for at in 0..config.num_hidden_layers {
            layers.push(Layer::load(
                config,
                rotary.clone(),
                vb.pp(format!("layers.{at}")),
            )?);
        }
        Ok(Self {
            embeddings,
            layers,
            norm: rms_norm(config.hidden_size, config.rms_norm_eps, vb.pp("norm"))?,
        })
    }

    /// The states of every token of one text, `[1, len, hidden]`.
    pub fn forward(&self, ids: &Tensor) -> Result<Tensor> {
        let mut xs = self.embeddings.forward(ids)?;
        for layer in &self.layers {
            xs = layer.forward(&xs)?;
        }
        xs.apply(&self.norm)
    }
}
