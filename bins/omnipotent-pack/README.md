# pack

Pull data from upstread sources and run embeddings for them.

## Workflow

extract -> merge -> finalize

`omnipotent-pack wikipedia --shards 0..1 --output en-000 --device cuda --truncate 256`

`--truncate N` keeps the first 256–768 FP32 dimensions in a new worker. Omit it to retain all 768. At 256, the vector payload drops from 3,072 to 1,024 bytes per passage. Inference still uses the full model; finalization still normalizes the first 256 dimensions. Discarded dimensions cannot be recovered without re-embedding.

Resume an interrupted embedding stage with `omnipotent-pack embed --output en-000 --device cuda`. Width is saved at creation. Merge only workers with matching profiles, including width. Existing full-width workers remain supported; older packers cannot open truncated workers.

## Output

A single bin file with IVF-PQ vectors for search embedded
