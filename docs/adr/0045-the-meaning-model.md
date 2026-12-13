---
status: accepted
date: 2026-10-25
---

# 0045 — The meaning model: granite or Qwen3-Embedding-0.6B

## Context

Spec 148, part E makes search by meaning a swappable setting: a shared service
on the hosted server runs one model, and every server asks it for vectors. Today that
model is IBM's **granite-embedding-97m-multilingual-r2** (ADR 0034): 97 million
parameters, 384 numbers a vector, Apache-2.0, run by candle 0.11.0 on the CPU.
It was chosen for the help alone, before `.similar` put the same vectors under
partners, products, help articles and laboratory samples.

The second candidate is **Qwen3-Embedding-0.6B**
(`Qwen/Qwen3-Embedding-0.6B`, revision `97b0c614be4d77ee51c0cef4e5f07c00f9eb65b3`,
Apache-2.0). It is larger — its `model.safetensors` is 1,191,586,416 bytes,
stored as bf16 — and answers 1024 numbers, or the first 512, which it was
trained to be truncated to. It reads a query with its instruction in front and
a record without one. Its weights are bf16 on disk; candle's CPU matmul knows
f32 and f16, not bf16, so the file is widened as it is read (`f16` by default,
`f32` with `--dtype f32`).

The question is whether the larger model is worth its memory on the hosted
server. That server runs the meaning service in one container beside the rest of the product;
that service's limit was 640 MiB when the measurement was planned, and the
server had about 2.4 GB free.

## Decision

**granite-embedding-97m-multilingual-r2 stays the default** model of the
shared meaning service. Qwen3-Embedding-0.6B fails the rule already on the
development machine, so the server run is not needed: on the record pairs it adds **1 point** of
recall@5 (0.98 → 0.99, not the 5 the rule asks), on the help pairs it *loses*
**33 points** (0.533 → 0.20), and its **3,753 MB** peak does not fit the server's
about **2.4 GB** free.

Both models were measured with one command: `xlarge-server meaning-bench --model
<folder> [--dimension 512|1024] [--dtype f16|f32] --out <json>` (the frozen
help and record fixtures are in `src/apps/server/tests/fixtures/`). A full run
asks the 30 frozen Turkish help questions and the 100 record-search pairs over
2,000 generated records, times one query over 200 runs after warm-up, indexes
10,000 records, and reports peak resident memory and the model's load time.
`--quick` asks 20 of each kind of pair over 500 records, times 20 queries, and
projects the 10,000-record index time from 500. The bench also records whether
the weights are bf16 and whether the arithmetic is f16 or f32.

**Qwen3 would be taken only if all three held:**

1. its recall@5 is at least **5 points higher** than granite's on the same
   reading (the 30 frozen help pairs and the 100 record-search pairs are the
   two readings);
2. one query stays under **300 ms p95** on the hosted server; and
3. its peak memory fits that server: the meaning service's memory limit and
   the server's free memory.

The development machine's p95 of 107.5 ms would have passed the second rule, but the first and
third fail: recall on the help pairs falls and the memory is above what the
server has free. Qwen3's help recall of 0.20 is lower than expected and may point
at the query instruction or the pooling; it stays available as a setting
(`XLARGE_MEANING_MODEL`), not tuned further.

## Numbers

One run per model, on the development machine (2026-10-25), recorded in
`docs/measurements/148-meaning-2026-10-25-mac.json`. Each cell gives recall@5
and MRR on the help pairs, recall@5 and MRR on the record pairs, a query's p50
and p95 over the timed runs, the time to index 10,000 records, peak resident
memory, and load time.

| Machine | granite-97m | Qwen3 512 | Qwen3 1024 |
|---|---|---|---|
| development machine | help 0.533 / 0.405 · records 0.98 / 0.946 · p50 13.4 ms, p95 14.5 ms · index 181 s · RSS 800 MB · load 309 ms | help 0.20 / 0.19 · records 0.99 / 0.985 · p50 101.9 ms, p95 107.5 ms · index 1,237 s · RSS 3,753 MB · load 916 ms | help 0.20 / 0.19 · records 0.99 / 0.99 · p50 102.1 ms, p95 103.6 ms · index 1,242 s · RSS 3,753 MB · load 1,001 ms |
| hosted server | not run: decided on the development machine | not run: decided on the development machine | not run: decided on the development machine |

The development machine is an Apple-silicon laptop with 24 GB, as in ADR 0034.
The server's run was planned because the 300 ms and the memory rule are about
the server; the development machine decided both the recall and the memory
question first, so it was not spent.

## The service's limit

Granite's measured peak resident memory is **800 MB**, above the service's
old **640 MiB** limit. The limit is raised to **1 GiB** (1024 MiB) in
`deploy/server/compose.yml`: it holds the measured peak and leaves room for
one request's batched vectors and the allocator.

Qwen3's measured peak was **3,753 MB** at both dimensions, far above the
weights-only estimate that had suggested 1.5 GiB at f16 and 3 GiB at f32. It
does not fit the server's ~2.4 GB free, and truncating to 512 or 1024 dimensions
shortens the vector, not the weights.

| Model | Peak resident (measured) |
|---|---|
| granite-97m | 800 MB |
| Qwen3-Embedding-0.6B (512 or 1024) | 3,753 MB |

## Consequences

Granite stays and the meaning service's limit rises from 640 MiB to 1 GiB,
because the measured 800 MB no longer fits the old limit. The image, the
model files and every vector stay as they are; no reindex happens. Qwen3 stays
available as a setting (`XLARGE_MEANING_MODEL`, checked against its SHA-256),
and is not tuned further. No model path is committed to the repository:
`just meaning-model-qwen3` resolves its folder from `XLARGE_QWEN3_MODEL` or the
user's cache.